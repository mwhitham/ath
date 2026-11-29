//! Release gate 6, a synthetic journey (3.0.0 spec section 14): a threshold and
//! an event, a plan with targets drafted by an agent and approved by a coach, a
//! completed ride with recordings, a saved calculation, an injury report, a
//! correction, export, and restore, with every reference resolved.
//!
//! The athlete works through the real `ath` commands, run in-process on a local
//! copy connected to `ath-host`; the coach works through the host API. Every
//! record and reading is invented.

#[path = "../../tests/fit_support/mod.rs"]
mod fit_support;
mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use athleticstandard::model::RecordType;
use athleticstandard::store::{OpenOptions, Store};
use fit_support::{fit_time, semicircles, FitWriter, V};
use serde_json::{json, Value};
use support::*;

const THRESHOLD: &str = "01890f3e-e7d3-7cc0-88c8-0000000001a1";
const EVENT: &str = "01890f3e-e7d3-7cc0-88c8-0000000001a2";
const PLAN: &str = "01890f3e-e7d3-7cc0-88c8-0000000001a3";
const SESSION: &str = "01890f3e-e7d3-7cc0-88c8-0000000001a4";
const INJURY: &str = "01890f3e-e7d3-7cc0-88c8-0000000001a5";
const RIDE_START: &str = "2026-06-01T07:00:00.000Z";

/// Run `ath` in-process in `folder`, with the owner's access token and `stdin`.
fn ath(folder: &Path, token: &str, stdin: &str, argv: &[&str]) -> (i32, String, String) {
    use athleticstandard::cli::runtime::{Io, Services, Terminal};
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let mut input: &[u8] = stdin.as_bytes();
    let mut open_terminal = || None;
    let mut env = std::collections::BTreeMap::new();
    env.insert(athleticstandard::cli::commands::HOST_TOKEN_VARIABLE.to_string(), token.to_string());
    let io = Io {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdin: &mut input,
        terminal: Terminal::default(),
        open_terminal: &mut open_terminal,
        cwd: folder.to_path_buf(),
        env,
    };
    let secret_store: std::rc::Rc<dyn athleticstandard::runtime::keyring::SecretStore> =
        std::rc::Rc::new(athleticstandard::runtime::keyring::MemorySecretStore::new());
    let services = Services { secret_store: Some(secret_store), ..Services::default() };
    let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
    let status = athleticstandard::cli::run(&argv, io, services);
    (status, String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

/// `ath` must succeed; its standard output.
fn ok(folder: &Path, token: &str, stdin: &str, argv: &[&str]) -> String {
    let (status, stdout, stderr) = ath(folder, token, stdin, argv);
    assert_eq!(status, 0, "ath {}\n{stdout}\n{stderr}", argv.join(" "));
    stdout
}

fn athlete_authorship() -> Value {
    json!({ "author": { "author_type": "athlete" }, "authored_at": "2026-05-20T08:00:00.000Z",
        "evidence": [], "content_version": 1, "status": "active" })
}

fn agent_authorship() -> Value {
    json!({ "author": { "author_type": "agent", "agent": "Example planning agent", "agent_version": "1.0.0",
        "model": "example-model", "model_version": "1" }, "authored_at": "2026-05-25T08:00:00.000Z",
        "evidence": [{ "record_id": THRESHOLD, "revision": 1 }, { "record_id": EVENT, "revision": 1 }],
        "content_version": 1, "status": "active" })
}

/// A 20-minute invented ride: power, heart rate, cadence, speed, distance, and
/// positions, one reading a second.
fn ride_fit() -> Vec<u8> {
    let t0 = fit_time(RIDE_START);
    let seconds = 1_200u32;
    let mut fit = FitWriter::new();
    fit.message(0, &[(0, V::Enum(4)), (1, V::U16(1)), (2, V::U16(3121)), (4, V::U32(t0))]);
    fit.message(21, &[(253, V::U32(t0)), (0, V::Enum(0)), (1, V::Enum(0)), (3, V::U32(0))]);
    for second in 0..seconds {
        let power = if (300..600).contains(&second) { 270 } else { 190 } + (second % 10) as u16;
        fit.message(
            20,
            &[
                (253, V::U32(t0 + second)),
                (0, V::S32(semicircles(46.5 + f64::from(second) * 1e-5))),
                (1, V::S32(semicircles(7.5 + f64::from(second) * 2e-5))),
                (3, V::U8(130 + (second % 20) as u8)),
                (7, V::U16(power)),
                (4, V::U8(88)),
                (73, V::U32(8_000)),
                (5, V::U32(second * 800)),
            ],
        );
    }
    let t_end = t0 + seconds;
    fit.message(19, &[(253, V::U32(t_end - 1)), (2, V::U32(t0)), (7, V::U32(seconds * 1000)), (24, V::Enum(0))]);
    fit.message(
        18,
        &[
            (253, V::U32(t_end - 1)),
            (2, V::U32(t0)),
            (5, V::Enum(2)),
            (6, V::Enum(0)),
            (7, V::U32(seconds * 1000)),
            (8, V::U32(seconds * 1000)),
            (9, V::U32(seconds * 800)),
            (20, V::U16(225)),
        ],
    );
    fit.finish()
}

fn open(path: &Path) -> Store {
    Store::open(path, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap()
}

fn of_type(path: &Path, record_type: RecordType) -> Vec<athleticstandard::model::CurrentRecord> {
    open(path)
        .list_records(&athleticstandard::store::read::ListOptions {
            record_type: Some(record_type),
            include_deleted: false,
            limit: 1000,
        })
        .unwrap()
}

/// A record ID: a version 7 UUID. A coach's ID is not one.
fn is_record_id(text: &str) -> bool {
    text.len() == 36 && text.as_bytes()[14] == b'7'
}

/// Every reference a record holds: `{ record_id, revision }` pairs, and fields
/// ending in `_id` or `_ids` that name records.
fn references(value: &Value, pairs: &mut BTreeSet<(String, u64)>, ids: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let (Some(Value::String(id)), Some(revision)) =
                (map.get("record_id"), map.get("revision").and_then(Value::as_u64))
            {
                pairs.insert((id.clone(), revision));
            }
            for (key, item) in map {
                match item {
                    Value::String(id)
                        if key.ends_with("_id") && key != "record_id" && key != "coach_id" && is_record_id(id) =>
                    {
                        ids.insert(id.clone());
                    }
                    Value::Array(items) if key.ends_with("_ids") => {
                        ids.extend(
                            items.iter().filter_map(Value::as_str).filter(|id| is_record_id(id)).map(str::to_string),
                        );
                    }
                    _ => {}
                }
                references(item, pairs, ids);
            }
        }
        Value::Array(items) => {
            for item in items {
                references(item, pairs, ids);
            }
        }
        _ => {}
    }
}

#[test]
fn a_synthetic_journey_ends_with_every_reference_resolved() {
    let jwks = key_server();
    let host = host(config(&temporary("ath-host-journey-"), Mode::Directory, &jwks));
    let owner = token("athlete-1", ATHLETE_APP);
    let coach = token("coach-1", COACH_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let device = temporary("ath-journey-device-");
    let database = device.join("athlete.ath.sqlite");
    ok(&device, &owner, "", &["host", "connect", &host.url]);

    // 1. A threshold and an event, then a plan with targets an agent drafted.
    let setup = json!([
        { "record_type": "intensity_reference", "record_id": THRESHOLD, "data": {
            "authorship": athlete_authorship(), "quantity": "threshold_power", "value": 250, "unit": "W",
            "sport": "cycling", "machine": "none", "effective_date": "2026-05-20", "basis": "set",
            "method": "athlete_set" } },
        { "record_type": "event", "record_id": EVENT, "data": {
            "authorship": athlete_authorship(), "title": "Example hill climb", "completion_status": "planned",
            "start_date": "2026-07-12", "priority": "A",
            "segments": [{ "label": "climb", "sport": "cycling", "machine": "none", "distance_m": 12000 }] } },
    ]);
    ok(&device, &owner, &setup.to_string(), &["log", "--yes"]);
    let plan = json!([
        { "record_type": "training_plan", "record_id": PLAN, "data": {
            "authorship": agent_authorship(), "title": "Hill climb build", "objective": "Hold threshold on the climb",
            "start_date": "2026-06-01", "end_date": "2026-07-12", "event_id": EVENT } },
        { "record_type": "planned_session", "record_id": SESSION, "data": {
            "authorship": agent_authorship(), "training_plan_id": PLAN, "title": "Threshold intervals",
            "scheduled_date": "2026-06-01", "sport": "cycling", "machine": "none",
            "blocks": [{ "block_type": "interval", "title": "Five minutes at threshold",
                "targets": [{ "quantity": "power", "low": 95, "high": 105, "unit": "%",
                    "relative_to": "threshold_power", "relative_to_record": { "record_id": THRESHOLD, "revision": 1 } }] }],
            "completion_status": "planned" } },
    ]);
    ok(&device, &owner, &plan.to_string(), &["log", "--agent", "Example planning agent", "--yes"]);
    ok(&device, &owner, "", &["host", "sync"]);

    // 2. A coach, granted the training setup and programming, approves the plan.
    let offer = call(
        "POST",
        &format!("{}/v1/athletes/{id}/grant-offers", host.url),
        &owner,
        Some(json!({ "permissions": ["read_training_setup", "add_programming"], "client_id": COACH_APP })),
        None,
    );
    assert_eq!(offer.status, 201, "{}", offer.json);
    let accepted = call(
        "POST",
        &format!("{}/v1/grant-offers/accept", host.url),
        &coach,
        Some(json!({ "code": offer.json["code"] })),
        None,
    );
    assert_eq!(accepted.status, 200, "{}", accepted.json);
    let setup = call("GET", &format!("{}/v1/athletes/{id}/training-setup", host.url), &coach, None, None);
    let subjects: Vec<Value> = setup.json["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|record| record["record_id"] == PLAN || record["record_id"] == SESSION)
        .map(|record| json!({ "record_id": record["record_id"], "revision": record["current_revision"] }))
        .collect();
    assert_eq!(subjects.len(), 2, "{}", setup.json);
    let approval = call(
        "POST",
        &format!("{}/v1/athletes/{id}/programming", host.url),
        &coach,
        Some(json!({ "record_type": "approval", "data": { "subjects": subjects, "note": "Approved: go." } })),
        Some("approve-1"),
    );
    assert_eq!(approval.status, 201, "{}", approval.json);
    let synced: Value = serde_json::from_str(&ok(&device, &owner, "", &["host", "sync", "--json"])).unwrap();
    assert_eq!(synced["received"], 1, "{synced}");
    let approvals = of_type(&database, RecordType::Approval);
    assert_eq!(approvals.len(), 1);

    // 3. The ride, with its recordings, completes the session.
    let fit = device.join("ride.fit");
    std::fs::write(&fit, ride_fit()).unwrap();
    ok(&device, &owner, "", &["import", fit.to_str().unwrap(), "--yes"]);
    let workout = of_type(&database, RecordType::WorkoutSession).pop().unwrap();
    let recordings = of_type(&database, RecordType::DeviceRecording);
    assert!(recordings.len() >= 5, "{}", recordings.len());
    let mut session = of_type(&database, RecordType::PlannedSession).pop().unwrap().data.to_value();
    session["completion_status"] = json!("completed");
    session["completed_workout_session_id"] = json!(workout.record_id);
    ok(&device, &owner, "", &["correct", SESSION, "--revision", "1", "--data", &session.to_string(), "--yes"]);

    // 4. A saved calculation: the ride's time in power zones against the threshold.
    ok(&device, &owner, "", &["apply", "power-zones", "--record", &workout.record_id, "--save", "--yes"]);
    let results = of_type(&database, RecordType::CalculationResult);
    assert_eq!(results.len(), 1);

    // 5. An injury report, then a correction of it.
    let injury = json!({ "record_type": "athlete_report", "record_id": INJURY, "data": {
        "report_type": "injury", "reported_at": "2026-06-02T08:00:00.000Z",
        "input_reported_at": { "timestamp_missing_reason": "not_applicable", "utc_offset_missing_reason": "not_applicable" },
        "reported_via": "text", "note": "Left knee sore after the climb.", "body_region": "knee", "side": "left" } });
    ok(&device, &owner, &injury.to_string(), &["log", "--yes"]);
    let mut corrected = of_type(&database, RecordType::AthleteReport)
        .into_iter()
        .find(|record| record.record_id == INJURY)
        .unwrap()
        .data
        .to_value();
    corrected["note"] = json!("Left knee sore after the climb; better the next day.");
    ok(&device, &owner, "", &["correct", INJURY, "--revision", "1", "--data", &corrected.to_string(), "--yes"]);
    ok(&device, &owner, "", &["host", "sync"]);

    // 6. Export, and restore into an empty database elsewhere.
    let package = device.join("package");
    ok(&device, &owner, "", &["export", package.to_str().unwrap()]);
    let restored = temporary("ath-journey-restored-");
    ok(&restored, &owner, "", &["init", "--empty", "--yes", "--no-skill"]);
    ok(&restored, &owner, "", &["import", package.to_str().unwrap(), "--yes"]);
    let restored_database = restored.join("athlete.ath.sqlite");
    ok(&restored, &owner, "", &["check"]);

    // The host holds the same record.
    let zip = call("GET", &format!("{}/v1/athletes/{id}/export", host.url), &owner, None, None);
    let (hosted, _) = open_on_another_device(&zip.bytes);
    let main = |path: &Path| -> Value {
        let folder: PathBuf = temporary("ath-journey-compare-").join("package");
        athleticstandard::package::export_package(&open(path), &folder, &Default::default()).unwrap();
        let mut value: Value =
            serde_json::from_str(&std::fs::read_to_string(folder.join("athlete.ath.json")).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("database_revision");
        value
    };
    assert_eq!(main(&restored_database), main(&hosted));

    // 7. Every reference in the restored record resolves.
    let store = open(&restored_database);
    let database_id = store.metadata().database_id.clone();
    let mut pairs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for record in store
        .list_records(&athleticstandard::store::read::ListOptions {
            record_type: None,
            include_deleted: true,
            limit: 10_000,
        })
        .unwrap()
    {
        references(&record.data.to_value(), &mut pairs, &mut ids);
    }
    drop(store);
    for expected in [THRESHOLD, EVENT, PLAN, SESSION, workout.record_id.as_str()] {
        assert!(pairs.iter().any(|(id, _)| id == expected) || ids.contains(expected), "nothing names {expected}");
    }
    for (record_id, revision) in &pairs {
        let reference = format!("athleticstandard:{database_id}/{record_id}@{revision}");
        let answer: Value =
            serde_json::from_str(&ok(&restored, &owner, "", &["lookup", &reference, "--json"])).unwrap();
        let state = answer["answer"].as_str().or_else(|| answer["state"].as_str()).unwrap_or_default().to_string();
        assert!(state == "available" || state == "changed_since", "{reference}: {answer}");
    }
    for record_id in &ids {
        let answer: Value = serde_json::from_str(&ok(&restored, &owner, "", &["lookup", record_id, "--json"])).unwrap();
        let state = answer["answer"].as_str().or_else(|| answer["state"].as_str()).unwrap_or_default().to_string();
        assert_eq!(state, "available", "{record_id}: {answer}");
    }
    assert!(pairs.len() >= 6 && ids.len() >= 4, "{} pairs, {} ids", pairs.len(), ids.len());
    println!("resolved {} versioned references and {} record IDs", pairs.len(), ids.len());
}
