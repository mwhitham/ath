//! `ath apply` with `--set` and `--save` (3.0.0; D308, D322). Every value is
//! invented.

mod calculation_support;

use calculation_support::Lab;
use serde_json::{json, Value};

fn ath(lab: &Lab, arguments: &[&str]) -> (i32, Value, String) {
    let database = lab.store.path().display().to_string();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(arguments)
        .args(["--file", &database])
        .current_dir(&lab.directory)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let value = serde_json::from_str(&stdout).unwrap_or(Value::Null);
    (output.status.code().unwrap_or(-1), value, String::from_utf8(output.stderr).unwrap() + &stdout)
}

fn rides(lab: &mut Lab) {
    for (index, (seconds, watts, day)) in
        [(180, 360, "05"), (420, 298, "12"), (720, 278, "19"), (1200, 266, "26")].iter().enumerate()
    {
        let id = format!("r{index}");
        lab.write(&[
            json!({ "id": id, "record_type": "workout_session", "start": format!("2026-10-{day}T08:00:00.000Z"),
                    "end": format!("2026-10-{day}T09:00:00.000Z"), "sport": "cycling", "machine": "none" }),
            json!({ "id": format!("{id}-p"), "record_type": "device_recording", "quantity": "power",
                    "start": format!("2026-10-{day}T08:10:00.000Z"), "workout": id, "steady": [[seconds, watts]] }),
        ]);
    }
}

#[test]
fn a_threshold_result_is_previewed_and_saved_only_with_yes() {
    let mut lab = Lab::new();
    rides(&mut lab);
    let set = ["--set", "sport=cycling", "--set", "machine=none", "--set", "end_date=2026-10-31"];
    let run =
        |lab: &Lab, extra: &[&str]| ath(lab, &[&["apply", "critical-power"][..], &set, extra, &["--json"]].concat());

    let (status, shown, text) = run(&lab, &[]);
    assert_eq!(status, 0, "{text}");
    assert_eq!(shown["result"]["result"]["threshold_power"], json!(249.3354));
    assert!(shown.get("record_id").is_none(), "a window method names no record");
    let references = shown["result"]["references_to_save"].as_array().unwrap();
    assert_eq!(references.len(), 2);
    assert_eq!(references[0]["note"], "efforts not confirmed as maximal");
    // Four workouts, four recordings, and no profile.
    assert_eq!(shown["inputs"]["record_count"], 8);

    let (status, preview, text) = run(&lab, &["--save"]);
    assert_eq!(status, 0, "{text}");
    assert_eq!(preview["write_confirmed"], false);
    let would = &preview["would_save"]["data"];
    assert_eq!(would["method"], "critical_power_linear_work_time");
    assert_eq!(would["authorship"]["evidence"].as_array().unwrap().len(), 8);
    let value = |name: &str| {
        would["results"].as_array().unwrap().iter().find(|result| result["name"] == name).cloned().unwrap()
    };
    assert_eq!(value("threshold_power"), json!({ "name": "threshold_power", "value": 249.3354, "unit": "W" }));
    assert_eq!(value("fit_acceptable")["unit"], "boolean");
    assert_eq!(value("rides_used")["value"].as_f64(), Some(4.0));
    let before = lab.store.database_revision().unwrap();
    assert_eq!(lab.store.database_revision().unwrap(), before, "a preview writes nothing");

    let (status, saved, text) = run(&lab, &["--save", "--yes"]);
    assert_eq!(status, 0, "{text}");
    let id = saved["saved"].as_str().unwrap();
    let record = lab.store.get_record(id).unwrap().unwrap();
    assert_eq!(record.data.record_type().as_str(), "calculation_result");
}

#[test]
fn options_that_do_not_fit_the_calculation_are_refused() {
    let mut lab = Lab::new();
    rides(&mut lab);
    let cases: [(&[&str], &str); 5] = [
        (&["apply", "critical-power", "--yes"], "--yes saves a result only with --save"),
        (
            &[
                "apply",
                "critical-power",
                "--record",
                "01890f3e-e7d3-7cc0-88c8-000000000102",
                "--set",
                "sport=cycling",
                "--set",
                "machine=none",
            ],
            "takes no --record",
        ),
        (&["apply", "critical-power", "--set", "operation=critical_power_from_age"], "is not one of them"),
        (
            &["apply", "critical-power", "--set", "sport=cycling", "--set", "machine=unknown"],
            "machine unknown never matches",
        ),
        (
            &["apply", "power-zones", "--record", "01890f3e-e7d3-7cc0-88c8-000000000102", "--set", "sport=cycling"],
            "takes no --set parameters",
        ),
    ];
    for (arguments, message) in cases {
        let (status, _, text) = ath(&lab, arguments);
        assert!(text.contains(message), "{arguments:?}: {status} {text}");
    }
    let (status, _, text) = ath(&lab, &["apply", "power-zones"]);
    assert_eq!((status, text.as_str()), (1, "error: required option '--record <id>' not specified\n"));
}
