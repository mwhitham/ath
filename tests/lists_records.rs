//! `ath records list` and its `records_list` tool say when more records exist
//! past the limit, start from the newest records when asked, and the workout
//! view never claims there are no workouts when the answer was cut off. Every
//! value is invented.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use athleticstandard::mcp::catalog;
use athleticstandard::mcp::handler::{self, ToolCall};
use athleticstandard::mcp::local;
use athleticstandard::mcp::run::Mode;
use athleticstandard::mcp::settings::Access;
use athleticstandard::mcp::views::View;
use athleticstandard::model::{RecordActor, RecordData, RecordType};
use athleticstandard::store::{Changes, CreateOptions, NewRecord, OpenOptions, Store};
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::{json, Value};

/// The demo source, reading, and workout that the invented records copy.
const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-000000000003";
const READING: &str = "01890f3e-e7d3-7cc0-88c8-000000000007";
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";

fn demo_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite")
}

/// A copy of the demo record in a private folder.
fn demo() -> (common::Folder, PathBuf) {
    let folder = common::private_folder();
    let path = folder.path().join("athlete.ath.sqlite");
    std::fs::copy(demo_path(), &path).unwrap();
    (folder, path)
}

/// The data of one demo record.
fn demo_data(record_id: &str) -> Value {
    let store = Store::open(demo_path(), OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    store.get_record(record_id).unwrap().unwrap().data.to_value()
}

fn athlete() -> RecordActor {
    serde_json::from_str(r#"{"author_type":"athlete"}"#).unwrap()
}

/// A new record made at `second` seconds past an invented instant, so the
/// list order is the order of the seconds.
fn made(record_type: RecordType, data: &Value, second: i64) -> NewRecord {
    NewRecord {
        created_at: Some(athleticstandard::model::time::format_utc_millis(1_796_000_000_000 + second * 1000)),
        ..NewRecord::new(RecordData::decode(record_type, data).unwrap(), athlete())
    }
}

/// A new record that holds a source, `readings` heart rate variability
/// readings, and then one workout, in that order.
fn readings_then_a_workout(readings: usize) -> (common::Folder, PathBuf) {
    let folder = common::private_folder();
    let path = folder.path().join("athlete.ath.sqlite");
    let mut store = Store::create(&path, CreateOptions::default()).unwrap();
    let mut creates =
        vec![NewRecord { record_id: Some(SOURCE.into()), ..made(RecordType::Source, &demo_data(SOURCE), 0) }];
    let reading = demo_data(READING);
    for index in 0..readings {
        let mut data = reading.clone();
        data["provider_record_id"] = json!(format!("invented-reading-{index}"));
        creates.push(made(RecordType::PointMeasurement, &data, 1 + index as i64));
    }
    creates.push(made(RecordType::WorkoutSession, &demo_data(WORKOUT), 1 + readings as i64));
    store.apply(Changes { creates, ..Changes::default() }).unwrap();
    store.close().unwrap();
    (folder, path)
}

/// `ath` with these words on this record, as JSON.
fn ath_json(record: &Path, words: &[&str]) -> Value {
    let mut argv: Vec<&str> = words.to_vec();
    let file = record.display().to_string();
    argv.extend(["--file", file.as_str(), "--json"]);
    let output = common::Session::piped(record.parent().unwrap()).run(&argv);
    assert_eq!(output.status, 0, "{output:?}");
    serde_json::from_str(&output.stdout).unwrap()
}

/// What an AI app gets for one `records_list` call, as the connector sends it.
fn listed(record: &Path, access: &Access, inputs: Value) -> Value {
    let call = ToolCall {
        tool: "records_list".into(),
        inputs: inputs.as_object().cloned().unwrap(),
        mode: Mode::Run,
        confirmation: None,
        confirmed_list: None,
        agent: Some("probe".into()),
        agent_version: None,
        files: Vec::new(),
    };
    let result = match local::execute(&call, record, &BTreeMap::new(), access, false, None) {
        Ok(executed) => handler::result(Mode::Run, &executed),
        Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    };
    let result = serde_json::to_value(result).unwrap();
    assert_ne!(result["isError"], true, "{result}");
    result
}

fn types(list: &Value) -> Vec<String> {
    list["records"].as_array().unwrap().iter().map(|record| record["record_type"].as_str().unwrap().into()).collect()
}

fn ids(list: &Value) -> Vec<String> {
    list["records"].as_array().unwrap().iter().map(|record| record["record_id"].as_str().unwrap().into()).collect()
}

/// What the workout view draws for one tool result: its heading and its notes.
/// The page's own script runs in Node, with a small stand-in for the page
/// and the app around it.
fn drawn(result: &Value) -> (String, Vec<String>) {
    let html = View::Workouts.html();
    let start = html.find("<script>\n").expect("the page has a script") + "<script>\n".len();
    let end = html.rfind("</script>").expect("the script ends");
    let program = format!(
        r#"
function element(tag) {{
  var node = {{ tagName: tag, children: [], className: "", style: {{}}, text: "" }};
  node.appendChild = function (child) {{ node.children.push(child); return child; }};
  Object.defineProperty(node, "textContent", {{
    get: function () {{ return node.text; }},
    set: function (value) {{ node.text = String(value); node.children = []; }},
  }});
  return node;
}}
var view = element("main");
globalThis.document = {{
  createElement: element,
  getElementById: function (id) {{ return id === "view" ? view : null; }},
  body: {{ getBoundingClientRect: function () {{ return {{ height: 100 }}; }} }},
  documentElement: {{ clientWidth: 600, style: {{}} }},
}};
globalThis.window = {{ parent: {{ postMessage: function () {{}} }}, addEventListener: function () {{}} }};
(function () {{
{script}
draw({result});
}})();
var shown = {{ heading: null, notes: [] }};
view.children.forEach(function (child) {{
  if (child.tagName === "h1") shown.heading = child.textContent;
  if (child.tagName === "p" && child.className === "note") shown.notes.push(child.textContent);
}});
process.stdout.write(JSON.stringify(shown));
"#,
        script = &html[start..end],
    );
    let folder = common::private_folder();
    let file = folder.path().join("view.js");
    std::fs::write(&file, program).unwrap();
    let output = Command::new("node").arg(&file).stdin(Stdio::null()).output().expect("node runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
    let notes = shown["notes"].as_array().unwrap().iter().map(|note| note.as_str().unwrap().to_string()).collect();
    (shown["heading"].as_str().unwrap_or_default().to_string(), notes)
}

#[test]
fn the_list_says_whether_more_records_exist_past_the_limit() {
    let (_folder, record) = demo();
    let cut = ath_json(&record, &["records", "list", "--limit", "3"]);
    assert_eq!(cut["records"].as_array().unwrap().len(), 3);
    assert_eq!(cut["more"], true, "{cut}");
    // `more` comes after the records, so the file and the records keep the
    // places 2.1.0 gave them.
    let keys: Vec<&str> = cut.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["file", "records", "more"]);
    let whole = ath_json(&record, &["records", "list", "--limit", "10000"]);
    assert_eq!(whole["more"], false, "{whole}");
    let count = whole["records"].as_array().unwrap().len();
    let exact = ath_json(&record, &["records", "list", "--limit", &count.to_string()]);
    assert_eq!(exact["more"], false, "a list that ends at the limit has nothing more: {exact}");
    let short = ath_json(&record, &["records", "list", "--limit", &(count - 1).to_string()]);
    assert_eq!(short["more"], true, "{short}");
    let workouts = ath_json(&record, &["records", "list", "--type", "workout_session"]);
    assert_eq!(workouts["more"], false, "{workouts}");
    // A deleted record counts only with --include-deleted.
    let goal = "01890f3e-e7d3-7cc0-88c8-000000000018";
    let file = record.display().to_string();
    let deleted = common::Session::piped(record.parent().unwrap()).run(&[
        "delete",
        goal,
        "--revision",
        "1",
        "--yes",
        "--file",
        &file,
    ]);
    assert_eq!(deleted.status, 0, "{deleted:?}");
    let goals = ath_json(&record, &["records", "list", "--type", "goal", "--limit", "1"]);
    assert_eq!((goals["records"].as_array().unwrap().len(), &goals["more"]), (0, &json!(false)), "{goals}");
    let with_deleted = ath_json(&record, &["records", "list", "--type", "goal", "--include-deleted", "--limit", "1"]);
    assert_eq!(ids(&with_deleted), [goal]);
    assert_eq!(with_deleted["more"], false, "{with_deleted}");
}

/// A hundred readings before one workout fill the default page of 100. The
/// answer says more records exist, the view does not claim there are no
/// workouts, and asking by type finds the workout.
#[test]
fn a_hundred_readings_before_a_workout_do_not_read_as_no_workouts() {
    let (_folder, record) = readings_then_a_workout(100);
    let everything = listed(&record, &Access::Full, json!({}));
    let list = &everything["structuredContent"];
    assert_eq!(list["records"].as_array().unwrap().len(), 100);
    assert!(!types(list).contains(&"workout_session".to_string()), "{list}");
    assert_eq!(list["more"], true, "{list}");
    let (heading, notes) = drawn(&everything);
    assert_eq!(heading, "No workouts in this answer");
    assert!(notes.iter().any(|note| note.contains("100 other records")), "{notes:?}");
    assert!(notes.iter().any(|note| note.contains("more records than this answer shows")), "{notes:?}");

    let workouts = listed(&record, &Access::Full, json!({ "type": "workout_session" }));
    assert_eq!(types(&workouts["structuredContent"]), ["workout_session"]);
    assert_eq!(workouts["structuredContent"]["more"], false);
    let (heading, notes) = drawn(&workouts);
    assert_eq!(heading, "1 workout");
    assert!(notes.is_empty(), "{notes:?}");
}

/// A list of another type that holds nothing does not read as "No workouts":
/// the result does not say which type the app asked for, and the record
/// holds a workout.
#[test]
fn an_empty_list_of_another_type_does_not_read_as_no_workouts() {
    let (_folder, record) = readings_then_a_workout(1);
    let goals = listed(&record, &Access::Full, json!({ "type": "goal" }));
    let list = &goals["structuredContent"];
    assert_eq!((list["records"].as_array().unwrap().len(), &list["more"]), (0, &json!(false)), "{list}");
    let (heading, notes) = drawn(&goals);
    assert_eq!(heading, "No workouts in this answer");
    assert!(notes.is_empty(), "{notes:?}");
}

/// The view never says "No workouts" by itself. A result does not say which
/// type the app asked for, so an answer without a workout says only that this
/// answer holds none.
#[test]
fn the_workout_view_says_only_that_an_answer_holds_no_workouts() {
    let reading = json!({ "record_id": READING, "record_type": "point_measurement", "data": {} });
    for (list, expected) in [
        (json!({ "records": [], "more": false }), "No workouts in this answer"),
        (json!({ "records": [], "more": true }), "No workouts in this answer"),
        (json!({ "records": [reading], "more": false }), "No workouts in this answer"),
        (json!({ "records": [reading], "more": true }), "No workouts in this answer"),
        // A result from before `more` existed may have been cut off.
        (json!({ "records": [] }), "No workouts in this answer"),
    ] {
        let result =
            json!({ "content": [{ "type": "text", "text": "Ran ath records list." }], "structuredContent": list });
        assert_eq!(drawn(&result).0, expected, "{list}");
    }
    let refused = json!({ "isError": true, "content": [{ "type": "text", "text": "ath: refused" }] });
    assert_eq!(drawn(&refused), ("No workouts to show".to_string(), Vec::new()));
}

/// `--newest` starts the list from the newest records, so a chat that asks
/// about the latest workout or the last few days reaches them first.
#[test]
fn newest_starts_the_list_from_the_newest_records() {
    let (_folder, record) = readings_then_a_workout(5);
    let newest = ath_json(&record, &["records", "list", "--newest", "--limit", "2"]);
    assert_eq!(types(&newest), ["workout_session", "point_measurement"]);
    assert_eq!(newest["more"], true, "{newest}");
    let oldest = ath_json(&record, &["records", "list", "--limit", "10000"]);
    let mut reversed = ids(&oldest);
    reversed.reverse();
    assert_eq!(ids(&ath_json(&record, &["records", "list", "--newest", "--limit", "10000"])), reversed);

    let through_tool = listed(&record, &Access::Full, json!({ "newest": true, "limit": 1 }));
    assert_eq!(types(&through_tool["structuredContent"]), ["workout_session"]);
    assert_eq!(through_tool["structuredContent"]["more"], true);
    let schema = catalog::input_schema(catalog::find("records_list").unwrap(), false);
    assert_eq!(schema["properties"]["newest"]["type"], "boolean", "{schema}");
    let words = schema["properties"]["newest"]["description"].as_str().unwrap();
    for said in ["most recently saved", "not when it happened"] {
        assert!(words.contains(said), "the `newest` input does not say {said}: {words}");
    }
}

/// The tool tells an app how to find workouts, how to reach the newest
/// records, and what `more` means. It says that the order is the order the
/// records were saved, not the order they happened, and how to find the
/// latest workout all the same.
#[test]
fn the_list_tool_says_how_to_find_workouts_and_the_newest_records() {
    let text = catalog::description(catalog::find("records_list").unwrap());
    for words in [
        "first saved first",
        "most recently saved first",
        "`newest`",
        "not when it happened",
        "`type` as `workout_session`",
        "`start_at`",
        "while `more` is true",
        "`limit`",
    ] {
        assert!(text.contains(words), "the description does not say {words}: {text}");
    }
    assert!(!text.contains("to ask for fewer"), "{text}");
}

/// `--newest` lists the most recently saved records first. A workout logged
/// in a chat, then an import of older workouts, puts the imported ones first,
/// in the order the import saved them. The tool's wording says so, because
/// the latest workout is the one with the latest `start_at`.
#[test]
fn newest_is_the_order_of_saving_not_of_the_workouts() {
    let folder = common::private_folder();
    let record = folder.path().join("athlete.ath.sqlite");
    let mut store = Store::create(&record, CreateOptions::default()).unwrap();
    let workout = demo_data(WORKOUT);
    // A workout on `day` from 17:00 to 17:40 UTC, which the source wrote as
    // 12:00 to 12:40 at its offset of five hours behind.
    let started = |day: &str| {
        let mut data = workout.clone();
        data["start_at"] = json!(format!("{day}T17:00:00.000Z"));
        data["end_at"] = json!(format!("{day}T17:40:00.000Z"));
        data["input_start_timestamp"]["timestamp_text"] = json!(format!("{day}T12:00:00-05:00"));
        data["input_end_timestamp"]["timestamp_text"] = json!(format!("{day}T12:40:00-05:00"));
        data
    };
    let today = "01890f3e-e7d3-7cc0-88c8-0000000000a1";
    let imported = ["01890f3e-e7d3-7cc0-88c8-0000000000b1", "01890f3e-e7d3-7cc0-88c8-0000000000b2"];
    let mut creates =
        vec![NewRecord { record_id: Some(SOURCE.into()), ..made(RecordType::Source, &demo_data(SOURCE), 0) }];
    creates.push(NewRecord {
        record_id: Some(today.into()),
        ..made(RecordType::WorkoutSession, &started("2026-12-29"), 1)
    });
    // One import saves every record at the same time, so its records follow
    // their IDs.
    for (id, day) in [(imported[0], "2024-12-02"), (imported[1], "2024-12-01")] {
        creates.push(NewRecord { record_id: Some(id.into()), ..made(RecordType::WorkoutSession, &started(day), 2) });
    }
    store.apply(Changes { creates, ..Changes::default() }).unwrap();
    let options = athleticstandard::store::read::ListOptions {
        record_type: Some(RecordType::WorkoutSession),
        include_deleted: false,
        limit: 10_000,
    };
    let page = store.list_record_page(&options, athleticstandard::store::read::ListOrder::Newest).unwrap();
    let saved: Vec<&str> = page.records.iter().map(|record| record.record_id.as_str()).collect();
    assert_eq!(saved, [imported[1], imported[0], today]);
    store.close().unwrap();

    let newest = ath_json(&record, &["records", "list", "--type", "workout_session", "--newest", "--limit", "1"]);
    assert_eq!(ids(&newest), [imported[1]], "{newest}");
    assert_eq!(newest["records"][0]["data"]["start_at"], "2024-12-01T17:00:00.000Z");
    assert_eq!(newest["more"], true, "{newest}");
    let every = ath_json(&record, &["records", "list", "--type", "workout_session", "--newest"]);
    assert_eq!(ids(&every), [imported[1], imported[0], today], "{every}");
}

/// A page starts from either end of the list, and a page of only the records
/// a filter keeps counts nothing the filter passed by.
#[test]
fn a_page_starts_from_either_end_and_counts_only_what_it_keeps() {
    use athleticstandard::store::read::{ListOptions, ListOrder};
    let (_folder, record) = readings_then_a_workout(5);
    let store = Store::open(&record, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    let options = ListOptions { record_type: None, include_deleted: false, limit: 2 };
    let kinds = |records: &[athleticstandard::model::CurrentRecord]| -> Vec<RecordType> {
        records.iter().map(|record| record.record_type()).collect()
    };
    let oldest = store.list_record_page(&options, ListOrder::Oldest).unwrap();
    assert_eq!(kinds(&oldest.records), [RecordType::Source, RecordType::PointMeasurement]);
    assert!(oldest.more);
    let newest = store.list_record_page(&options, ListOrder::Newest).unwrap();
    assert_eq!(kinds(&newest.records), [RecordType::WorkoutSession, RecordType::PointMeasurement]);
    assert!(newest.more);
    let all = ListOptions { limit: 7, ..options.clone() };
    assert!(!store.list_record_page(&all, ListOrder::Newest).unwrap().more, "7 records fill a limit of 7");

    let workout = |record: athleticstandard::model::CurrentRecord| {
        (record.record_type() == RecordType::WorkoutSession).then_some(record.record_id)
    };
    for order in [ListOrder::Oldest, ListOrder::Newest] {
        let one = ListOptions { limit: 1, ..options.clone() };
        let kept = store.list_shown_page(&one, order, workout).unwrap();
        assert_eq!((kept.records.len(), kept.more), (1, false), "{order:?}: the readings are passed by");
    }
}

/// A limit past what a number of records can hold is refused with the
/// limit's own message, as before the list looked one record further.
#[test]
fn a_limit_too_large_for_any_list_is_refused() {
    let (_folder, record) = demo();
    let file = record.display().to_string();
    for limit in ["10001", "99999999999"] {
        let output = common::Session::piped(record.parent().unwrap())
            .run(&["records", "list", "--limit", limit, "--file", &file]);
        assert_eq!(output.status, 1, "{output:?}");
        assert!(output.stderr.contains("Record list limit must be between 1 and 10000"), "{output:?}");
    }
}
