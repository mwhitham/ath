//! An app writes on a host only on days its data window holds, so it can read
//! the record back: an add of a record dated outside the window is refused,
//! and so is a change that moves a record out of it. A saved calculation is
//! shown under its inputs' categories on its own day, so it needs those
//! categories' windows. Nothing is saved. Every value is invented, and every
//! day is counted back from today.

mod support;

use athleticstandard::model::{RecordActor, RecordData, RecordType};
use athleticstandard::store::{Changes, NewRecord};
use serde_json::{json, Value};
use support::*;

const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-00000000c001";
const RECENT: &str = "01890f3e-e7d3-7cc0-88c8-00000000c002";
const TRAINING_APP: &str = "training-app";

fn directory_host() -> Host {
    host(config(&temporary("ath-host-write-window-"), Mode::Directory, &key_server()))
}

fn url(host: &Host, id: &str, rest: &str) -> String {
    format!("{}/v1/athletes/{id}{rest}", host.url)
}

fn receipt(at: &str) -> Value {
    json!({ "timestamp_text": at, "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" })
}

fn day(days_ago: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::days(days_ago)).format("%Y-%m-%d").to_string()
}

/// A workout that starts at 07:00 UTC on the day `days_ago` days before today.
fn workout(days_ago: i64) -> Value {
    let start = format!("{}T07:00:00.000Z", day(days_ago));
    let end = start.replace("T07:00", "T08:00");
    json!({
        "source_id": SOURCE, "received_at": end, "received_at_basis": "import_time",
        "start_at": start, "end_at": end,
        "input_start_timestamp": receipt(&start), "input_end_timestamp": receipt(&end),
        "activity_type": "Running", "sport": "running", "machine": "none", "source_reported_summaries": [] })
}

fn create(record_id: &str, record_type: RecordType, value: Value) -> NewRecord {
    let data = RecordData::decode(record_type, &athleticstandard::json::parse(&value.to_string()).unwrap())
        .unwrap_or_else(|error| panic!("{record_type}: {error}"));
    NewRecord { record_id: Some(record_id.to_string()), ..NewRecord::new(data, RecordActor::Athlete) }
}

/// An athlete's record with a source and a workout from three days ago.
fn seeded(host: &Host, owner: &str) -> String {
    let reply = call("POST", &format!("{}/v1/athletes", host.url), owner, Some(json!({})), None);
    assert_eq!(reply.status, 201, "{}", reply.json);
    let id = reply.json["athlete_id"].as_str().unwrap().to_string();
    let creates = vec![
        create(
            SOURCE,
            RecordType::Source,
            json!({ "source_type": "wearable", "data_writer": "Invented Watch", "data_route": "invented_route" }),
        ),
        create(RECENT, RecordType::WorkoutSession, workout(3)),
    ];
    runtime()
        .block_on(
            host.state.storage.write(&id, None, move |store, _| {
                store.apply(Changes { creates: creates.clone(), ..Changes::default() })
            }),
        )
        .unwrap();
    id
}

/// The app asks for `access`, and the athlete approves it.
fn approve(host: &Host, id: &str, owner: &str, access: Value) {
    let app = token("athlete-1", TRAINING_APP);
    let asked = call("PUT", &url(host, id, "/app-request"), &app, Some(json!({ "access": access })), None);
    assert_eq!(asked.status, 200, "{}", asked.json);
    let approval = json!({ "access": access, "confirm_restricted": [] });
    let approved = call("PUT", &url(host, id, &format!("/apps/{TRAINING_APP}/access")), owner, Some(approval), None);
    assert_eq!(approved.status, 200, "{}", approved.json);
}

fn add(host: &Host, id: &str, data: &Value, key: &str) -> Reply {
    add_record(host, id, "workout_session", data, key)
}

fn add_record(host: &Host, id: &str, record_type: &str, data: &Value, key: &str) -> Reply {
    let app = token("athlete-1", TRAINING_APP);
    let body = json!({ "record_type": record_type, "data": data });
    call("POST", &url(host, id, "/shared/records"), &app, Some(body), Some(key))
}

fn change(host: &Host, id: &str, record_id: &str, revision: u64, data: &Value, key: &str) -> Reply {
    let app = token("athlete-1", TRAINING_APP);
    let body = json!({ "expected_revision": revision, "data": data });
    call("POST", &url(host, id, &format!("/shared/records/{record_id}/corrections")), &app, Some(body), Some(key))
}

/// The workouts as the owner reads them, by their start.
fn starts(host: &Host, id: &str, owner: &str) -> Vec<String> {
    let listed = call("GET", &url(host, id, "/records?record_type=workout_session"), owner, None, None);
    assert_eq!(listed.status, 200, "{}", listed.json);
    let mut starts: Vec<String> = listed.json["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["data"]["start_at"].as_str().unwrap().to_string())
        .collect();
    starts.sort();
    starts
}

/// The app may see and write workouts from the last 10 days only.
#[test]
fn an_apps_add_and_change_stay_in_its_data_window() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let start = day(10);
    approve(
        &host,
        &id,
        &owner,
        json!([{ "category": "completed_workouts", "detail": "summary", "operations": ["read", "add", "change"], "window_start": start }]),
    );
    let before = starts(&host, &id, &owner);

    // A workout from 30 days ago is before the window, so the app could not
    // read it back.
    let refused = add(&host, &id, &workout(30), "a-1");
    assert_eq!(refused.status, 403, "{}", refused.json);
    assert_eq!(
        refused.json["error"]["message"],
        format!(
            "this app may add completed_workouts only for days from {start} on, so it cannot add this workout_session on {}",
            day(30)
        )
    );
    assert_eq!(starts(&host, &id, &owner), before, "nothing was added");
    let added = add(&host, &id, &workout(5), "a-2");
    assert_eq!(added.status, 201, "{}", added.json);

    // A change that moves the workout from three days ago to 30 days ago would
    // take it out of the window.
    let app = token("athlete-1", TRAINING_APP);
    let seen = call("GET", &url(&host, &id, &format!("/shared/records/{RECENT}")), &app, None, None);
    assert_eq!(seen.status, 200, "{}", seen.json);
    let shown = seen.json["record"]["data"].clone();
    let mut moved = shown.clone();
    for field in ["start_at", "end_at", "received_at"] {
        moved[field] = workout(30)[field].clone();
    }
    let refused = change(&host, &id, RECENT, 1, &moved, "c-1");
    assert_eq!(refused.status, 403, "{}", refused.json);
    assert_eq!(
        refused.json["error"]["message"],
        format!(
            "this app may change completed_workouts only for days from {start} on, so it cannot move this workout_session to {}",
            day(30)
        )
    );
    let unmoved = starts(&host, &id, &owner);
    assert!(unmoved.contains(&workout(3)["start_at"].as_str().unwrap().to_string()), "{unmoved:?}");

    // A move inside the window is saved.
    let mut nearer = shown;
    for field in ["start_at", "end_at", "received_at"] {
        nearer[field] = workout(4)[field].clone();
    }
    let changed = change(&host, &id, RECENT, 1, &nearer, "c-2");
    assert_eq!(changed.status, 200, "{}", changed.json);
}

/// A saved calculation, about the day `days_ago` days before today, that read
/// the workout from three days ago.
fn calculation(days_ago: i64) -> Value {
    json!({
        "authorship": { "author": { "author_type": "tool", "tool": "ath", "tool_version": "3.3.0", "calculation_version": "load-v1" },
            "authored_at": format!("{}T12:00:00.000Z", day(days_ago)), "evidence": [{ "record_id": RECENT, "revision": 1 }],
            "content_version": 1, "status": "active" },
        "calculation": "training-load", "method": "training_load_v1", "parameters": [],
        "period_start": day(days_ago), "period_end": day(days_ago),
        "results": [{ "name": "load", "value": 42, "unit": "au" }] })
}

/// The app adds training load on any day, but reads workouts only up to two
/// days ago. A saved calculation is shown under its input's category on its
/// own day, so one dated yesterday is refused: the app could not read it back.
#[test]
fn an_apps_saved_calculation_stays_in_its_inputs_window() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let end = day(2);
    approve(
        &host,
        &id,
        &owner,
        json!([
            { "category": "training_load", "detail": "summary", "operations": ["read", "add"] },
            { "category": "completed_workouts", "detail": "summary", "operations": ["read"], "window_end": end }
        ]),
    );
    let refused = add_record(&host, &id, "calculation_result", &calculation(1), "l-1");
    assert_eq!(refused.status, 403, "{}", refused.json);
    assert_eq!(
        refused.json["error"]["message"],
        format!(
            "this app may read completed_workouts only for days up to {end}, so it cannot add this calculation_result on {}",
            day(1)
        )
    );
    let listed = call("GET", &url(&host, &id, "/records?record_type=calculation_result"), &owner, None, None);
    assert_eq!(listed.status, 200, "{}", listed.json);
    assert_eq!(listed.json["records"], json!([]), "nothing was added");

    let added = add_record(&host, &id, "calculation_result", &calculation(2), "l-2");
    assert_eq!(added.status, 201, "{}", added.json);
}
