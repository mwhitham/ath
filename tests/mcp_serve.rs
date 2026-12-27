//! `ath mcp serve` through the protocol an AI app speaks (spec Part B, section
//! 18). Each test starts the built `ath` on a copy of the demo record, sends MCP
//! messages on its standard input, and checks the replies and what the record
//! holds afterwards.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

/// A copy of the demo record in a private folder.
fn demo() -> (common::Folder, PathBuf) {
    let folder = common::private_folder();
    let path = folder.path().join("athlete.ath.sqlite");
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
    std::fs::copy(demo, &path).unwrap();
    (folder, path)
}

/// One AI app talking to one `ath mcp serve`.
struct App {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
    modern: bool,
    capabilities: Value,
    /// The answer to a form the connector asks the app to show.
    answer: Option<Value>,
}

impl App {
    /// Start the connector and greet it as an app on MCP 2025-11-25.
    fn start(record: &Path, capabilities: Value) -> App {
        let mut app = App::spawn(record, capabilities, false);
        let greeting = app.request(
            "initialize",
            json!({ "protocolVersion": "2025-11-25", "capabilities": app.capabilities.clone(), "clientInfo": { "name": "probe", "version": "1.2.3" } }),
        );
        assert_eq!(greeting["result"]["serverInfo"]["name"], "ath", "{greeting}");
        app.notify("notifications/initialized");
        app
    }

    /// Start the connector for an app on MCP 2026-07-28, which sends no
    /// greeting.
    fn modern(record: &Path, capabilities: Value) -> App {
        App::spawn(record, capabilities, true)
    }

    fn spawn(record: &Path, capabilities: Value, modern: bool) -> App {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ath"))
            .args(["mcp", "serve", "--app", "probe", "--file"])
            .arg(record)
            .current_dir(record.parent().unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        App { child, input, output, next: 1, modern, capabilities, answer: None }
    }

    fn send(&mut self, message: Value) {
        writeln!(self.input, "{message}").unwrap();
        self.input.flush().unwrap();
    }

    fn notify(&mut self, method: &str) {
        self.send(json!({ "jsonrpc": "2.0", "method": method }));
    }

    /// Send a request and return its reply. A form the connector asks for is
    /// answered with `self.answer`, or declined.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        let mut params = params;
        if self.modern {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": self.capabilities.clone(),
                "io.modelcontextprotocol/clientInfo": { "name": "probe", "version": "1.2.3" }
            });
        }
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let mut line = String::new();
            assert!(self.output.read_line(&mut line).unwrap() > 0, "the connector closed its output");
            // Standard output carries only MCP messages.
            let message: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not an MCP message: {line}"));
            if message["method"] == "elicitation/create" {
                let answer = self.answer.clone().unwrap_or(json!({ "action": "decline" }));
                let reply = json!({ "jsonrpc": "2.0", "id": message["id"].clone(), "result": answer });
                self.send(reply);
                continue;
            }
            if message["id"] == id {
                return message;
            }
        }
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({ "name": name, "arguments": arguments }))["result"].clone()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap_or_default().to_string()
}

fn records(path: &Path, record_type: &str) -> Vec<Value> {
    let list = ath_json(path, &["records", "list", "--type", record_type, "--limit", "1000"]);
    list["records"].as_array().cloned().unwrap_or_default()
}

fn ath_json(record: &Path, words: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(words)
        .args(["--json", "--file"])
        .arg(record)
        .current_dir(record.parent().unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn an_app_sees_one_tool_for_each_command_with_titles_hints_and_schemas() {
    let (_folder, record) = demo();
    let mut app = App::start(&record, json!({}));
    let listed = app.request("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    let expected: Vec<String> = athleticstandard::mcp::catalog::TOOLS.iter().map(|tool| tool.name()).collect();
    assert_eq!(names.len(), expected.len() + 1, "every command, and preview");
    for name in &expected {
        assert!(names.contains(&name.as_str()), "{name} is missing");
    }
    assert!(names.contains(&"preview"));
    for tool in tools {
        assert!(tool["title"].is_string(), "{tool}");
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        for hint in ["readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"] {
            assert!(tool["annotations"][hint].is_boolean(), "{} lacks {hint}", tool["name"]);
        }
    }
    let stats = tools.iter().find(|tool| tool["name"] == "stats").unwrap();
    assert_eq!(stats["annotations"]["readOnlyHint"], true);
    let erase = tools.iter().find(|tool| tool["name"] == "erase").unwrap();
    assert_eq!(erase["annotations"]["destructiveHint"], true);
    assert!(!erase["inputSchema"]["properties"].as_object().unwrap().contains_key("confirm_erasure"));
}

#[test]
fn a_read_returns_the_same_result_the_command_prints() {
    let (_folder, record) = demo();
    let mut app = App::start(&record, json!({}));
    let result = app.call("records_list", json!({ "type": "workout_session" }));
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"], ath_json(&record, &["records", "list", "--type", "workout_session"]));
    // The text carries the whole result too, for apps that read only text.
    let shown: Value = serde_json::from_str(result["content"][1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(shown, result["structuredContent"]);
    let stats = app.call("stats", json!({}));
    assert_eq!(stats["structuredContent"], ath_json(&record, &["stats"]));
}

#[test]
fn a_refusal_comes_back_with_the_commands_own_message() {
    let (_folder, record) = demo();
    let mut app = App::start(&record, json!({}));
    let missing = app.call("records_show", json!({ "record_id": "01890f3e-e7d3-7cc0-88c8-0000000000ff" }));
    assert_eq!(missing["isError"], true);
    assert!(text(&missing).contains("record not found"), "{missing}");
    let unknown = app.call("stats", json!({ "colour": "red" }));
    assert_eq!(unknown["isError"], true);
    assert!(text(&unknown).contains("no input named colour"), "{unknown}");
    let elsewhere = app.call("stats", json!({ "file": "/elsewhere/athlete.ath.sqlite" }));
    assert_eq!(elsewhere["isError"], true, "an app cannot point a tool at another record");
}

#[test]
fn a_preview_saves_nothing_and_the_save_reports_what_it_saved() {
    let (_folder, record) = demo();
    let before = records(&record, "athlete_report").len();
    let mut app = App::start(&record, json!({}));
    let entry = json!({ "entry": "sore quads 4/5" });
    let preview = app
        .request("tools/call", json!({ "name": "preview", "arguments": { "tool": "log", "inputs": entry.clone() } }))
        ["result"]
        .clone();
    assert_eq!(preview["isError"], false, "{preview}");
    assert!(text(&preview).contains("Nothing was saved"));
    assert_eq!(records(&record, "athlete_report").len(), before, "a preview writes nothing");
    let saved = app.call("log", entry);
    assert_eq!(saved["isError"], false, "{saved}");
    let written = saved["structuredContent"]["records"].as_array().unwrap();
    assert_eq!(written.len(), 1, "{saved}");
    assert_eq!(written[0]["record_type"], "athlete_report");
    let after = records(&record, "athlete_report");
    assert_eq!(after.len(), before + 1);
    let stored = after.iter().find(|item| item["record_id"] == written[0]["record_id"]).unwrap();
    assert_eq!(stored["data"]["report_type"], "soreness");
    // The record says the AI app wrote it, with the app's version.
    let shown = ath_json(&record, &["records", "show", written[0]["record_id"].as_str().unwrap(), "--history"]);
    let actor = shown["history"][0]["changed_by"].clone();
    assert_eq!(actor["agent"], "probe", "{actor}");
    assert_eq!(actor["agent_version"], "1.2.3", "{actor}");
}

fn first_goal(record: &Path) -> (String, u64) {
    let goal = records(record, "goal").into_iter().next().unwrap();
    (goal["record_id"].as_str().unwrap().to_string(), goal["current_revision"].as_u64().unwrap())
}

#[test]
fn erasing_needs_the_record_id_typed_in_a_form() {
    let (_folder, record) = demo();
    let (id, revision) = first_goal(&record);
    let forms = json!({ "elicitation": { "form": {} } });

    let mut app = App::start(&record, forms.clone());
    app.answer = Some(json!({ "action": "accept", "content": { "id": "not the id" } }));
    let wrong = app.call("erase", json!({ "record_id": id, "revision": revision }));
    assert!(text(&wrong).contains("did not match"), "{wrong}");
    app.answer = Some(json!({ "action": "decline" }));
    let declined = app.call("erase", json!({ "record_id": id, "revision": revision }));
    assert!(text(&declined).contains("did not confirm"), "{declined}");
    assert_eq!(records(&record, "goal").len(), 1, "nothing was erased");

    let mut no_forms = App::start(&record, json!({}));
    let refused = no_forms.call("erase", json!({ "record_id": id, "revision": revision }));
    assert_eq!(refused["isError"], true);
    assert!(text(&refused).contains("cannot show forms") && text(&refused).contains("ath erase"), "{refused}");
    assert_eq!(records(&record, "goal").len(), 1, "nothing was erased");

    app.answer = Some(json!({ "action": "accept", "content": { "id": id } }));
    let erased = app.call("erase", json!({ "record_id": id, "revision": revision }));
    assert_eq!(erased["isError"], false, "{erased}");
    assert_eq!(erased["structuredContent"]["erased_record_ids"], json!([id]));
    assert!(records(&record, "goal").is_empty(), "the goal is erased");
}

#[test]
fn on_mcp_2026_07_28_the_form_comes_back_as_input_required_and_is_sealed() {
    let (_folder, record) = demo();
    let (id, revision) = first_goal(&record);
    let mut app = App::modern(&record, json!({ "elicitation": { "form": {} } }));
    let discover = app.request("server/discover", json!({}));
    assert!(discover["result"]["supportedVersions"].as_array().unwrap().contains(&json!("2026-07-28")), "{discover}");
    let arguments = json!({ "record_id": id, "revision": revision });
    let first = app.request("tools/call", json!({ "name": "erase", "arguments": arguments.clone() }))["result"].clone();
    assert_eq!(first["resultType"], "input_required", "{first}");
    assert!(first["inputRequests"]["confirm"]["params"]["message"].as_str().unwrap().contains(&id));
    let state = first["requestState"].as_str().unwrap().to_string();
    let answer = json!({ "confirm": { "action": "accept", "content": { "id": id } } });

    // A changed request state is refused, and nothing is erased.
    let mut tampered = state.clone();
    tampered.pop();
    tampered.push(if state.ends_with('A') { 'B' } else { 'A' });
    let refused = app.request(
        "tools/call",
        json!({ "name": "erase", "arguments": arguments.clone(), "inputResponses": answer.clone(), "requestState": tampered }),
    )["result"]
        .clone();
    assert!(text(&refused).contains("does not match"), "{refused}");
    // The state is bound to the inputs: another revision cannot reuse it.
    let other = json!({ "record_id": id, "revision": revision + 1 });
    let moved = app.request(
        "tools/call",
        json!({ "name": "erase", "arguments": other, "inputResponses": answer.clone(), "requestState": state.clone() }),
    )["result"]
        .clone();
    assert_eq!(moved["isError"], true, "{moved}");
    assert_eq!(records(&record, "goal").len(), 1);

    let done = app.request(
        "tools/call",
        json!({ "name": "erase", "arguments": arguments, "inputResponses": answer, "requestState": state }),
    )["result"]
        .clone();
    assert_eq!(done["resultType"], "complete", "{done}");
    assert_eq!(done["structuredContent"]["erased_record_ids"], json!([id]));
    assert!(records(&record, "goal").is_empty());
}
