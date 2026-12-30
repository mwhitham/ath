//! Photos the athlete sends in a hosted chat reach the record on the computer
//! as attachments (spec section 12.7). The host has downloaded them already, so
//! each call here carries the files' bytes, as a call over a computer link does.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use athleticstandard::mcp::files::base64_encode;
use athleticstandard::mcp::handler::{CallFile, ToolCall};
use athleticstandard::mcp::link::{answer, ComputerMessage, HostMessage};
use athleticstandard::mcp::run::Mode;
use athleticstandard::mcp::settings::Access;
use serde_json::{json, Value};

/// The first bytes of a PNG file, which is all the type check reads.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0";

fn demo() -> (common::Folder, PathBuf) {
    let folder = common::private_folder();
    let path = folder.path().join("athlete.ath.sqlite");
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
    std::fs::copy(demo, &path).unwrap();
    (folder, path)
}

fn call(tool: &str, inputs: Value, files: Vec<CallFile>, mode: Mode) -> ToolCall {
    ToolCall {
        tool: tool.into(),
        inputs: inputs.as_object().cloned().unwrap(),
        mode,
        confirmation: None,
        confirmed_list: None,
        agent: Some("chatgpt".into()),
        agent_version: None,
        files,
    }
}

fn send(record: &Path, call: ToolCall, access: Access) -> Result<Value, String> {
    let message = HostMessage::Call { id: "1".into(), call: Box::new(call), access };
    match answer(message, record, &BTreeMap::new(), &Access::Full) {
        Some(ComputerMessage::Done { executed: Some(executed), .. }) => {
            if executed.ran.status != 0 {
                return Err(format!("{}{}", executed.ran.stdout, executed.ran.stderr));
            }
            Ok(json!({ "shown": executed.ran.shown, "value": executed.value }))
        }
        Some(ComputerMessage::Done { refused: Some(refused), .. }) => Err(refused),
        other => panic!("no answer: {other:?}"),
    }
}

fn records(record: &Path, record_type: &str) -> Vec<Value> {
    let output = Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(["records", "list", "--type", record_type, "--limit", "1000", "--json", "--file"])
        .arg(record)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    value["records"].as_array().cloned().unwrap_or_default()
}

#[test]
fn a_photo_sent_in_a_hosted_chat_is_attached_to_the_report() {
    let (_folder, record) = demo();
    let before = records(&record, "attachment").len();
    let photo = CallFile { name: "whiteboard.png".into(), data: base64_encode(PNG) };
    let inputs = json!({ "entry": "sore quads 4/5" });

    // The preview names the photo, and saves nothing.
    let preview = send(&record, call("log", inputs.clone(), vec![photo.clone()], Mode::Preview), Access::Full).unwrap();
    assert_eq!(records(&record, "attachment").len(), before, "a preview saves nothing");
    assert!(preview["shown"].as_str().unwrap().contains("--attachment whiteboard.png"), "{preview}");
    assert!(!preview["shown"].as_str().unwrap().contains("ath-received"), "the summary names the file, not its folder");

    let saved = send(&record, call("log", inputs, vec![photo], Mode::Save), Access::Full).unwrap();
    let attachments = records(&record, "attachment");
    assert_eq!(attachments.len(), before + 1, "{saved}");
    let added = attachments
        .iter()
        .find(|item| item["data"]["file_name"] == "whiteboard.png")
        .expect("the photo keeps its name");
    assert_eq!(added["data"]["media_type"], "image/png");
    let id = added["record_id"].as_str().unwrap();
    let reports = records(&record, "athlete_report");
    assert!(
        reports
            .iter()
            .any(|report| report["data"]["attachment_ids"].as_array().is_some_and(|ids| ids.contains(&json!(id)))),
        "the report links the photo"
    );
    let stored = record.parent().unwrap().join("attachments");
    assert!(std::fs::read_dir(&stored).unwrap().count() >= 1, "the file is stored beside the record");
}

#[test]
fn files_are_refused_where_they_do_not_belong() {
    let (_folder, record) = demo();
    let photo = CallFile { name: "board.png".into(), data: base64_encode(PNG) };
    // A tool that attaches nothing.
    let refused = send(&record, call("stats", json!({}), vec![photo.clone()], Mode::Run), Access::Full).unwrap_err();
    assert!(refused.contains("only log and correct"), "{refused}");
    // A file that is not an image or a PDF.
    let text = CallFile { name: "notes.txt".into(), data: base64_encode(b"hello") };
    let refused =
        send(&record, call("log", json!({ "entry": "sore quads 4/5" }), vec![text], Mode::Save), Access::Full)
            .unwrap_err();
    assert_eq!(refused, "notes.txt is not a PNG, JPEG, WebP, or PDF file, so nothing was saved");
    // The chat app's addresses never reach the computer.
    let addresses =
        json!({ "entry": "sore quads 4/5", "photos": [{ "download_url": "https://files.example/1", "file_id": "f" }] });
    let refused = send(&record, call("log", addresses, Vec::new(), Mode::Save), Access::Full).unwrap_err();
    assert!(refused.contains("Update ath-host"), "{refused}");
    // An app that may not add files gets none added.
    let chosen =
        Access::Choose { categories: vec!["injury_illness".into(), "mood_and_stress_reports".into()], changes: true };
    let refused =
        send(&record, call("log", json!({ "entry": "sore quads 4/5" }), vec![photo], Mode::Save), chosen).unwrap_err();
    assert!(refused.contains("attachments_and_files"), "{refused}");
    // A call on the computer itself names paths instead.
    let local = call(
        "log",
        json!({ "entry": "x" }),
        vec![CallFile { name: "a.png".into(), data: base64_encode(PNG) }],
        Mode::Run,
    );
    let refused = athleticstandard::mcp::local::execute(&local, &record, &BTreeMap::new(), &Access::Full, false, None)
        .unwrap_err();
    assert!(refused.contains("only a hosted connector"), "{refused}");
}

#[test]
fn a_correction_that_attaches_a_photo_needs_the_attachments_category() {
    let (_folder, record) = demo();
    let photo = CallFile { name: "meal.png".into(), data: base64_encode(PNG) };
    // Log a report first, with full access, so there is one to correct.
    let saved =
        send(&record, call("log", json!({ "entry": "sore quads 4/5" }), Vec::new(), Mode::Save), Access::Full).unwrap();
    let report = records(&record, "athlete_report")
        .into_iter()
        .max_by_key(|report| report["created_at"].as_str().unwrap_or_default().to_string())
        .unwrap_or_else(|| panic!("a report: {saved}"));
    // The app sends back what it can read: the note is free text it cannot, and
    // the connector keeps it.
    let mut data = report["data"].clone();
    data.as_object_mut().unwrap().remove("note");
    let inputs = json!({
        "record_id": report["record_id"],
        "revision": report["current_revision"],
        "data": data,
    });
    let before = records(&record, "attachment").len();
    // A soreness report is session feedback.
    let chosen = Access::Choose { categories: vec!["session_feedback".into()], changes: true };
    let refused = send(&record, call("correct", inputs.clone(), vec![photo.clone()], Mode::Save), chosen).unwrap_err();
    assert!(refused.contains("attachments_and_files"), "{refused}");
    assert_eq!(records(&record, "attachment").len(), before, "nothing was attached");
    // With that category too, the photo is attached.
    let allowed = Access::Choose {
        categories: vec!["session_feedback".into(), "personal_notes".into(), "attachments_and_files".into()],
        changes: true,
    };
    send(&record, call("correct", inputs, vec![photo], Mode::Save), allowed).unwrap();
    assert_eq!(records(&record, "attachment").len(), before + 1);
}

#[test]
fn a_photo_is_attached_even_when_an_input_is_two_hyphens() {
    let (_folder, record) = demo();
    let before = records(&record, "attachment").len();
    let photo = CallFile { name: "board.png".into(), data: base64_encode(PNG) };
    let inputs = json!({ "entry": "sore quads 4/5", "benchmark": "--" });
    let saved = send(&record, call("log", inputs, vec![photo], Mode::Save), Access::Full);
    // Whatever ath log makes of the name, the photo must not become entry text.
    if let Ok(saved) = saved {
        assert_eq!(records(&record, "attachment").len(), before + 1, "{saved}");
    }
    let reports = records(&record, "athlete_report");
    assert!(
        !reports.iter().any(|report| report.to_string().contains("ath-received")),
        "the photo's folder never ends up in the entry"
    );
}

#[test]
fn a_saved_import_with_a_mapping_returns_what_it_saved() {
    let (folder, record) = demo();
    let mappings = folder.path().join(".agents/mappings");
    std::fs::create_dir_all(&mappings).unwrap();
    std::fs::write(
        mappings.join("my-source.md"),
        "# My source\n\n```ath-mapping\nname: my-source\nroute: my_source\nwriter_field: maker\nvalue_basis: provider\n\n[sleep]\nid_field: night\nstart_field: from\nend_field: to\nasleep: asleep_seconds s s\n```\n",
    )
    .unwrap();
    let input = folder.path().join("nights.json");
    std::fs::write(
        &input,
        r#"{"sleep":[{"night":"n-1","from":"2026-08-09T01:00:00.000Z","to":"2026-08-09T07:00:00.000Z","maker":"invented-maker","asleep":20000}]}"#,
    )
    .unwrap();
    let inputs = json!({ "path": input.display().to_string(), "mapping": "my-source" });
    let call = call("import", inputs, Vec::new(), Mode::Save);
    let executed =
        athleticstandard::mcp::local::execute(&call, &record, &BTreeMap::new(), &Access::Full, false, None).unwrap();
    assert_eq!(executed.ran.status, 0, "{}{}", executed.ran.stdout, executed.ran.stderr);
    let value = executed.value.expect("a saved result");
    assert!(value.get("output").is_none(), "the result is what was saved, not the printed text: {value}");
    assert_eq!(value["record_ids"].as_array().map(Vec::len), Some(1), "{value}");
    assert_eq!(value["outcome"]["new"], 1, "{value}");
}
