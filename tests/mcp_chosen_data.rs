//! What an AI app with chosen data sees and changes through the connector
//! (spec section 13.1, D374, D378). Each test runs calls through
//! `local::execute`, the path `ath mcp serve`, a linked computer, and the
//! host's copy share, on a copy of the demo record. Every value is invented.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use athleticstandard::mcp::handler::{self, ToolCall};
use athleticstandard::mcp::local;
use athleticstandard::mcp::run::Mode;
use athleticstandard::mcp::settings::Access;
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::{json, Value};

/// The demo workout.
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";

/// A copy of the demo record in a private folder.
fn demo() -> (common::Folder, PathBuf) {
    let folder = common::private_folder();
    let path = folder.path().join("athlete.ath.sqlite");
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
    std::fs::copy(demo, &path).unwrap();
    (folder, path)
}

fn chosen(categories: &[&str], changes: bool) -> Access {
    Access::Choose { categories: categories.iter().map(|name| name.to_string()).collect(), changes }
}

/// What the app gets for one call, as the connector sends it: the tool
/// result an MCP app reads.
fn call(record: &Path, access: &Access, tool: &str, inputs: Value, mode: Mode) -> Value {
    let call = ToolCall {
        tool: tool.into(),
        inputs: inputs.as_object().cloned().unwrap(),
        mode,
        confirmation: None,
        confirmed_list: None,
        agent: Some("probe".into()),
        agent_version: None,
        files: Vec::new(),
    };
    let result = match local::execute(&call, record, &BTreeMap::new(), access, false, None) {
        Ok(executed) => handler::result(mode, &executed),
        Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    };
    serde_json::to_value(result).unwrap()
}

fn read(record: &Path, access: &Access, tool: &str, inputs: Value) -> Value {
    call(record, access, tool, inputs, Mode::Run)
}

fn failed(result: &Value) -> bool {
    result["isError"] == true
}

/// The current record with this ID, read with full access.
fn current(record: &Path, id: &str) -> Value {
    let shown = read(record, &Access::Full, "records_show", json!({ "record_id": id }));
    assert!(!failed(&shown), "{shown}");
    shown["structuredContent"]["record"].clone()
}

/// Correct a record with full access, as the athlete on the terminal would.
fn correct_fully(record: &Path, id: &str, data: Value) -> u64 {
    let revision = current(record, id)["current_revision"].as_u64().unwrap();
    let saved = call(
        record,
        &Access::Full,
        "correct",
        json!({ "record_id": id, "revision": revision, "data": data }),
        Mode::Save,
    );
    assert!(!failed(&saved), "{saved}");
    revision + 1
}

/// The demo workout with a description only the athlete reads: free text is
/// `personal_notes`.
fn workout_with_secret(record: &Path) -> (Value, u64) {
    let mut data = current(record, WORKOUT)["data"].clone();
    data["description"] = json!("SECRET easy loop past the old mill");
    let revision = correct_fully(record, WORKOUT, data.clone());
    (data, revision)
}

#[test]
fn a_failed_correction_with_chosen_data_shows_nothing_the_app_cannot_read() {
    let (_folder, record) = demo();
    let (mut data, revision) = workout_with_secret(&record);
    let access = chosen(&["completed_workouts"], true);
    data.as_object_mut().unwrap().remove("description");
    data["activity_type"] = json!("rowing");
    // A stale revision, and data the record cannot hold, both fail after the
    // connector put the hidden description back.
    let mut bad = data.clone();
    bad["activity_type"] = json!(42);
    for (inputs, mode) in [
        (json!({ "record_id": WORKOUT, "revision": revision - 1, "data": data.clone() }), Mode::Save),
        (json!({ "record_id": WORKOUT, "revision": revision, "data": bad.clone() }), Mode::Save),
        (json!({ "record_id": WORKOUT, "revision": revision - 1, "data": data.clone() }), Mode::Preview),
    ] {
        let result = call(&record, &access, "correct", inputs, mode);
        assert!(!result.to_string().contains("SECRET"), "the app reads the hidden description: {result}");
        assert!(!result.to_string().contains("athlete.ath.sqlite"), "the app reads the record's path: {result}");
    }
    assert_eq!(current(&record, WORKOUT)["current_revision"], revision, "nothing was saved");
}

/// The record ID of the only record of this type.
fn only(record: &Path, record_type: &str) -> String {
    let listed = read(record, &Access::Full, "records_list", json!({ "type": record_type }));
    let records = listed["structuredContent"]["records"].as_array().unwrap();
    assert_eq!(records.len(), 1, "{listed}");
    records[0]["record_id"].as_str().unwrap().to_string()
}

#[test]
fn a_correction_with_chosen_data_takes_only_a_data_object() {
    let (_folder, record) = demo();
    let profile = only(&record, "athlete_profile");
    let before = current(&record, &profile);
    let revision = before["current_revision"].clone();
    let access = chosen(&["profile_basics"], true);
    // A model can send the data as JSON text, or as nothing at all. Neither is
    // an empty profile.
    for data in [json!("{\"display_units\":\"imperial\"}"), Value::Null, json!(["display_units"])] {
        for mode in [Mode::Preview, Mode::Save] {
            let inputs = json!({ "record_id": profile, "revision": revision, "data": data });
            let result = call(&record, &access, "correct", inputs, mode);
            assert!(failed(&result), "{data} is refused: {result}");
            assert!(result.to_string().contains("data must be a complete record data object"), "{result}");
        }
    }
    let after = current(&record, &profile);
    assert_eq!(after["current_revision"], revision, "nothing was saved");
    assert_eq!(after["data"], before["data"], "the profile keeps every field");
}

/// Make the demo workout look like one saved before 3.0.0, which could hold
/// the retired heart rate fields (D301). A write today refuses them, so they
/// go straight into the stored copies.
fn retired_fields(record: &Path, fields: &[(&str, i64)]) {
    let connection = rusqlite::Connection::open(record).unwrap();
    for (field, value) in fields {
        for (table, column) in [("record_revisions", "record_json"), ("workout_sessions", "data_json")] {
            connection
                .execute(
                    &format!("UPDATE {table} SET {column} = json_set({column}, '$.{field}', ?2) WHERE record_id = ?1"),
                    rusqlite::params![WORKOUT, value],
                )
                .unwrap();
        }
    }
}

#[test]
fn a_correction_with_chosen_data_never_shows_or_drops_a_hidden_retired_field() {
    let (_folder, record) = demo();
    retired_fields(&record, &[("resting_heart_rate_bpm", 47), ("maximum_heart_rate_bpm", 193)]);
    assert_eq!(current(&record, WORKOUT)["data"]["resting_heart_rate_bpm"], 47);
    // The resting heart rate is daily_heart and the maximum is
    // training_performance, so this app reads neither.
    let access = chosen(&["completed_workouts"], true);
    let shown = read(&record, &access, "records_show", json!({ "record_id": WORKOUT }));
    let mut data = shown["structuredContent"]["record"]["data"].clone();
    assert!(data.get("resting_heart_rate_bpm").is_none() && data.get("maximum_heart_rate_bpm").is_none(), "{data}");
    data["activity_type"] = json!("rowing");
    let inputs = json!({ "record_id": WORKOUT, "revision": 1, "data": data });
    for mode in [Mode::Preview, Mode::Save] {
        let result = call(&record, &access, "correct", inputs.clone(), mode);
        let text = result.to_string();
        assert!(failed(&result), "a correction would drop a field the app cannot read: {result}");
        assert!(!text.contains("\"value\":47") && !text.contains("\"value\":193"), "{result}");
        assert!(text.contains("full access"), "{result}");
    }
    let stored = current(&record, WORKOUT);
    assert_eq!(stored["current_revision"], 1, "nothing was saved");
    assert_eq!(stored["data"]["resting_heart_rate_bpm"], 47, "the hidden value stays");

    // An app that reads both fields sees them dropped in the preview, as the
    // athlete on the terminal does, and the save drops them.
    let both = chosen(&["completed_workouts", "daily_heart", "training_performance"], true);
    let shown = read(&record, &both, "records_show", json!({ "record_id": WORKOUT }));
    let data = shown["structuredContent"]["record"]["data"].clone();
    assert_eq!(data["resting_heart_rate_bpm"], 47, "{shown}");
    let inputs = json!({ "record_id": WORKOUT, "revision": 1, "data": data });
    let preview = call(&record, &both, "correct", inputs.clone(), Mode::Preview);
    assert!(!failed(&preview), "{preview}");
    assert_eq!(preview["structuredContent"]["dropped_fields"].as_array().map(Vec::len), Some(2), "{preview}");
    let saved = call(&record, &both, "correct", inputs, Mode::Save);
    assert!(!failed(&saved), "{saved}");
    assert!(current(&record, WORKOUT)["data"].get("resting_heart_rate_bpm").is_none());
}

/// The demo record's database ID.
const DATABASE: &str = "01890f3e-e7d3-7cc0-88c8-000000000001";
/// A record ID the demo record does not hold.
const MISSING: &str = "01890f3e-e7d3-7cc0-88c8-0000000000ff";

/// The app gets the same answer for a hidden record as for a missing one,
/// apart from the ID it named.
fn same_as_missing(hidden: &Value, hidden_id: &str, missing: &Value) {
    let hidden = hidden.to_string().replace(hidden_id, MISSING);
    assert_eq!(hidden, missing.to_string(), "a hidden record looks different from a missing one");
}

#[test]
fn a_lookup_with_chosen_data_finds_only_what_the_app_may_see() {
    let (_folder, record) = demo();
    let goal = only(&record, "goal");
    let access = chosen(&["completed_workouts"], false);
    let workout = read(&record, &access, "lookup", json!({ "reference": WORKOUT }));
    assert_eq!(workout["structuredContent"]["answer"], "available", "{workout}");
    for form in ["{id}", "{id}@1", "athleticstandard:{database}/{id}@1"] {
        let reference = |id: &str| form.replace("{id}", id).replace("{database}", DATABASE);
        let hidden = read(&record, &access, "lookup", json!({ "reference": reference(&goal) }));
        assert!(!hidden.to_string().contains("\"goal\""), "the app learns the record's type: {hidden}");
        let missing = read(&record, &access, "lookup", json!({ "reference": reference(MISSING) }));
        same_as_missing(&hidden, &goal, &missing);
    }
    // An erased record leaves only a marker without its category, so chosen
    // data cannot tell whether the app could see it. The athlete confirms the
    // ID for the list the connector's preview names.
    let preview = ToolCall {
        tool: "erase".into(),
        inputs: json!({ "record_id": goal, "revision": 1 }).as_object().cloned().unwrap(),
        mode: Mode::Preview,
        confirmation: None,
        confirmed_list: None,
        agent: None,
        agent_version: None,
        files: Vec::new(),
    };
    let previewed = local::execute(&preview, &record, &BTreeMap::new(), &Access::Full, false, None).unwrap();
    let tool = athleticstandard::mcp::catalog::find("erase").unwrap();
    let shown = athleticstandard::mcp::confirm::shown(tool, previewed.value.as_ref().unwrap()).unwrap();
    let erase = ToolCall { mode: Mode::Save, confirmation: Some(goal.clone()), confirmed_list: shown.list, ..preview };
    let erased = local::execute(&erase, &record, &BTreeMap::new(), &Access::Full, false, None).unwrap();
    assert_eq!(erased.ran.status, 0, "{:?}", erased.ran);
    let reference = |id: &str| json!({ "reference": format!("athleticstandard:{DATABASE}/{id}@1") });
    let full = read(&record, &Access::Full, "lookup", reference(&goal));
    assert_eq!(full["structuredContent"]["answer"], "erased", "{full}");
    let goals = chosen(&["goals_and_events"], false);
    let hidden = read(&record, &goals, "lookup", reference(&goal));
    same_as_missing(&hidden, &goal, &read(&record, &goals, "lookup", reference(MISSING)));
}

#[test]
fn every_tool_that_names_a_record_answers_for_a_hidden_one_as_for_a_missing_one() {
    let (_folder, record) = demo();
    let recording = only(&record, "device_recording");
    let result = only(&record, "benchmark_result");
    // The power recording is workout_streams, and this app reads only
    // completed workouts.
    let workouts = chosen(&["completed_workouts"], true);
    for (tool, inputs, mode) in [
        ("records_show", json!({ "record_id": "{id}" }), Mode::Run),
        ("records_show", json!({ "record_id": "{id}", "history": true, "links": true }), Mode::Run),
        ("recordings", json!({ "recording": "{id}" }), Mode::Run),
        ("correct", json!({ "record_id": "{id}", "revision": 1, "data": {} }), Mode::Preview),
        ("correct", json!({ "record_id": "{id}", "revision": 1, "data": {} }), Mode::Save),
        ("delete", json!({ "record_id": "{id}", "revision": 1 }), Mode::Preview),
        ("delete", json!({ "record_id": "{id}", "revision": 1 }), Mode::Save),
    ] {
        let with = |id: &str| serde_json::from_str::<Value>(&inputs.to_string().replace("{id}", id)).unwrap();
        let hidden = call(&record, &workouts, tool, with(&recording), mode);
        assert!(failed(&hidden), "{tool}: {hidden}");
        same_as_missing(&hidden, &recording, &call(&record, &workouts, tool, with(MISSING), mode));
    }
    // The workout and the result are completed workouts, which this app does
    // not read.
    let sleep = chosen(&["daily_sleep", "continuous_heart"], true);
    for (tool, inputs, mode, id) in [
        (
            "calculate",
            json!({ "operation": "workout-drift", "quantity": "heart_rate", "session": "{id}" }),
            Mode::Run,
            WORKOUT,
        ),
        ("link", json!({ "result_id": "{id}", "session_id": WORKOUT, "revision": 1 }), Mode::Preview, result.as_str()),
        ("link", json!({ "result_id": result, "session_id": "{id}", "revision": 1 }), Mode::Save, WORKOUT),
    ] {
        let with = |id: &str| serde_json::from_str::<Value>(&inputs.to_string().replace("{id}", id)).unwrap();
        let hidden = call(&record, &sleep, tool, with(id), mode);
        assert!(failed(&hidden), "{tool}: {hidden}");
        // The other ID in a link is hidden too, and stays as the app sent it.
        let missing = call(&record, &sleep, tool, with(MISSING), mode);
        same_as_missing(&hidden, id, &missing);
    }
    assert_eq!(current(&record, WORKOUT)["current_revision"], 1, "nothing was saved");
}

/// A route recorded during the demo workout, and heart rate recorded through
/// a night with no workout. The demo's own power recording belongs to the
/// workout.
const ROUTE: &str = "01890f3e-e7d3-7cc0-88c8-0000000000a1";
const NIGHT_HEART: &str = "01890f3e-e7d3-7cc0-88c8-0000000000a2";
const POWER: &str = "01890f3e-e7d3-7cc0-88c8-000000000024";

fn add_recordings(record: &Path) {
    use athleticstandard::model::{Reading, ReadingValue, RecordActor, RecordData, RecordType};
    use athleticstandard::store::recording::RecordingReadings;
    use athleticstandard::store::{Changes, NewRecord, OpenOptions, Store};
    let recording = |id: &str, quantity: &str, unit: &str, start: &str, workout: Option<&str>| {
        let mut data = json!({ "source_id": "01890f3e-e7d3-7cc0-88c8-000000000003", "received_at": "2026-08-11T09:00:00.000Z",
            "received_at_basis": "import_time", "quantity": quantity, "unit": unit, "reading_kind": "instant",
            "start_at": start, "end_at": start, "window_ms": 3_000_000, "reading_count": 0, "blocks": [],
            "input_start_timestamp": { "timestamp_text": start, "utc_offset_text": "Z",
                "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" } });
        if let Some(workout) = workout {
            data["workout_session_id"] = json!(workout);
        }
        let data = athleticstandard::json::parse(&data.to_string()).unwrap();
        let mut record =
            NewRecord::new(RecordData::decode(RecordType::DeviceRecording, &data).unwrap(), RecordActor::Athlete);
        record.record_id = Some(id.into());
        record
    };
    let readings = |value: &dyn Fn(u64) -> ReadingValue| -> Vec<Reading> {
        (0..10).map(|second| Reading { offset_ms: second * 1000, value: value(second), duration_ms: None }).collect()
    };
    let mut store = Store::open(record, OpenOptions { read_only: false, allow_outdated_schema: false }).unwrap();
    store
        .apply(Changes {
            creates: vec![
                recording(ROUTE, "position", "deg", "2026-08-10T17:25:00.000Z", Some(WORKOUT)),
                recording(NIGHT_HEART, "heart_rate", "bpm", "2026-08-11T03:00:00.000Z", None),
            ],
            recording_readings: vec![
                RecordingReadings {
                    record_id: ROUTE.into(),
                    readings: readings(&|second| ReadingValue::Position(12.3456 + second as f64 * 1e-4, 98.7654)),
                },
                RecordingReadings {
                    record_id: NIGHT_HEART.into(),
                    readings: readings(&|second| ReadingValue::Number(51.0 + second as f64)),
                },
            ],
            ..Changes::default()
        })
        .unwrap();
}

/// The recordings across two days that hold the demo workout and the night
/// after it, given as exact instants so no time zone is read.
fn across(quantity: &str) -> Value {
    json!({ "quantity": quantity, "from": "2026-08-10T00:00:00.000Z", "to": "2026-08-11T23:59:59.999Z" })
}

#[test]
fn recordings_with_chosen_data_need_every_category_their_readings_can_be_in() {
    let (_folder, record) = demo();
    add_recordings(&record);
    let full = read(&record, &Access::Full, "recordings", across("position"));
    assert!(full.to_string().contains("12.3456"), "the route is there: {full}");

    // A position is always location. A heart rate recording is
    // workout_streams in a workout and continuous_heart outside one.
    let workouts = chosen(&["completed_workouts"], false);
    for quantity in ["position", "heart_rate"] {
        let refused = read(&record, &workouts, "recordings", across(quantity));
        assert!(failed(&refused), "{quantity} readings reach the app: {refused}");
        assert!(!refused.to_string().contains("12.3456") && !refused.to_string().contains("51"), "{refused}");
        // The refusal does not depend on what the record holds, so it says
        // nothing about whether there are readings.
        let empty =
            json!({ "quantity": quantity, "from": "2020-01-01T00:00:00.000Z", "to": "2020-01-02T00:00:00.000Z" });
        assert_eq!(read(&record, &workouts, "recordings", empty), refused, "{quantity}");
    }
    let hidden = read(&record, &workouts, "recordings", json!({ "recording": ROUTE }));
    same_as_missing(&hidden, ROUTE, &read(&record, &workouts, "recordings", json!({ "recording": MISSING })));

    // With location the route is shared, and with the categories of both
    // kinds of heart rate recording, heart rate is too.
    let route = read(&record, &chosen(&["completed_workouts", "location"], false), "recordings", across("position"));
    assert!(!failed(&route) && route.to_string().contains("12.3456"), "{route}");
    let heart = chosen(&["workout_streams", "continuous_heart"], false);
    let night = read(&record, &heart, "recordings", across("heart_rate"));
    assert!(!failed(&night) && night.to_string().contains("51"), "{night}");

    // Workout streams alone: one recording by its ID, but not a time range,
    // which could also hold power recorded outside a workout.
    let streams = chosen(&["workout_streams"], false);
    let power = read(&record, &streams, "recordings", json!({ "recording": POWER }));
    assert!(!failed(&power), "{power}");
    assert!(
        power["structuredContent"]["recordings"][0].get("workout_session_id").is_none(),
        "the workout is hidden: {power}"
    );
    assert!(failed(&read(&record, &streams, "recordings", across("power"))));
    let both = chosen(&["workout_streams", "daily_activity", "completed_workouts"], false);
    let power = read(&record, &both, "recordings", across("power"));
    assert!(!failed(&power), "{power}");
    assert_eq!(power["structuredContent"]["recordings"][0]["workout_session_id"], WORKOUT, "{power}");
}

/// Step counts every five minutes for three and a half days, more than a
/// calculation receipt lists, and a heart rate at noon on three of the days.
fn add_steps_and_heart_rate(record: &Path) {
    use athleticstandard::model::time::{format_utc_millis, parse_utc_timestamp};
    use athleticstandard::model::{RecordActor, RecordData, RecordType};
    use athleticstandard::store::{Changes, NewRecord, OpenOptions, Store};
    let sample = |quantity: &str, at: String, value: f64, unit: &str| {
        let data = json!({ "source_id": "01890f3e-e7d3-7cc0-88c8-000000000003", "received_at": "2026-08-09T12:00:00.000Z",
            "received_at_basis": "import_time", "quantity": quantity, "recorded_at": at,
            "input_timestamp": { "timestamp_text": at, "utc_offset_text": "Z",
                "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" },
            "value": { "standard_value": value, "standard_unit": unit, "input_value": value, "input_unit": unit } });
        let data = athleticstandard::json::parse(&data.to_string()).unwrap();
        NewRecord::new(RecordData::decode(RecordType::MeasurementSample, &data).unwrap(), RecordActor::Athlete)
    };
    let start = parse_utc_timestamp("2026-08-05T00:00:00.000Z").unwrap();
    let mut creates: Vec<NewRecord> = (0..1_005)
        .map(|index| sample("steps", format_utc_millis(start + index * 300_000), (index % 40) as f64, "count"))
        .collect();
    for day in 0..3 {
        let noon = format_utc_millis(start + day * 86_400_000 + 43_200_000);
        creates.push(sample("heart_rate", noon, 60.0 + day as f64, "bpm"));
    }
    let mut store = Store::open(record, OpenOptions { read_only: false, allow_outdated_schema: false }).unwrap();
    store.apply(Changes { creates, ..Changes::default() }).unwrap();
}

/// A calculation over August in UTC, so no saved time zone is read.
fn over_august(operation: &str, quantity: &str, other: Option<&str>) -> Value {
    let mut inputs = json!({ "operation": operation, "quantity": quantity, "from": "2026-08-01", "to": "2026-08-31", "timezone": "UTC" });
    if let Some(other) = other {
        inputs["other_quantity"] = json!(other);
    }
    inputs
}

#[test]
fn a_calculation_with_chosen_data_needs_every_category_it_can_read() {
    let (_folder, record) = demo();
    add_steps_and_heart_rate(&record);
    let correlation = over_august("correlation", "steps", Some("heart_rate"));
    let full = read(&record, &Access::Full, "calculate", correlation.clone());
    assert_eq!(full["structuredContent"]["input"]["references_truncated"], true, "{full}");
    assert!(full.to_string().contains("paired_dates"), "{full}");

    // Steps are daily_activity, and heart rate samples are continuous_heart.
    // The first thousand inputs the receipt lists are all steps.
    let activity = chosen(&["daily_activity"], false);
    let refused = read(&record, &activity, "calculate", correlation);
    assert!(failed(&refused), "the heart rate days reach the app: {refused}");
    assert!(!refused.to_string().contains("2026-08-05"), "{refused}");
    // The refusal is the same when there is nothing to read.
    let mut empty = over_august("correlation", "steps", Some("heart_rate"));
    empty["from"] = json!("2020-01-01");
    empty["to"] = json!("2020-01-31");
    assert_eq!(read(&record, &activity, "calculate", empty), refused);
    for hidden in [over_august("summary", "heart_rate", None), over_august("coverage", "hrv_sdnn", None)] {
        let result = read(&record, &activity, "calculate", hidden.clone());
        assert!(failed(&result), "{hidden}: {result}");
    }
    // A sleep's average heart rate is daily_heart, beside the sleep itself.
    let sessions = json!({ "operation": "provider-period-summary", "record_kind": "session-summary",
        "quantity": "average_heart_rate", "period_type": "oura_sleep_day" });
    let sleep = read(&record, &chosen(&["daily_sleep", "completed_workouts"], false), "calculate", sessions);
    assert!(failed(&sleep) && sleep.to_string().contains("daily_heart"), "{sleep}");

    // Steps alone read only what the app may see, however many there are.
    let steps = read(&record, &activity, "calculate", over_august("summary", "steps", None));
    assert!(!failed(&steps), "{steps}");
    assert_eq!(steps["structuredContent"]["input"]["record_count"], 1_005, "{steps}");
    let both = chosen(&["daily_activity", "continuous_heart"], false);
    let shared = read(&record, &both, "calculate", over_august("correlation", "steps", Some("heart_rate")));
    assert!(!failed(&shared) && shared.to_string().contains("paired_dates"), "{shared}");
}

fn reports(record: &Path) -> Vec<Value> {
    let listed = read(record, &Access::Full, "records_list", json!({ "type": "athlete_report" }));
    listed["structuredContent"]["records"].as_array().cloned().unwrap_or_default()
}

#[test]
fn a_log_saves_only_what_its_preview_showed() {
    let (_folder, record) = demo();
    let knee =
        json!({ "entry": "left knee pain gradually since yesterday", "answer": { "training_impact": "reduced" } });
    let preview = call(&record, &Access::Full, "log", knee.clone(), Mode::Preview);
    assert!(!failed(&preview), "{preview}");
    let planned = &preview["structuredContent"]["records"][0]["data"];
    assert_eq!(planned["problem_status"], "new", "{preview}");
    let before = reports(&record).len();

    // Before the athlete approves, another app logs the same knee. The same
    // inputs would now ask whether it is the same problem, and save a report
    // without a problem status.
    let other = json!({ "entry": "left knee pain gradually since monday", "answer": { "training_impact": "full" } });
    assert!(!failed(&call(&record, &Access::Full, "log", other, Mode::Save)));
    let saved = call(&record, &Access::Full, "log", knee.clone(), Mode::Save);
    assert!(failed(&saved), "the save differs from the preview the athlete saw: {saved}");
    assert!(saved.to_string().contains("preview"), "{saved}");
    assert_eq!(reports(&record).len(), before + 1, "only the other app's report was saved");

    // A new preview shows the question, and its save goes ahead.
    let again = call(&record, &Access::Full, "log", knee.clone(), Mode::Preview);
    assert_eq!(again["structuredContent"]["questions"][0]["id"], "same_problem", "{again}");
    let saved = call(&record, &Access::Full, "log", knee, Mode::Save);
    assert!(!failed(&saved), "{saved}");
    assert_eq!(reports(&record).len(), before + 2);

    // A change elsewhere in the record leaves the plan as it was, so the save
    // goes ahead.
    let quads = json!({ "entry": "sore quads 4/5" });
    assert!(!failed(&call(&record, &Access::Full, "log", quads.clone(), Mode::Preview)));
    let elsewhere = json!({ "entry": "slept badly 2/5" });
    assert!(!failed(&call(&record, &Access::Full, "log", elsewhere, Mode::Save)));
    let saved = call(&record, &Access::Full, "log", quads, Mode::Save);
    assert!(!failed(&saved), "{saved}");
}

#[test]
fn a_series_the_app_may_not_read_is_refused_whether_or_not_it_has_readings() {
    let (_folder, record) = demo();
    // The demo holds one heart rate sample, on 9 August.
    let held =
        json!({ "quantity": "heart_rate", "from": "2026-08-09T00:00:00.000Z", "to": "2026-08-09T23:59:59.999Z" });
    let none =
        json!({ "quantity": "heart_rate", "from": "2020-01-01T00:00:00.000Z", "to": "2020-01-01T23:59:59.999Z" });
    assert!(!failed(&read(&record, &Access::Full, "series", held.clone())));
    let workouts = chosen(&["completed_workouts"], false);
    let refused = read(&record, &workouts, "series", held);
    assert!(failed(&refused), "{refused}");
    assert_eq!(read(&record, &workouts, "series", none), refused, "an empty range says the same");
}

/// The demo athlete's saved time zone, which is location data.
const SAVED_ZONE: &str = "America/Chicago";

#[test]
fn a_read_by_calendar_day_needs_location_or_a_time_zone_from_the_app() {
    let (_folder, record) = demo();
    add_steps_and_heart_rate(&record);
    add_recordings(&record);
    let days = json!({ "quantity": "steps" });
    let full = read(&record, &Access::Full, "series", days.clone());
    assert!(full.to_string().contains(SAVED_ZONE), "{full}");

    // Steps, power in and out of workouts, and no location.
    let activity = chosen(&["daily_activity", "workout_streams"], false);
    let power_days = json!({ "quantity": "power", "from": "2026-08-10", "to": "2026-08-11" });
    for (tool, inputs) in [
        ("series", days.clone()),
        ("series", json!({ "quantity": "steps", "raw": true, "from": "2026-08-05", "to": "2026-08-06" })),
        ("calculate", json!({ "operation": "summary", "quantity": "steps", "group": "day" })),
        ("calculate", json!({ "operation": "baseline", "quantity": "steps" })),
        ("calculate", json!({ "operation": "coverage", "quantity": "steps" })),
        ("recordings", power_days.clone()),
    ] {
        let result = read(&record, &activity, tool, inputs.clone());
        assert!(failed(&result), "{tool} {inputs}: {result}");
        assert!(!result.to_string().contains(SAVED_ZONE), "{tool} {inputs}: {result}");
        // The app can give the time zone itself.
        let mut given = inputs.clone();
        given["timezone"] = json!("UTC");
        let result = read(&record, &activity, tool, given);
        assert!(!failed(&result), "{tool} {inputs} in UTC: {result}");
    }
    // Exact UTC instants need no time zone.
    for (tool, inputs) in [
        (
            "series",
            json!({ "quantity": "steps", "raw": true, "from": "2026-08-05T00:00:00.000Z", "to": "2026-08-05T01:00:00.000Z" }),
        ),
        ("calculate", json!({ "operation": "summary", "quantity": "steps" })),
        ("recordings", across("power")),
    ] {
        let result = read(&record, &activity, tool, inputs.clone());
        assert!(!failed(&result), "{tool} {inputs}: {result}");
        assert!(!result.to_string().contains(SAVED_ZONE), "{tool} {inputs}: {result}");
    }
    // With location the saved time zone is used, as on the terminal.
    let located = chosen(&["daily_activity", "location"], false);
    let result = read(&record, &located, "series", days);
    assert!(!failed(&result) && result.to_string().contains(SAVED_ZONE), "{result}");
}

/// A save of `log` is compared with its preview whatever order the app sends
/// the inputs in: a chat app can write the same inputs in another order on
/// the next call.
#[test]
fn a_log_save_with_its_inputs_in_another_order_is_compared_with_its_preview() {
    let (_folder, record) = demo();
    let knee =
        json!({ "entry": "left knee pain gradually since yesterday", "answer": { "training_impact": "reduced" } });
    let reordered =
        json!({ "answer": { "training_impact": "reduced" }, "entry": "left knee pain gradually since yesterday" });
    let preview = call(&record, &Access::Full, "log", knee.clone(), Mode::Preview);
    assert_eq!(preview["structuredContent"]["records"][0]["data"]["problem_status"], "new", "{preview}");
    let before = reports(&record).len();

    // Another report of the same knee, so the same inputs would now ask
    // whether it is the same problem.
    let other = json!({ "entry": "left knee pain gradually since monday", "answer": { "training_impact": "full" } });
    assert!(!failed(&call(&record, &Access::Full, "log", other, Mode::Save)));
    let saved = call(&record, &Access::Full, "log", reordered.clone(), Mode::Save);
    assert!(failed(&saved), "the save differs from the preview the athlete saw: {saved}");
    assert!(saved.to_string().contains("preview again"), "{saved}");
    assert_eq!(reports(&record).len(), before + 1, "only the other report was saved");

    // A preview in one order and its save in the other go ahead.
    assert!(!failed(&call(&record, &Access::Full, "log", knee, Mode::Preview)));
    let saved = call(&record, &Access::Full, "log", reordered, Mode::Save);
    assert!(!failed(&saved), "{saved}");
    assert_eq!(reports(&record).len(), before + 2);
}

/// A deletion takes every part of the record, so with chosen data the app must
/// be given each part's category: heart-rate samples need `workout_streams`
/// (D409).
#[test]
fn a_delete_with_chosen_data_needs_each_part_it_takes() {
    let (_folder, record) = demo();
    let mut data = current(&record, WORKOUT)["data"].clone();
    data["heart_rate_samples"] = json!([{ "offset_ms": 0, "bpm": 140 }, { "offset_ms": 1000, "bpm": 142 }]);
    let revision = correct_fully(&record, WORKOUT, data);
    let inputs = json!({ "record_id": WORKOUT, "revision": revision });
    let workouts = chosen(&["completed_workouts", "training_performance"], true);
    for mode in [Mode::Preview, Mode::Save] {
        let refused = call(&record, &workouts, "delete", inputs.clone(), mode);
        assert!(failed(&refused), "{refused}");
        let said = "this app cannot read heart_rate_samples, so it cannot delete this record";
        assert!(refused.to_string().contains(said), "{refused}");
    }
    assert_eq!(current(&record, WORKOUT)["is_deleted"], false, "the workout is still there");
    let streams = chosen(&["completed_workouts", "training_performance", "workout_streams"], true);
    let deleted = call(&record, &streams, "delete", inputs, Mode::Save);
    assert!(!failed(&deleted), "{deleted}");
}

/// A save of `grade` plans the grade again from the record, so it is compared
/// with its preview as a save of `log` is (spec section 12.4).
#[test]
fn a_grade_saves_only_what_its_preview_showed() {
    let (_folder, record) = demo();
    let prediction = only(&record, "prediction");
    let result = only(&record, "benchmark_result");
    let inputs = json!({ "prediction_id": prediction, "result": result });
    let grades = |record: &Path| {
        let listed = read(record, &Access::Full, "records_list", json!({ "type": "prediction_grade" }));
        listed["structuredContent"]["records"].as_array().map_or(0, Vec::len)
    };
    let before = grades(&record);
    let preview = call(&record, &Access::Full, "grade", inputs.clone(), Mode::Preview);
    assert!(!failed(&preview), "{preview}");

    // Another app corrects the result's score before the athlete approves.
    let mut data = current(&record, &result)["data"].clone();
    let score = data["score"].as_object_mut().unwrap();
    let field = score.keys().next().unwrap().clone();
    let value = score[&field].as_f64().unwrap();
    score.insert(field, json!(value + 7.0));
    correct_fully(&record, &result, data);
    let saved = call(&record, &Access::Full, "grade", inputs.clone(), Mode::Save);
    assert!(failed(&saved), "the grade differs from the preview the athlete saw: {saved}");
    assert!(saved.to_string().contains("preview again"), "{saved}");
    assert_eq!(grades(&record), before, "nothing was graded");

    // A new preview, and its save goes ahead.
    assert!(!failed(&call(&record, &Access::Full, "grade", inputs.clone(), Mode::Preview)));
    let saved = call(&record, &Access::Full, "grade", inputs, Mode::Save);
    assert!(!failed(&saved), "{saved}");
    assert_eq!(grades(&record), before + 1);
}

/// Add records after everything the record holds: `hidden` heart rate
/// variability readings, which an app given only `completed_workouts` cannot
/// see, then a copy of the demo workout, `workouts` times over, and then
/// `hidden` readings more. Returns the new workouts' IDs and the readings' IDs.
fn readings_around_workouts(record: &Path, workouts: usize, hidden: usize) -> (Vec<String>, Vec<String>) {
    use athleticstandard::model::{RecordData, RecordType};
    use athleticstandard::store::{Changes, NewRecord, OpenOptions, Store};
    let reading = current(record, "01890f3e-e7d3-7cc0-88c8-000000000007")["data"].clone();
    let workout = current(record, WORKOUT)["data"].clone();
    let athlete: athleticstandard::model::RecordActor = serde_json::from_str(r#"{"author_type":"athlete"}"#).unwrap();
    let mut second = 0i64;
    let mut made = |record_type: RecordType, data: &Value| {
        second += 1;
        NewRecord {
            created_at: Some(athleticstandard::model::time::format_utc_millis(1_796_000_000_000 + second * 1000)),
            ..NewRecord::new(RecordData::decode(record_type, data).unwrap(), athlete.clone())
        }
    };
    let mut creates = Vec::new();
    for round in 0..=workouts {
        for index in 0..hidden {
            let mut data = reading.clone();
            data["provider_record_id"] = json!(format!("invented-hidden-{round}-{index}"));
            creates.push(made(RecordType::PointMeasurement, &data));
        }
        if round < workouts {
            creates.push(made(RecordType::WorkoutSession, &workout));
        }
    }
    let mut store = Store::open(record, OpenOptions { read_only: false, allow_outdated_schema: false }).unwrap();
    let applied = store.apply(Changes { creates, ..Changes::default() }).unwrap();
    store.close().unwrap();
    let of = |record_type: RecordType| -> Vec<String> {
        applied
            .records
            .iter()
            .filter(|record| record.record_type() == record_type)
            .map(|record| record.record_id.clone())
            .collect()
    };
    (of(RecordType::WorkoutSession), of(RecordType::PointMeasurement))
}

fn listed_ids(result: &Value) -> Vec<String> {
    let records = result["structuredContent"]["records"].as_array().unwrap_or_else(|| panic!("{result}"));
    records.iter().map(|record| record["record_id"].as_str().unwrap().to_string()).collect()
}

/// With chosen data, records the app cannot see take no room in a list. The
/// list holds as many visible records as the limit allows, and `more` counts
/// only records the app may see, so it never shows that hidden ones exist.
#[test]
fn with_chosen_data_hidden_records_take_no_room_in_a_list() {
    let (_folder, record) = demo();
    let access = chosen(&["completed_workouts"], false);
    let before = listed_ids(&read(&record, &access, "records_list", json!({ "limit": 10000 })));
    let (workouts, hidden) = readings_around_workouts(&record, 2, 5);
    let visible: Vec<String> = before.iter().cloned().chain(workouts.iter().cloned()).collect();

    let all = read(&record, &access, "records_list", json!({ "limit": visible.len() }));
    assert_eq!(listed_ids(&all), visible, "every record the app may see fits the limit: {all}");
    assert_eq!(all["structuredContent"]["more"], false, "hidden readings after the last workout are not more: {all}");
    let short = read(&record, &access, "records_list", json!({ "limit": visible.len() - 1 }));
    assert_eq!(listed_ids(&short), visible[..visible.len() - 1]);
    assert_eq!(short["structuredContent"]["more"], true, "{short}");
    let typed = read(&record, &access, "records_list", json!({ "type": "workout_session", "limit": "2" }));
    assert_eq!(listed_ids(&typed)[1..], workouts[..1]);
    assert_eq!(typed["structuredContent"]["more"], true, "{typed}");
    // The readings the app may not see are not counted or named anywhere, and
    // a list of their type is empty and complete.
    let readings = read(&record, &access, "records_list", json!({ "type": "point_measurement", "limit": 1 }));
    assert_eq!(readings["structuredContent"], json!({ "records": [], "more": false }), "{readings}");
    for result in [&all, &short, &typed, &readings] {
        for id in &hidden {
            assert!(!result.to_string().contains(id.as_str()), "the app reads a hidden record: {result}");
        }
        assert!(!result.to_string().contains("athlete.ath.sqlite"), "the app reads the record's path: {result}");
    }
}

/// With chosen data, `newest` starts from the newest record the app may see.
#[test]
fn with_chosen_data_the_newest_records_are_the_newest_the_app_may_see() {
    let (_folder, record) = demo();
    let access = chosen(&["completed_workouts"], false);
    let (workouts, _hidden) = readings_around_workouts(&record, 2, 5);
    let newest = read(&record, &access, "records_list", json!({ "newest": true, "limit": 1 }));
    assert_eq!(listed_ids(&newest), workouts[1..], "{newest}");
    assert_eq!(newest["structuredContent"]["more"], true, "{newest}");
    let both = read(&record, &access, "records_list", json!({ "newest": true, "type": "workout_session", "limit": 2 }));
    assert_eq!(listed_ids(&both), [workouts[1].clone(), workouts[0].clone()], "{both}");
}

/// Every number inside a record's `data`, as it is written, with its path.
fn data_numbers(value: &Value, path: String, inside: bool, out: &mut Vec<(String, serde_json::Number)>) {
    match value {
        Value::Number(number) if inside => out.push((path, number.clone())),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                data_numbers(item, format!("{path}/{index}"), inside, out);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                data_numbers(item, format!("{path}/{key}"), inside || key == "data", out);
            }
        }
        _ => {}
    }
}

/// With chosen data, a list writes each number as full access writes it: a
/// whole number such as an average heart rate of 168 has no `.0`, so a typed
/// client reads the same kind of number whatever the app may see.
#[test]
fn with_chosen_data_a_list_writes_numbers_as_full_access_does() {
    let (_folder, record) = demo();
    let inputs = json!({ "type": "workout_session" });
    let numbers = |access: &Access| {
        let result = read(&record, access, "records_list", inputs.clone());
        assert!(!failed(&result), "{result}");
        let mut out = Vec::new();
        data_numbers(&result["structuredContent"], String::new(), false, &mut out);
        out
    };
    let full = numbers(&Access::Full);
    let shown =
        numbers(&chosen(&["completed_workouts", "training_performance", "daily_heart", "continuous_heart"], false));
    assert!(shown.iter().any(|(_, number)| number.as_u64() == Some(168)), "the app sees the heart rate: {shown:?}");
    for (path, number) in &shown {
        let same = full.iter().find(|(other, _)| other == path).map(|(_, number)| number.to_string());
        assert_eq!(Some(number.to_string()), same, "{path} is written differently with chosen data");
    }
}
