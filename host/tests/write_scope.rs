//! What an app may write on a host, part by part (D405, D409): an add needs
//! the level of each part and links only to records the app can see, a change
//! or a deletion names only a record the app can see, and a deletion needs each
//! part it takes. A `grade` save on the copy of a record saves only the plan
//! its preview showed (D404). Every value is invented.

mod support;

use ath_host::connector::copy::HostCopy;
use athleticstandard::mcp::handler::{Executed, ToolCall};
use athleticstandard::mcp::run::Mode as RunMode;
use athleticstandard::mcp::settings::Access;
use athleticstandard::model::{RecordActor, RecordData, RecordType};
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::{Changes, NewRecord};
use serde_json::{json, Value};
use support::*;

const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-00000000b001";
const SAMPLED: &str = "01890f3e-e7d3-7cc0-88c8-00000000b002";
const PLAIN: &str = "01890f3e-e7d3-7cc0-88c8-00000000b003";
const TRAINING_APP: &str = "training-app";

fn directory_host() -> Host {
    host(config(&temporary("ath-host-write-scope-"), Mode::Directory, &key_server()))
}

fn url(host: &Host, id: &str, rest: &str) -> String {
    format!("{}/v1/athletes/{id}{rest}", host.url)
}

fn receipt(at: &str) -> Value {
    json!({ "timestamp_text": at, "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" })
}

fn days_ago(days: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::days(days)).format("%Y-%m-%dT07:00:00.000Z").to_string()
}

fn create(record_id: &str, record_type: RecordType, value: Value) -> NewRecord {
    let data = RecordData::decode(record_type, &athleticstandard::json::parse(&value.to_string()).unwrap())
        .unwrap_or_else(|error| panic!("{record_type}: {error}"));
    NewRecord { record_id: Some(record_id.to_string()), ..NewRecord::new(data, RecordActor::Athlete) }
}

/// A workout from three days ago, with a route when `route` is true. A write
/// moves the route into a position recording of its own (D350).
fn workout(route: bool) -> Value {
    let start = days_ago(3);
    let end = start.replace("T07:00", "T08:00");
    let mut workout = json!({
        "source_id": SOURCE, "received_at": end, "received_at_basis": "import_time",
        "start_at": start, "end_at": end,
        "input_start_timestamp": receipt(&start), "input_end_timestamp": receipt(&end),
        "activity_type": "Running", "sport": "running", "machine": "none", "source_reported_summaries": [] });
    if route {
        workout["route"] = json!([{ "recorded_at": start, "latitude_deg": 46.1, "longitude_deg": 7.1 }]);
    }
    workout
}

/// A workout with every heart-rate reading, which is `workout_streams`.
fn sampled() -> Value {
    let mut workout = workout(false);
    workout["heart_rate_samples"] = json!([{ "offset_ms": 0, "bpm": 140 }, { "offset_ms": 1000, "bpm": 142 }]);
    workout
}

/// An athlete's record with a source, a workout with heart-rate samples, and
/// one without.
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
        create(SAMPLED, RecordType::WorkoutSession, sampled()),
        create(PLAIN, RecordType::WorkoutSession, workout(false)),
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

/// The app asks for `access`, and the athlete approves it, confirming the
/// restricted categories in `confirm`.
fn approve(host: &Host, id: &str, owner: &str, access: Value, confirm: &[&str]) {
    let app = token("athlete-1", TRAINING_APP);
    let asked = call("PUT", &url(host, id, "/app-request"), &app, Some(json!({ "access": access })), None);
    assert_eq!(asked.status, 200, "{}", asked.json);
    let approval = json!({ "access": access, "confirm_restricted": confirm });
    let approved = call("PUT", &url(host, id, &format!("/apps/{TRAINING_APP}/access")), owner, Some(approval), None);
    assert_eq!(approved.status, 200, "{}", approved.json);
}

fn permission(category: &str, detail: &str, operations: &[&str]) -> Value {
    json!({ "category": category, "detail": detail, "operations": operations })
}

/// The record as the owner reads it.
fn stored(host: &Host, id: &str, owner: &str, record_id: &str) -> Value {
    let full = call("GET", &url(host, id, &format!("/records/{record_id}")), owner, None, None);
    assert_eq!(full.status, 200, "{}", full.json);
    full.json["record"].clone()
}

fn add(host: &Host, id: &str, record_type: &str, data: &Value, key: &str) -> Reply {
    let app = token("athlete-1", TRAINING_APP);
    let body = json!({ "record_type": record_type, "data": data });
    call("POST", &url(host, id, "/shared/records"), &app, Some(body), Some(key))
}

fn delete(host: &Host, id: &str, record_id: &str, key: &str) -> Reply {
    let app = token("athlete-1", TRAINING_APP);
    let body = json!({ "expected_revision": 1 });
    call("POST", &url(host, id, &format!("/shared/records/{record_id}/deletion")), &app, Some(body), Some(key))
}

/// A route is location at the detail level, so `location` at the summary
/// level is not enough to add one.
#[test]
fn an_apps_add_needs_the_level_of_each_part() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let workouts = permission("completed_workouts", "summary", &["read", "add"]);
    approve(
        &host,
        &id,
        &owner,
        json!([workouts.clone(), permission("location", "summary", &["read", "add"])]),
        &["location"],
    );
    let refused = add(&host, &id, "workout_session", &workout(true), "a-1");
    assert_eq!(refused.status, 403, "{}", refused.json);
    assert_eq!(
        refused.json["error"]["message"],
        "this app may add location only at the summary level, so it cannot add route"
    );
    approve(&host, &id, &owner, json!([workouts, permission("location", "detail", &["read", "add"])]), &["location"]);
    let added = add(&host, &id, "workout_session", &workout(true), "a-2");
    assert_eq!(added.status, 201, "{}", added.json);
}

/// An app links what it adds only to records it can see: here a soreness
/// rating to a workout, which needs `completed_workouts`.
#[test]
fn an_apps_add_links_only_to_records_it_can_see() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let feedback = permission("session_feedback", "summary", &["read", "add"]);
    approve(&host, &id, &owner, json!([feedback.clone()]), &[]);
    let at = days_ago(2);
    let soreness = |workout: Option<&str>| {
        let mut data = json!({
            "report_type": "soreness", "reported_at": at, "input_reported_at": receipt(&at), "reported_via": "text",
            "rating": 3, "rating_scale": "1-5" });
        if let Some(workout) = workout {
            data["workout_session_id"] = json!(workout);
        }
        data
    };
    for (index, named) in [PLAIN, "01890f3e-e7d3-7cc0-88c8-00000000b0ff"].into_iter().enumerate() {
        let refused = add(&host, &id, "athlete_report", &soreness(Some(named)), &format!("l-{index}"));
        assert_eq!(refused.status, 403, "{}", refused.json);
        assert_eq!(
            refused.json["error"]["message"],
            "this app cannot see the record named in workout_session_id, so it cannot link to it",
            "a hidden workout and a missing one get the same answer"
        );
    }
    assert_eq!(add(&host, &id, "athlete_report", &soreness(None), "l-2").status, 201);

    approve(&host, &id, &owner, json!([feedback, permission("completed_workouts", "summary", &["read"])]), &[]);
    let linked = add(&host, &id, "athlete_report", &soreness(Some(PLAIN)), "l-3");
    assert_eq!(linked.status, 201, "{}", linked.json);
}

/// A deletion takes every part of the record, so the app must read and delete
/// in each part's category: heart-rate samples need `workout_streams`.
#[test]
fn an_apps_delete_needs_each_part_it_takes() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let workouts = permission("completed_workouts", "summary", &["read", "delete"]);
    approve(&host, &id, &owner, json!([workouts.clone()]), &[]);
    let refused = delete(&host, &id, SAMPLED, "d-1");
    assert_eq!(refused.status, 403, "{}", refused.json);
    assert_eq!(
        refused.json["error"]["message"],
        "this app cannot read heart_rate_samples, so it cannot delete this record"
    );
    assert_eq!(stored(&host, &id, &owner, SAMPLED)["is_deleted"], false, "the workout is still there");
    let deleted = delete(&host, &id, PLAIN, "d-2");
    assert_eq!(deleted.status, 200, "{}", deleted.json);

    approve(&host, &id, &owner, json!([workouts, permission("workout_streams", "detail", &["read", "delete"])]), &[]);
    let deleted = delete(&host, &id, SAMPLED, "d-3");
    assert_eq!(deleted.status, 200, "{}", deleted.json);
    assert_eq!(stored(&host, &id, &owner, SAMPLED)["is_deleted"], true);
}

/// An app changes or deletes only a record it can see. One outside its data
/// window gets the answer a missing record gets, and nothing changes.
#[test]
fn an_app_changes_and_deletes_only_records_it_can_see() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let mut old = permission("completed_workouts", "summary", &["read", "change", "delete"]);
    old["window_end"] = json!("2020-01-31");
    approve(&host, &id, &owner, json!([old]), &[]);
    let app = token("athlete-1", TRAINING_APP);
    let seen = call("GET", &url(&host, &id, &format!("/shared/records/{PLAIN}")), &app, None, None);
    assert_eq!(seen.status, 404, "the app cannot see the workout: {}", seen.json);

    let mut changed = workout(false);
    changed["activity_type"] = json!("Rowing");
    let corrections = url(&host, &id, &format!("/shared/records/{PLAIN}/corrections"));
    let refused =
        call("POST", &corrections, &app, Some(json!({ "expected_revision": 1, "data": changed })), Some("c-1"));
    assert_eq!(refused.status, 404, "{}", refused.json);
    // A body the host would refuse for a record the app can see gets the
    // answer a missing record gets, so the answer does not tell the two apart.
    let missing = url(&host, &id, "/shared/records/01890f3e-e7d3-7cc0-88c8-00000000b0ff/corrections");
    let mut misspelled = workout(false);
    misspelled["activty_type"] = json!("Rowing");
    for (index, data) in [json!("Rowing"), json!([]), misspelled].into_iter().enumerate() {
        let body = json!({ "expected_revision": 1, "data": data });
        let hidden = call("POST", &corrections, &app, Some(body.clone()), Some(&format!("c-hidden-{index}")));
        let absent = call("POST", &missing, &app, Some(body), Some(&format!("c-missing-{index}")));
        assert_eq!((hidden.status, &hidden.json), (absent.status, &absent.json), "body {index}");
    }
    let refused = delete(&host, &id, PLAIN, "c-2");
    assert_eq!(refused.status, 404, "{}", refused.json);
    let kept = stored(&host, &id, &owner, PLAIN);
    assert_eq!((kept["current_revision"].as_u64(), kept["is_deleted"].as_bool()), (Some(1), Some(false)), "{kept}");
    assert_eq!(kept["data"]["activity_type"], "Running");
}

// ---- A grade on the copy ----------------------------------------------------------------

/// The copy of the demo record on a host, with a chat app approved for it
/// with full access, as the hosted connector runs it.
fn graded_copy() -> (Host, HostCopy) {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    assert_eq!(created.status, 201, "{}", created.json);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let restored = send_bytes("PUT", &url(&host, &id, "/package"), &owner, &demo_package_zip());
    assert_eq!(restored.status, 200, "{}", restored.json);
    let directory = &host.state.directory;
    let principal_id = runtime().block_on(directory.principal(ISSUER, "athlete-1", None)).unwrap().principal_id;
    let database_id =
        runtime().block_on(host.state.storage.read(&id, |store| Ok(store.metadata().database_id.clone()))).unwrap();
    let code = runtime().block_on(directory.request_chat_app(&principal_id, "chat-app", Some("Probe Chat"))).unwrap();
    let request = runtime().block_on(directory.chat_app_request(&code)).unwrap().unwrap();
    runtime()
        .block_on(directory.approve_chat_app(
            &code,
            &request,
            "Probe Chat",
            &database_id,
            &Access::Full,
            "1",
            &"0".repeat(64),
            "invented disclosure",
        ))
        .unwrap();
    let athlete = runtime().block_on(directory.athlete(&id)).unwrap().unwrap();
    let state = host.state.clone();
    (host, HostCopy { state, athlete, principal_id, client_id: "chat-app".into(), database_id })
}

fn on_copy(copy: &HostCopy, tool: &str, inputs: Value, mode: RunMode) -> Executed {
    let call = ToolCall {
        tool: tool.into(),
        inputs: inputs.as_object().cloned().unwrap(),
        mode,
        confirmation: None,
        confirmed_list: None,
        agent: Some("probe-chat".into()),
        agent_version: Some("1.2.3".into()),
        files: Vec::new(),
    };
    runtime().block_on(copy.execute(call, Access::Full, None)).unwrap().0
}

fn copy_records(host: &Host, copy: &HostCopy, record_type: RecordType) -> Vec<athleticstandard::model::CurrentRecord> {
    let options = ListOptions { record_type: Some(record_type), include_deleted: false, limit: 1000 };
    runtime()
        .block_on(host.state.storage.read(&copy.athlete.resource_id, move |store| store.list_records(&options)))
        .unwrap()
}

/// The benchmark result gets a new score on the copy, as another chat could
/// correct it, so a grade of it would now say something else.
fn rescore(host: &Host, copy: &HostCopy, result: &str) {
    let current = copy_records(host, copy, RecordType::BenchmarkResult)
        .into_iter()
        .find(|record| record.record_id == result)
        .unwrap();
    let mut data = current.data.to_value();
    let score = data["score"].as_object_mut().unwrap();
    let field = score.keys().next().unwrap().clone();
    let value = score[&field].as_f64().unwrap();
    score.insert(field, json!(value + 7.0));
    let inputs = json!({ "record_id": result, "revision": current.current_revision, "data": data });
    let corrected = on_copy(copy, "correct", inputs, RunMode::Save);
    assert_eq!(corrected.ran.status, 0, "{corrected:?}");
}

/// A `grade` save on the copy plans the grade again from the record, so it
/// saves only when that plan is the one its preview showed, with the inputs in
/// any order (spec section 12.4).
#[test]
fn a_grade_on_the_copy_saves_only_what_its_preview_showed() {
    let (host, copy) = graded_copy();
    let prediction = copy_records(&host, &copy, RecordType::Prediction).remove(0).record_id;
    let result = copy_records(&host, &copy, RecordType::BenchmarkResult).remove(0).record_id;
    let before = copy_records(&host, &copy, RecordType::PredictionGrade).len();
    let inputs = json!({ "prediction_id": prediction, "result": result });
    let reordered = json!({ "result": result, "prediction_id": prediction });

    for save in [&inputs, &reordered] {
        let preview = on_copy(&copy, "grade", inputs.clone(), RunMode::Preview);
        assert_eq!(preview.ran.status, 0, "{preview:?}");
        rescore(&host, &copy, &result);
        let saved = on_copy(&copy, "grade", save.clone(), RunMode::Save);
        assert_eq!(saved.ran.status, 1, "the grade would differ from its preview: {saved:?}");
        assert!(saved.ran.stderr.contains("preview again"), "{saved:?}");
        assert_eq!(copy_records(&host, &copy, RecordType::PredictionGrade).len(), before, "nothing was graded");
    }

    // A new preview shows the new grade, and its save goes ahead.
    let preview = on_copy(&copy, "grade", inputs.clone(), RunMode::Preview);
    assert_eq!(preview.ran.status, 0, "{preview:?}");
    let saved = on_copy(&copy, "grade", reordered, RunMode::Save);
    assert_eq!(saved.ran.status, 0, "{saved:?}");
    assert_eq!(copy_records(&host, &copy, RecordType::PredictionGrade).len(), before + 1);
}
