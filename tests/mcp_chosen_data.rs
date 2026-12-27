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
