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
