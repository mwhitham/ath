//! Release gate 5 (3.0.0 spec section 14; D312): the WebAssembly build gives
//! the same answers as the native program on every test example.
//!
//! The requests are every case of every model vector (the validator's
//! verdict and output text), the save statements of every current record in
//! the demo database, and the threshold worked examples of the studies. Each
//! goes to `athleticstandard_core::engine` natively and to the WebAssembly
//! module through Node, and the answers must be the same bytes.
//!
//! The test builds the module, so it needs the `wasm32-unknown-unknown`
//! target and Node. It is ignored by default; run it for the release
//! evidence with `cargo test --release --test wasm_gate -- --ignored`.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn requests() -> Vec<String> {
    let mut out = Vec::new();
    let mut files: Vec<PathBuf> =
        std::fs::read_dir(root().join("tests/vectors/model")).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    for file in files {
        let document: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        for case in document["cases"].as_array().unwrap() {
            let text = match case.get("input_text").and_then(|value| value.as_str()) {
                Some(text) => text.to_string(),
                None => serde_json::to_string(&case["input"]).unwrap(),
            };
            out.push(
                serde_json::json!({ "op": "model.validate", "schema": document["schema"], "json_text": text })
                    .to_string(),
            );
        }
    }
    let connection = rusqlite::Connection::open_with_flags(
        root().join("examples/demo-athlete/athlete.ath.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let mut statement = connection
        .prepare(
            "SELECT records.record_id, records.record_type, record_revisions.record_json FROM records
             JOIN record_revisions ON record_revisions.record_id = records.record_id
              AND record_revisions.revision = records.current_revision ORDER BY records.record_id",
        )
        .unwrap();
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))
        .unwrap();
    for row in rows {
        let (record_id, record_type, record_json) = row.unwrap();
        out.push(
            serde_json::json!({ "op": "save.statements", "record_id": record_id, "record_type": record_type, "record_json": record_json })
                .to_string(),
        );
    }
    let efforts = |pairs: &[(f64, f64)]| -> serde_json::Value {
        pairs.iter().map(|(duration, mean)| serde_json::json!({ "duration_s": duration, "mean": mean })).collect()
    };
    let main_7_1 = efforts(&[(180.0, 360.0), (420.0, 298.0), (720.0, 278.0), (1200.0, 266.0)]);
    let main_7_2 = efforts(&[(180.0, 360.0), (420.0, 298.0), (720.0, 262.0), (1200.0, 250.0)]);
    let main_7_3 = efforts(&[(180.0, 360.0), (300.0, 320.0), (420.0, 298.0)]);
    let main_7_5 = efforts(&[(180.0, 5.0), (420.0, 4.5), (720.0, 4.3), (1200.0, 4.2)]);
    for operation in [
        "critical_power_linear_work_time",
        "critical_power_linear_inverse_time",
        "critical_power_hyperbolic",
        "critical_power_three_parameter",
    ] {
        for case in [&main_7_1, &main_7_2, &main_7_3] {
            out.push(serde_json::json!({ "op": format!("thresholds.{operation}"), "efforts": case }).to_string());
        }
    }
    for operation in [
        "critical_speed_linear_distance_time",
        "critical_speed_linear_inverse_time",
        "critical_speed_hyperbolic",
        "critical_speed_three_parameter",
    ] {
        out.push(serde_json::json!({ "op": format!("thresholds.{operation}"), "efforts": main_7_5 }).to_string());
    }
    out.push(r#"{"op":"thresholds.fraction_of_best_20_minute_power","best_mean":266,"fraction":0.95}"#.into());
    out.push(r#"{"op":"thresholds.fraction_of_best_8_minute_power","best_mean":292,"fraction":0.9}"#.into());
    out.push(
        r#"{"op":"thresholds.critical_swim_speed_400_and_200_m","swim_400":{"distance_m":400,"elapsed_s":330,"start_ms":0},"swim_200":{"distance_m":200,"elapsed_s":155,"start_ms":900000}}"#
            .into(),
    );
    for birth_year in ["1986", "null", "2015"] {
        out.push(format!(
            r#"{{"op":"thresholds.age_formula_208_minus_0_7_age","birth_year":{birth_year},"estimate_year":2026}}"#
        ));
    }
    out.push(r#"{"op":"version"}"#.into());
    out
}

#[test]
#[ignore = "builds the WebAssembly module; run with --ignored for the release evidence"]
fn gate_5_the_webassembly_build_answers_every_example_as_the_native_program_does() {
    let target = root().join("target/wasm-gate");
    let built = Command::new(env!("CARGO"))
        .args(["build", "-p", "athleticstandard-wasm", "--target", "wasm32-unknown-unknown", "--release"])
        .env("CARGO_TARGET_DIR", &target)
        .status()
        .unwrap();
    assert!(
        built.success(),
        "the WebAssembly build failed; install the target with rustup target add wasm32-unknown-unknown"
    );
    let module = target.join("wasm32-unknown-unknown/release/athleticstandard_wasm.wasm");
    let requests = requests();
    let mut child = Command::new("node")
        .arg(root().join("tools/wasm/answer.mjs"))
        .arg(&module)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("Node runs the WebAssembly module");
    child.stdin.take().unwrap().write_all(serde_json::to_string(&requests).unwrap().as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let answers: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answers.len(), requests.len());
    let mut different = Vec::new();
    for (request, answer) in requests.iter().zip(&answers) {
        let native = athleticstandard_core::engine::call_text(request);
        if &native != answer {
            different.push(format!("{request}\n  native {native}\n  wasm   {answer}"));
        }
    }
    let size = std::fs::metadata(&module).unwrap().len();
    println!("gate 5: {} requests, {} different; module {size} bytes", requests.len(), different.len());
    assert!(different.is_empty(), "{} answers differ:\n{}", different.len(), different.join("\n"));
}
