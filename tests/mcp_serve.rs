//! `ath mcp serve` through the protocol an AI app speaks (spec Part B, section
//! 18). Each test starts the built `ath` on a copy of the demo record, sends MCP
//! messages on its standard input, and checks the replies and what the record
//! holds afterwards.

mod common;
#[cfg(unix)]
#[path = "../connect/tests/support/fake_server.rs"]
mod fake_server;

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
    /// The home folder the connector reads its settings from.
    _home: tempfile::TempDir,
    child: Child,
    /// `None` once the test closed it, as an app that quits does.
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    next: u64,
    modern: bool,
    capabilities: Value,
    /// The answer to a form the connector asks the app to show.
    answer: Option<Value>,
    /// What happens while a form is open, before the app answers it, such as
    /// another command that saves.
    while_form_open: Option<Box<dyn FnMut()>>,
    /// The message of each form the connector asked the app to show.
    forms: Vec<String>,
    /// What the athlete types on a page the connector asks the app to open.
    /// `None` declines the link.
    page_value: Option<String>,
    /// A link under this address is a provider's sign-in page: "opening" it
    /// follows its redirects back to the connector, as a browser would.
    provider_root: Option<String>,
}

impl App {
    /// Start the connector and greet it as an app on MCP 2025-11-25.
    fn start(record: &Path, capabilities: Value) -> App {
        App::start_with(record, capabilities, None)
    }

    /// Start the connector with these settings for the app `probe`.
    fn start_with(record: &Path, capabilities: Value, access: Option<Value>) -> App {
        App::greet(App::spawn(record, capabilities, false, access, None))
    }

    /// Start the connector with these stand-in programs first on `PATH`.
    #[cfg(unix)]
    fn start_in(record: &Path, capabilities: Value, bin: &Path) -> App {
        App::greet(App::spawn(record, capabilities, false, None, Some(bin)))
    }

    fn greet(mut app: App) -> App {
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
        App::spawn(record, capabilities, true, None, None)
    }

    #[cfg(unix)]
    fn modern_in(record: &Path, capabilities: Value, bin: &Path) -> App {
        App::spawn(record, capabilities, true, None, Some(bin))
    }

    /// Start the connector with stand-in programs first on `PATH`, and every
    /// provider moved to `provider`.
    #[cfg(unix)]
    fn start_for_provider(record: &Path, capabilities: Value, bin: &Path, provider: &str) -> App {
        let mut app = App::greet(App::spawn_with(record, capabilities, false, None, Some(bin), Some(provider)));
        app.provider_root = Some(provider.to_string());
        app
    }

    fn spawn(record: &Path, capabilities: Value, modern: bool, access: Option<Value>, bin: Option<&Path>) -> App {
        App::spawn_with(record, capabilities, modern, access, bin, None)
    }

    fn spawn_with(
        record: &Path,
        capabilities: Value,
        modern: bool,
        access: Option<Value>,
        bin: Option<&Path>,
        provider: Option<&str>,
    ) -> App {
        let home = tempfile::tempdir().unwrap();
        let mut env = std::collections::BTreeMap::new();
        env.insert("HOME".to_string(), home.path().display().to_string());
        env.insert("APPDATA".to_string(), home.path().display().to_string());
        if let Some(access) = access {
            let folder = athleticstandard::mcp::settings::folder(&env).unwrap();
            std::fs::create_dir_all(&folder).unwrap();
            let settings = json!({ "apps": { "probe": { "record": record, "access": access } } });
            std::fs::write(folder.join("mcp.json"), settings.to_string()).unwrap();
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_ath"));
        if let Some(bin) = bin {
            let path = std::env::var("PATH").unwrap_or_default();
            command.env("PATH", format!("{}:{path}", bin.display()));
        }
        if let Some(provider) = provider {
            command.env("ATH_CONNECT_BASE_URL", provider);
        }
        let mut child = command
            .args(["mcp", "serve", "--app", "probe", "--file"])
            .arg(record)
            .current_dir(record.parent().unwrap())
            .env("HOME", home.path())
            .env("APPDATA", home.path())
            .env_remove("XDG_CONFIG_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = Some(child.stdin.take().unwrap());
        let output = BufReader::new(child.stdout.take().unwrap());
        App {
            _home: home,
            child,
            input,
            output,
            next: 1,
            modern,
            capabilities,
            answer: None,
            while_form_open: None,
            forms: Vec::new(),
            page_value: None,
            provider_root: None,
        }
    }

    fn send(&mut self, message: Value) {
        let input = self.input.as_mut().expect("the connector's input is open");
        writeln!(input, "{message}").unwrap();
        input.flush().unwrap();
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
            if message["method"] == "elicitation/create" && message["params"]["mode"] == "url" {
                let url = message["params"]["url"].as_str().unwrap().to_string();
                if self.provider_root.as_ref().is_some_and(|root| url.starts_with(root.as_str())) {
                    let accept = json!({ "action": "accept" });
                    self.send(json!({ "jsonrpc": "2.0", "id": message["id"].clone(), "result": accept }));
                    ureq::get(&url).call().unwrap();
                    continue;
                }
                let answer = match self.page_value.clone() {
                    Some(value) => {
                        fill_page(message["params"]["url"].as_str().unwrap(), &value);
                        json!({ "action": "accept" })
                    }
                    None => json!({ "action": "decline" }),
                };
                self.send(json!({ "jsonrpc": "2.0", "id": message["id"].clone(), "result": answer }));
                continue;
            }
            if message["method"] == "elicitation/create" {
                self.forms.push(message["params"]["message"].as_str().unwrap_or_default().to_string());
                if let Some(meanwhile) = self.while_form_open.as_mut() {
                    meanwhile();
                }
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
    // The connector supplies the typed ID, and the code of the list the
    // athlete confirmed, so an app is offered neither.
    let inputs = |tool: &Value| tool["inputSchema"]["properties"].as_object().unwrap().clone();
    for input in ["confirm_erasure", "expect_erasure"] {
        assert!(!inputs(erase).contains_key(input), "erase offers {input}");
    }
    let repair = tools.iter().find(|tool| tool["name"] == "repair").unwrap();
    assert!(inputs(repair).contains_key("from_revision"));
    for input in ["confirm_revision_align", "expect_revision_align"] {
        assert!(!inputs(repair).contains_key(input), "repair offers {input}");
    }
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
    // The command names the record, because the athlete may run it in another folder.
    assert!(text(&refused).contains(" --file "), "{refused}");
    assert!(text(&refused).contains("athlete.ath.sqlite"), "{refused}");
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

/// The demo's workout. Erasing it removes 9 records: the workout and the
/// records that depend on it.
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";

/// Run `ath` on the record, and expect it to succeed.
fn ath_ok(record: &Path, words: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(words)
        .arg("--file")
        .arg(record)
        .current_dir(record.parent().unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{words:?}: {}", String::from_utf8_lossy(&output.stderr));
}

/// What another command saves while the athlete reads the form.
#[derive(Clone, Copy, Debug)]
enum Meanwhile {
    /// A new Fran result, linked to the workout, which the erasure would
    /// then remove too.
    LinkedResult,
    /// A new heart rate recording of the workout, which the erasure would
    /// then remove too.
    Recording,
    /// A soreness report, which has nothing to do with the workout.
    Unrelated,
}

impl Meanwhile {
    const ALL: [Meanwhile; 3] = [Meanwhile::LinkedResult, Meanwhile::Recording, Meanwhile::Unrelated];

    fn save(self, record: &Path) {
        match self {
            Meanwhile::LinkedResult => {
                ath_ok(record, &["log", "Fran 4:10", "--yes"]);
                let result = records(record, "benchmark_result")
                    .into_iter()
                    .find(|result| result["data"]["input_score_text"] == "4:10")
                    .unwrap();
                ath_ok(record, &["link", result["record_id"].as_str().unwrap(), WORKOUT, "--revision", "1", "--yes"]);
            }
            Meanwhile::Recording => {
                use athleticstandard::model::{Reading, ReadingValue, RecordActor, RecordData, RecordType};
                use athleticstandard::store::recording::RecordingReadings;
                use athleticstandard::store::{Changes, NewRecord, OpenOptions, Store};
                let id = "01890f3e-e7d3-7cc0-88c8-0000000000a1";
                let at = "2026-08-10T17:25:00.000Z";
                let data = json!({ "source_id": "01890f3e-e7d3-7cc0-88c8-000000000003", "received_at": "2026-08-10T18:00:00.000Z",
                    "received_at_basis": "import_time", "quantity": "heart_rate", "unit": "bpm", "reading_kind": "instant",
                    "start_at": at, "end_at": at, "input_start_timestamp": { "timestamp_text": at, "utc_offset_text": "Z",
                    "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" },
                    "window_ms": 1, "reading_count": 0, "workout_session_id": WORKOUT, "blocks": [] });
                let data = athleticstandard::json::parse(&data.to_string()).unwrap();
                let data = RecordData::decode(RecordType::DeviceRecording, &data).unwrap();
                let mut store = Store::open(record, OpenOptions::default()).unwrap();
                let mut recording = NewRecord::new(data, RecordActor::Athlete);
                recording.record_id = Some(id.into());
                let reading = Reading { offset_ms: 0, value: ReadingValue::Number(121.0), duration_ms: None };
                let recording_readings = vec![RecordingReadings { record_id: id.into(), readings: vec![reading] }];
                store.apply(Changes { creates: vec![recording], recording_readings, ..Changes::default() }).unwrap();
                store.close().unwrap();
            }
            Meanwhile::Unrelated => ath_ok(record, &["log", "sore quads 4/5", "--yes"]),
        }
    }

    /// True when the erasure would now remove more than the form named.
    fn stops(self) -> bool {
        !matches!(self, Meanwhile::Unrelated)
    }
}

/// Every record ID the record holds now.
fn every_id(record: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    for record_type in ["workout_session", "benchmark_result", "device_recording", "athlete_report", "approval"] {
        ids.extend(records(record, record_type).iter().map(|item| item["record_id"].as_str().unwrap().to_string()));
    }
    ids
}

/// The erasure the athlete confirmed, or nothing when its list changed.
fn check_erasure(meanwhile: Meanwhile, record: &Path, result: &Value, before: &[String]) {
    if meanwhile.stops() {
        assert_eq!(result["isError"], true, "{meanwhile:?}: {result}");
        let said = text(result);
        assert!(said.contains("changed after the athlete saw the form"), "{meanwhile:?}: {said}");
        assert!(said.contains("9 records and no files") && said.contains("10 records and no files"), "{said}");
        assert!(said.contains("Call erase again"), "{said}");
        let left = every_id(record);
        assert!(before.iter().all(|id| left.contains(id)), "{meanwhile:?}: nothing was erased");
    } else {
        assert_eq!(result["isError"], false, "{meanwhile:?}: {result}");
        let erased = result["structuredContent"]["erased_record_ids"].as_array().unwrap();
        assert_eq!(erased.len(), 9, "{meanwhile:?}: {result}");
        assert!(records(record, "workout_session").is_empty());
        assert_eq!(records(record, "athlete_report").len(), 1, "the new report stays");
    }
}

#[test]
fn an_erasure_stops_when_what_it_removes_changes_while_the_form_is_open() {
    for meanwhile in Meanwhile::ALL {
        let (_folder, record) = demo();
        let before = every_id(&record);
        let mut app = App::start(&record, json!({ "elicitation": { "form": {} } }));
        app.answer = Some(json!({ "action": "accept", "content": { "id": WORKOUT } }));
        let path = record.clone();
        app.while_form_open = Some(Box::new(move || meanwhile.save(&path)));
        let result = app.call("erase", json!({ "record_id": WORKOUT, "revision": 1 }));
        check_erasure(meanwhile, &record, &result, &before);
        assert_eq!(app.forms.len(), 1, "{:?}", app.forms);
        assert!(app.forms[0].contains(WORKOUT) && app.forms[0].contains("9 records and no files"), "{:?}", app.forms);
    }
}

#[test]
fn on_mcp_2026_07_28_an_erasure_stops_when_what_it_removes_changes_between_the_two_calls() {
    for meanwhile in Meanwhile::ALL {
        let (_folder, record) = demo();
        let before = every_id(&record);
        let mut app = App::modern(&record, json!({ "elicitation": { "form": {} } }));
        let arguments = json!({ "record_id": WORKOUT, "revision": 1 });
        let first =
            app.request("tools/call", json!({ "name": "erase", "arguments": arguments.clone() }))["result"].clone();
        assert_eq!(first["resultType"], "input_required", "{first}");
        let message = first["inputRequests"]["confirm"]["params"]["message"].as_str().unwrap().to_string();
        meanwhile.save(&record);
        let answer = json!({ "confirm": { "action": "accept", "content": { "id": WORKOUT } } });
        let state = first["requestState"].clone();
        let result = app.request(
            "tools/call",
            json!({ "name": "erase", "arguments": arguments, "inputResponses": answer, "requestState": state }),
        )["result"]
            .clone();
        check_erasure(meanwhile, &record, &result, &before);
        assert!(message.contains("9 records and no files"), "{message}");
    }
}

#[test]
fn the_form_names_how_many_records_and_files_go() {
    let (_folder, record) = demo();
    let attachment = records(&record, "attachment").remove(0);
    let mut app = App::modern(&record, json!({ "elicitation": { "form": {} } }));
    let one = app.request(
        "tools/call",
        json!({ "name": "erase", "arguments": { "record_id": attachment["record_id"], "revision": 1 } }),
    )["result"]
        .clone();
    let message = one["inputRequests"]["confirm"]["params"]["message"].as_str().unwrap();
    assert!(message.contains("3 records and 1 file"), "the photo, its meal, and its reading: {message}");
    let (goal, revision) = first_goal(&record);
    let alone = app
        .request("tools/call", json!({ "name": "erase", "arguments": { "record_id": goal, "revision": revision } }))
        ["result"]
        .clone();
    let message = alone["inputRequests"]["confirm"]["params"]["message"].as_str().unwrap();
    assert!(message.contains("1 record and no files"), "{message}");
}

/// Make the copy that commands read differ from the saved version, as a
/// direct edit of the database file would.
fn damage(record: &Path, table: &str, record_id: &str) {
    let connection = rusqlite::Connection::open(record).unwrap();
    connection.execute_batch("PRAGMA busy_timeout = 5000;").unwrap();
    let sql = format!("UPDATE {table} SET data_json = '{{\"x\":1}}' WHERE record_id = ?1");
    assert_eq!(connection.execute(&sql, [record_id]).unwrap(), 1);
}

fn damaged(record: &Path, table: &str, record_id: &str) -> bool {
    let connection = rusqlite::Connection::open(record).unwrap();
    let sql = format!("SELECT data_json FROM {table} WHERE record_id = ?1");
    connection.query_row(&sql, [record_id], |row| row.get::<_, String>(0)).unwrap() == "{\"x\":1}"
}

#[test]
fn a_repair_from_the_saved_versions_stops_when_its_list_changes_on_either_protocol() {
    let measurement = "01890f3e-e7d3-7cc0-88c8-000000000007";
    let sleep = "01890f3e-e7d3-7cc0-88c8-000000000009";
    let database_id = "01890f3e-e7d3-7cc0-88c8-000000000001";
    let forms = json!({ "elicitation": { "form": {} } });
    let arguments = json!({ "from_revision": true });
    for (modern, changes) in [(false, true), (true, true), (false, false), (true, false)] {
        let (_folder, record) = demo();
        damage(&record, "point_measurements", measurement);
        let (result, message) = if modern {
            let mut app = App::modern(&record, forms.clone());
            let first = app.request("tools/call", json!({ "name": "repair", "arguments": arguments.clone() }))
                ["result"]
                .clone();
            assert_eq!(first["resultType"], "input_required", "{first}");
            let message = first["inputRequests"]["confirm"]["params"]["message"].as_str().unwrap().to_string();
            if changes {
                damage(&record, "sleep_sessions", sleep);
            }
            let answer = json!({ "confirm": { "action": "accept", "content": { "id": database_id } } });
            let second = json!({ "name": "repair", "arguments": arguments.clone(), "inputResponses": answer, "requestState": first["requestState"] });
            (app.request("tools/call", second)["result"].clone(), message)
        } else {
            let mut app = App::start(&record, forms.clone());
            app.answer = Some(json!({ "action": "accept", "content": { "id": database_id } }));
            let path = record.clone();
            if changes {
                app.while_form_open = Some(Box::new(move || damage(&path, "sleep_sessions", sleep)));
            }
            let result = app.call("repair", arguments.clone());
            (result, app.forms.first().cloned().unwrap_or_default())
        };
        if changes {
            assert_eq!(result["isError"], true, "modern {modern}: {result}");
            let said = text(&result);
            assert!(said.contains("changed after the athlete saw the form"), "{said}");
            assert!(said.contains("1 record") && said.contains("2 records"), "{said}");
            assert!(damaged(&record, "point_measurements", measurement), "nothing was rebuilt");
        } else {
            assert_eq!(result["isError"], false, "modern {modern}: {result}");
            assert!(!damaged(&record, "point_measurements", measurement), "the record was rebuilt");
        }
        assert!(message.contains(database_id) && message.contains("rebuild 1 record "), "{message}");
    }
}

fn names(app: &mut App) -> Vec<String> {
    let listed = app.request("tools/list", json!({}));
    listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn read_only_lists_only_the_tools_that_read() {
    let (_folder, record) = demo();
    let mut app = App::start_with(&record, json!({}), Some(json!({ "level": "read-only" })));
    let listed = names(&mut app);
    assert!(listed.contains(&"records_list".to_string()) && listed.contains(&"connect_status".to_string()));
    for name in ["log", "erase", "preview", "key_set", "update"] {
        assert!(!listed.contains(&name.to_string()), "{name} is listed");
    }
    let refused = app.call("log", json!({ "entry": "sore quads 4/5" }));
    assert_eq!(refused["isError"], true);
    assert!(
        text(&refused).contains("does not include log") && text(&refused).contains("ath mcp access probe"),
        "{refused}"
    );
    assert!(records(&record, "athlete_report").len() <= 1, "nothing was saved");
}

#[test]
fn chosen_data_shows_only_the_shared_categories() {
    let (_folder, record) = demo();
    let access = json!({ "level": "choose", "categories": ["completed_workouts"] });
    let mut app = App::start_with(&record, json!({}), Some(access));
    let listed = names(&mut app);
    for name in ["log", "correct", "erase", "connect_status", "preview", "check"] {
        assert!(!listed.contains(&name.to_string()), "{name} is listed without changes");
    }
    let workouts = app.call("records_list", json!({ "type": "workout_session" }));
    assert_eq!(workouts["structuredContent"]["records"].as_array().unwrap().len(), 1, "{workouts}");
    assert!(workouts["structuredContent"].get("file").is_none(), "the record path is left out");
    let reports = app.call("records_list", json!({ "type": "athlete_report" }));
    assert!(reports["structuredContent"]["records"].as_array().unwrap().is_empty(), "{reports}");
    let goal = records(&record, "goal")[0]["record_id"].as_str().unwrap().to_string();
    let hidden = app.call("records_show", json!({ "record_id": goal }));
    assert_eq!(hidden["isError"], true);
    assert!(text(&hidden).contains("record not found"), "a hidden record looks like a missing one: {hidden}");
    let stats = app.call("stats", json!({}));
    let by_type = stats["structuredContent"]["current_records"]["by_type"].as_object().unwrap();
    assert!(by_type.contains_key("workout_session") && !by_type.contains_key("goal"), "{stats}");
    let series = app.call("series", json!({ "quantity": "hrv_rmssd" }));
    assert_eq!(series["isError"], true, "heart readings are not shared: {series}");
}

#[test]
fn a_correction_with_chosen_data_keeps_what_the_app_cannot_read() {
    let (_folder, record) = demo();
    let workout = records(&record, "workout_session").remove(0);
    let id = workout["record_id"].as_str().unwrap().to_string();
    let mut data = workout["data"].clone();
    data["description"] = json!("SECRET easy loop past my house");
    let output = Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(["correct", &id, "--revision", "1", "--yes", "--data", &data.to_string(), "--file"])
        .arg(&record)
        .current_dir(record.parent().unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let access = json!({ "level": "choose", "categories": ["completed_workouts"], "changes": true });
    let mut app = App::start_with(&record, json!({}), Some(access));
    let shown = app.call("records_show", json!({ "record_id": id }));
    let mut sent = shown["structuredContent"]["record"]["data"].clone();
    assert!(sent.get("description").is_none(), "the app cannot read the description: {sent}");
    sent["activity_type"] = json!("Rowing");
    let preview = app.request(
        "tools/call",
        json!({ "name": "preview", "arguments": { "tool": "correct", "inputs": { "record_id": id, "revision": 2, "data": sent.clone() } } }),
    )["result"]
        .clone();
    assert_eq!(preview["isError"], false, "{preview}");
    assert_eq!(preview["structuredContent"]["after"]["activity_type"], "Rowing");
    assert!(!preview.to_string().contains("SECRET"), "the preview hides the description: {preview}");
    let saved = app.call("correct", json!({ "record_id": id, "revision": 2, "data": sent }));
    assert_eq!(saved["isError"], false, "{saved}");
    let stored = records(&record, "workout_session").remove(0);
    assert_eq!(stored["data"]["activity_type"], "Rowing");
    assert_eq!(stored["data"]["description"], "SECRET easy loop past my house", "the hidden text stays");
    // The saved result the app gets is filtered too.
    assert!(!saved.to_string().contains("SECRET"), "{saved}");
}

#[test]
fn ath_mcp_access_changes_what_an_app_may_see() {
    let (_folder, record) = demo();
    let home = tempfile::tempdir().unwrap();
    let run = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ath"))
            .args(words)
            .env("HOME", home.path())
            .env("APPDATA", home.path())
            .env_remove("XDG_CONFIG_HOME")
            .current_dir(record.parent().unwrap())
            .output()
            .unwrap()
    };
    let none = run(&["mcp", "access", "--json"]);
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("run ath mcp install first"));
    let mut env = std::collections::BTreeMap::new();
    env.insert("HOME".to_string(), home.path().display().to_string());
    env.insert("APPDATA".to_string(), home.path().display().to_string());
    let folder = athleticstandard::mcp::settings::folder(&env).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let settings = json!({ "apps": { "codex": { "record": record, "access": { "level": "full" } }, "claude-code": { "record": record, "access": { "level": "full" } } } });
    std::fs::write(folder.join("mcp.json"), settings.to_string()).unwrap();

    let one = run(&["mcp", "access", "codex", "--access", "choose", "--share", "daily_sleep", "--json"]);
    assert!(one.status.success(), "{}", String::from_utf8_lossy(&one.stderr));
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("mcp.json")).unwrap()).unwrap();
    assert_eq!(
        saved["apps"]["codex"]["access"],
        json!({ "level": "choose", "categories": ["daily_sleep"], "changes": false })
    );
    assert_eq!(saved["apps"]["claude-code"]["access"]["level"], "full", "only codex changed");
    let every = run(&["mcp", "access", "--access", "read-only"]);
    assert!(every.status.success());
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("mcp.json")).unwrap()).unwrap();
    assert_eq!(saved["apps"]["codex"]["access"]["level"], "read-only");
    assert_eq!(saved["apps"]["claude-code"]["access"]["level"], "read-only");
    let private = run(&["mcp", "access", "--access", "choose", "--share", "medications"]);
    assert!(!private.status.success());
    assert!(String::from_utf8_lossy(&private.stderr).contains("never shared with an app"));
    let unknown = run(&["mcp", "access", "cursor", "--access", "full"]);
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("cursor is not set up"));
}

/// Fill a page the connector serves: read its form, then send `value`.
fn fill_page(address: &str, value: &str) -> String {
    use std::io::Read;
    let send = |method: &str, body: &str| {
        let rest = address.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').unwrap();
        let mut stream = std::net::TcpStream::connect(host).unwrap();
        let origin = if method == "POST" { format!("Origin: http://{host}\r\n") } else { String::new() };
        write!(
            stream,
            "{method} /{path} HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    };
    let page = send("GET", "");
    let marker = "name=\"nonce\" value=\"";
    let start = page.find(marker).unwrap_or_else(|| panic!("no form: {page}")) + marker.len();
    let nonce = page[start..start + page[start..].find('"').unwrap()].to_string();
    send("POST", &format!("nonce={nonce}&value={value}"))
}

/// Stand-ins for the password store's own programs (`security` on macOS,
/// `secret-tool` on Linux), which write what they are given to a log beside
/// them, so no test touches the real store.
#[cfg(unix)]
fn stand_in_store(folder: &Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let bin = folder.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = folder.join("store.log");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{0}'\nif [ \"$1\" = store ]; then cat >> '{0}'; printf '\\n' >> '{0}'; fi\nexit 0\n",
        log.display()
    );
    for name in ["security", "secret-tool"] {
        let path = bin.join(name);
        std::fs::write(&path, &script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (bin, log)
}

#[cfg(unix)]
#[test]
fn a_secret_is_typed_on_a_page_and_never_passes_through_the_chat() {
    let (folder, record) = demo();
    let (bin, log) = stand_in_store(folder.path());
    let links = json!({ "elicitation": { "form": {}, "url": {} } });

    let mut app = App::start_in(&record, links.clone(), &bin);
    app.page_value = Some("s3cret-key".to_string());
    let saved = app.call("key_set", json!({ "gateway": "vercel" }));
    assert_eq!(saved["isError"], false, "{saved}");
    assert!(saved["structuredContent"]["output"].as_str().unwrap().contains("saved a vercel key"), "{saved}");
    assert!(!saved.to_string().contains("s3cret-key"), "the reply never holds the secret: {saved}");
    let stored = std::fs::read_to_string(&log).unwrap();
    assert!(stored.contains("vercel") && stored.contains("s3cret-key"), "{stored}");

    // A declined link saves nothing, and says so.
    std::fs::remove_file(&log).unwrap();
    app.page_value = None;
    let declined = app.call("key_set", json!({ "gateway": "openrouter" }));
    assert_eq!(declined["isError"], true, "{declined}");
    assert!(text(&declined).contains("did not open the page"), "{declined}");
    assert!(!log.exists(), "nothing was saved");

    // An app that cannot open links gets the terminal command.
    let mut forms_only = App::start_in(&record, json!({ "elicitation": { "form": {} } }), &bin);
    let refused = forms_only.call("key_set", json!({ "gateway": "vercel" }));
    assert_eq!(refused["isError"], true, "{refused}");
    assert!(text(&refused).contains("cannot open links") && text(&refused).contains("`ath key set`"), "{refused}");
}

#[cfg(unix)]
#[test]
fn on_mcp_2026_07_28_a_page_comes_back_as_input_required_and_the_command_waits() {
    let (folder, record) = demo();
    let (bin, log) = stand_in_store(folder.path());
    let mut app = App::modern_in(&record, json!({ "elicitation": { "url": {} } }), &bin);
    let arguments = json!({ "gateway": "vercel" });
    let first =
        app.request("tools/call", json!({ "name": "key_set", "arguments": arguments.clone() }))["result"].clone();
    assert_eq!(first["resultType"], "input_required", "{first}");
    let asked = &first["inputRequests"]["page"]["params"];
    assert_eq!(asked["mode"], "url", "{first}");
    let address = asked["url"].as_str().unwrap().to_string();
    assert!(address.starts_with("http://127.0.0.1:"), "{address}");
    let state = first["requestState"].as_str().unwrap().to_string();

    // A changed request state finds nothing, and the command keeps waiting.
    let mut tampered = state.clone();
    tampered.pop();
    tampered.push(if state.ends_with('A') { 'B' } else { 'A' });
    let answer = json!({ "page": { "action": "accept" } });
    let refused = app.request(
        "tools/call",
        json!({ "name": "key_set", "arguments": arguments.clone(), "inputResponses": answer.clone(), "requestState": tampered }),
    )["result"]
        .clone();
    assert!(text(&refused).contains("does not match"), "{refused}");

    // The athlete types the secret on the page, and the app calls again.
    assert!(fill_page(&address, "m0dern-key").contains("You can close this page"));
    let done = app.request(
        "tools/call",
        json!({ "name": "key_set", "arguments": arguments.clone(), "inputResponses": answer.clone(), "requestState": state.clone() }),
    )["result"]
        .clone();
    assert_eq!(done["resultType"], "complete", "{done}");
    assert_eq!(done["isError"], false, "{done}");
    assert!(std::fs::read_to_string(&log).unwrap().contains("m0dern-key"));
    // The step is used once.
    let again = app.request(
        "tools/call",
        json!({ "name": "key_set", "arguments": arguments, "inputResponses": answer, "requestState": state }),
    )["result"]
        .clone();
    assert!(text(&again).contains("has ended"), "{again}");
}

#[cfg(unix)]
#[test]
fn a_provider_sign_in_asks_for_the_app_secret_on_a_page_then_opens_the_sign_in_link() {
    use fake_server::{Answer, FakeServer, Seen};
    if std::net::TcpListener::bind(("127.0.0.1", athleticstandard_connect::providers::CALLBACK_PORT)).is_err() {
        eprintln!("skipped: port {} is in use on this computer", athleticstandard_connect::providers::CALLBACK_PORT);
        return;
    }
    let polar = FakeServer::start(|seen: &Seen| match (seen.method.as_str(), seen.path()) {
        ("GET", "/oauth2/authorization") => {
            let redirect = seen.param("redirect_uri").unwrap();
            let state = seen.param("state").unwrap();
            Answer::text(302, "").header("Location", &format!("{redirect}?code=code-1&state={state}"))
        }
        ("POST", "/v2/oauth2/token") => {
            Answer::json(200, json!({ "access_token": "invented-token-55", "x_user_id": 4242 }))
        }
        ("POST", "/v3/users") => Answer::json(200, json!({})),
        _ => Answer::text(404, ""),
    });
    let (folder, record) = demo();
    let (bin, log) = stand_in_store(folder.path());
    let links = json!({ "elicitation": { "url": {} } });
    let mut app = App::start_for_provider(&record, links, &bin, &polar.root);
    app.page_value = Some("invented-client-secret-77".to_string());
    let connected = app.call("connect_polar", json!({ "client_id": "invented-client" }));
    assert_eq!(connected["isError"], false, "{connected}");
    assert_eq!(connected["structuredContent"]["connected"], true, "{connected}");
    assert!(!connected.to_string().contains("invented-client-secret-77"), "{connected}");
    assert!(!connected.to_string().contains("invented-token-55"), "{connected}");
    let token = &polar.seen_at("/v2/oauth2/token")[0];
    assert_eq!(token.param("code").as_deref(), Some("code-1"));
    let stored = std::fs::read_to_string(&log).unwrap();
    assert!(stored.contains("connect:polar") && stored.contains("invented-client-secret-77"), "{stored}");
}

#[test]
fn a_change_of_access_reaches_a_connector_that_keeps_running() {
    let (_folder, record) = demo();
    let mut app = App::start_with(&record, json!({}), Some(json!({ "level": "full" })));
    assert!(names(&mut app).contains(&"log".to_string()));
    // The athlete runs ath mcp access probe --access read-only while the app runs.
    let mut env = std::collections::BTreeMap::new();
    env.insert("HOME".to_string(), app._home.path().display().to_string());
    env.insert("APPDATA".to_string(), app._home.path().display().to_string());
    let folder = athleticstandard::mcp::settings::folder(&env).unwrap();
    let settings = json!({ "apps": { "probe": { "record": record, "access": { "level": "read-only" } } } });
    std::fs::write(folder.join("mcp.json"), settings.to_string()).unwrap();
    let refused = app.call("log", json!({ "entry": "sore quads 4/5" }));
    assert_eq!(refused["isError"], true, "{refused}");
    assert!(!names(&mut app).contains(&"log".to_string()), "the tool list follows the new access");
}

// ---- Views (spec section 12.9) ---------------------------------------------------------

/// The capabilities of an app that shows MCP Apps views.
fn shows_views() -> Value {
    json!({ "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } } })
}

#[test]
fn an_app_that_shows_views_reads_both_pages_and_each_tool_points_to_its_view() {
    use athleticstandard::mcp::views::{View, MEDIA_TYPE};
    let (_folder, record) = demo();
    let mut app = App::start(&record, shows_views());
    let listed = app.request("resources/list", json!({}));
    let resources = listed["result"]["resources"].as_array().unwrap();
    let addresses: Vec<&str> = resources.iter().map(|resource| resource["uri"].as_str().unwrap()).collect();
    assert_eq!(addresses, ["ui://ath/workouts.html", "ui://ath/readings.html"], "{listed}");
    for resource in resources {
        assert_eq!(resource["mimeType"], MEDIA_TYPE, "{resource}");
    }
    for view in View::ALL {
        let read = app.request("resources/read", json!({ "uri": view.uri() }));
        let contents = read["result"]["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 1, "{read}");
        assert_eq!(contents[0]["uri"], view.uri());
        assert_eq!(contents[0]["mimeType"], MEDIA_TYPE);
        assert_eq!(contents[0]["text"], view.html(), "the page is the one built into ath");
        assert_eq!(contents[0]["_meta"]["ui"]["prefersBorder"], true);
        assert!(contents[0]["_meta"]["ui"].get("csp").is_none(), "the page asks for no outside origin");
    }
    let missing = app.request("resources/read", json!({ "uri": "ui://ath/elsewhere.html" }));
    assert_eq!(missing["error"]["code"], -32002, "{missing}");

    let tools = app.request("tools/list", json!({}));
    for tool in tools["result"]["tools"].as_array().unwrap() {
        let expected = match tool["name"].as_str().unwrap() {
            "records_list" => Some(View::Workouts.uri()),
            "series" | "recordings" => Some(View::Readings.uri()),
            _ => None,
        };
        assert_eq!(tool["_meta"]["ui"]["resourceUri"].as_str(), expected, "{tool}");
        assert_eq!(tool["_meta"]["ui/resourceUri"].as_str(), expected, "{tool}");
    }
    // The result itself stays whole, for apps that show no views.
    let result = app.call("records_list", json!({ "type": "workout_session" }));
    assert_eq!(result["structuredContent"], ath_json(&record, &["records", "list", "--type", "workout_session"]));

    // An app on MCP 2026-07-28 learns of the views when it asks what the
    // server offers.
    let mut modern = App::modern(&record, shows_views());
    let discover = modern.request("server/discover", json!({}));
    let capabilities = &discover["result"]["capabilities"];
    assert!(capabilities["resources"].is_object(), "{discover}");
    assert!(capabilities["extensions"]["io.modelcontextprotocol/ui"].is_object(), "{discover}");
    let read = modern.request("resources/read", json!({ "uri": View::Readings.uri() }));
    assert_eq!(read["result"]["contents"][0]["text"], View::Readings.html(), "{read}");
}

/// Every key anywhere in a JSON value.
fn keys(value: &Value, found: &mut std::collections::BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                found.insert(key.clone());
                keys(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|inner| keys(inner, found)),
        _ => {}
    }
}

/// The page reads each of these fields, and the real result holds each one.
/// Without a JavaScript engine in the tests, this reads the page's script.
fn reads(page: &str, result: &Value, fields: &[&str]) {
    let mut found = std::collections::BTreeSet::new();
    keys(result, &mut found);
    for field in fields {
        assert!(page.contains(&format!(".{field}")), "the page does not read {field}");
        assert!(found.contains(*field), "the result holds no {field}: {result}");
    }
}

#[test]
fn each_view_reads_the_fields_the_real_results_hold() {
    use athleticstandard::mcp::views::View;
    let (_folder, record) = demo();
    let mut app = App::start(&record, shows_views());
    let workouts = View::Workouts.html();
    let listed = app.call("records_list", json!({ "type": "workout_session" }));
    assert!(workouts.contains("record.record_type === \"workout_session\""), "the list picks the workouts");
    let fields = [
        "records",
        "more",
        "record_type",
        "is_deleted",
        "data",
        "start_at",
        "end_at",
        "activity_type",
        "source_reported_summaries",
        "summary_type",
        "standard_value",
        "standard_unit",
        "segments",
        "label",
    ];
    reads(workouts, &listed["structuredContent"], &fields);

    let readings = View::Readings.html();
    let days = app.call("series", json!({ "quantity": "heart_rate" }));
    let fields = ["quantity", "unit", "truncated", "days", "date", "source_id", "mean", "minimum", "maximum"];
    reads(readings, &days["structuredContent"], &fields);
    let samples = app.call("series", json!({ "quantity": "heart_rate", "raw": true }));
    reads(readings, &samples["structuredContent"], &["samples", "data", "source_id", "recorded_at", "standard_value"]);
    let recording = records(&record, "device_recording")[0]["record_id"].as_str().unwrap().to_string();
    let read = app.call("recordings", json!({ "recording": recording }));
    let fields = ["recordings", "recording_id", "start_at", "unit", "readings", "at", "value"];
    reads(readings, &read["structuredContent"], &fields);
}

#[cfg(unix)]
#[test]
fn the_connector_ends_soon_when_the_app_leaves_while_a_page_waits() {
    let (folder, record) = demo();
    let (bin, _log) = stand_in_store(folder.path());
    let mut app = App::modern_in(&record, json!({ "elicitation": { "url": {} } }), &bin);
    let first =
        app.request("tools/call", json!({ "name": "key_set", "arguments": { "gateway": "vercel" } }))["result"].clone();
    assert_eq!(first["resultType"], "input_required", "{first}");
    // The app quits without opening the page.
    app.input = None;
    let started = std::time::Instant::now();
    while app.child.try_wait().unwrap().is_none() {
        assert!(started.elapsed() < std::time::Duration::from_secs(20), "ath mcp serve still runs after the app left");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_change_with_nothing_to_do_asks_for_no_id() {
    let (_folder, record) = demo();
    // The app declines any form, so a form asked for would end the call.
    let mut app = App::start(&record, json!({ "elicitation": { "form": {} } }));
    let migrated = app.call("migrate", json!({}));
    assert_eq!(migrated["isError"], false, "{migrated}");
    assert!(migrated.to_string().contains("no migration is required"), "{migrated}");
    assert!(!migrated.to_string().contains("did not confirm"), "{migrated}");
}

/// The stored deletion of a record: who deleted it, as the record keeps it.
fn deleted_by(record: &Path, record_id: &str) -> Value {
    let connection = rusqlite::Connection::open(record).unwrap();
    let stored: String = connection
        .query_row("SELECT deleted_by_json FROM record_deletions WHERE record_id = ?1", [record_id], |row| row.get(0))
        .unwrap();
    serde_json::from_str(&stored).unwrap()
}

/// Who made one revision of a record.
fn changed_by(record: &Path, record_id: &str, revision: u64) -> Value {
    let shown = ath_json(record, &["records", "show", record_id, "--history"]);
    let history = shown["history"].as_array().unwrap();
    let found = history.iter().find(|entry| entry["revision"] == revision);
    found.unwrap_or_else(|| panic!("no revision {revision}: {shown}"))["changed_by"].clone()
}

/// A link and a deletion made through the connector name the AI app and its
/// version, as an entry the app saves does (spec section 12.8). The same
/// commands in a terminal still name the athlete.
#[test]
fn a_link_and_a_deletion_from_an_app_name_the_app() {
    let (_folder, record) = demo();
    ath_ok(&record, &["log", "Fran 4:10", "--yes"]);
    let result = records(&record, "benchmark_result")
        .into_iter()
        .find(|result| result["data"]["input_score_text"] == "4:10")
        .unwrap();
    let result_id = result["record_id"].as_str().unwrap().to_string();
    let mut app = App::start(&record, json!({}));

    let linked = app.call("link", json!({ "result_id": result_id, "session_id": WORKOUT, "revision": 1 }));
    assert_eq!(linked["isError"], false, "{linked}");
    let actor = changed_by(&record, &result_id, 2);
    assert_eq!((&actor["author_type"], &actor["agent"]), (&json!("agent"), &json!("probe")), "{actor}");
    assert_eq!(actor["agent_version"], "1.2.3", "{actor}");

    let deleted = app.call("delete", json!({ "record_id": result_id, "revision": 2 }));
    assert_eq!(deleted["isError"], false, "{deleted}");
    let actor = deleted_by(&record, &result_id);
    assert_eq!((&actor["author_type"], &actor["agent"]), (&json!("agent"), &json!("probe")), "{actor}");
    assert_eq!(actor["agent_version"], "1.2.3", "{actor}");

    // In a terminal, without --agent, the athlete made the change.
    let before = records(&record, "athlete_report");
    ath_ok(&record, &["log", "sore quads 4/5", "--yes"]);
    let report = records(&record, "athlete_report").into_iter().find(|report| !before.contains(report)).unwrap();
    let report_id = report["record_id"].as_str().unwrap().to_string();
    ath_ok(&record, &["delete", &report_id, "--revision", "1", "--yes"]);
    assert_eq!(deleted_by(&record, &report_id), json!({ "author_type": "athlete" }));
}

/// The summary of a preview names the command as the app gave it. Only the
/// connector's own `--json` is left out, never words inside an input.
#[test]
fn a_preview_summary_keeps_the_words_of_each_input() {
    let (_folder, record) = demo();
    let mut app = App::start(&record, json!({}));
    let entry = json!({ "entry": "sore quads --json 4/5" });
    let preview = app
        .request("tools/call", json!({ "name": "preview", "arguments": { "tool": "log", "inputs": entry } }))["result"]
        .clone();
    assert_eq!(preview["isError"], false, "{preview}");
    assert_eq!(
        text(&preview),
        "Preview of ath log --agent probe -- 'sore quads --json 4/5'. Nothing was saved.",
        "{preview}"
    );
}

/// The command an app without forms gives the athlete runs as it is printed:
/// from another folder, on a record whose folder name has a space and a quote
/// in it. It reaches the step where the athlete types the record's ID, and a
/// wrong ID erases nothing.
#[cfg(unix)]
#[test]
fn the_printed_erase_command_runs_in_a_terminal_and_asks_for_the_id() {
    let folder = common::private_folder();
    let records_folder = folder.path().join("the athlete's records");
    std::fs::create_dir(&records_folder).unwrap();
    let record = records_folder.join("athlete.ath.sqlite");
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
    std::fs::copy(demo, &record).unwrap();
    let (id, revision) = first_goal(&record);

    let mut app = App::start(&record, json!({}));
    let refused = app.call("erase", json!({ "record_id": id, "revision": revision }));
    assert_eq!(refused["isError"], true, "{refused}");
    let said = text(&refused);
    let command = said.split("instead: ").nth(1).unwrap_or_else(|| panic!("no command in {said}")).to_string();
    assert!(command.starts_with("ath erase "), "{command}");

    let ath = Path::new(env!("CARGO_BIN_EXE_ath")).parent().unwrap().to_path_buf();
    let home = tempfile::tempdir().unwrap();
    let mut running = terminal::Running::start(folder.path(), &command, &ath, home.path());
    running.wait_for("Permanently erase these records? [y] yes  [n] no ");
    running.answer("y");
    running.wait_for(&format!("Type the record ID {id} to confirm permanent erasure: "));
    running.answer("not the id");
    let (status, screen) = running.finish();
    assert_eq!(status, 1, "{screen}");
    assert!(screen.contains("second confirmation did not exactly match the record ID; nothing was erased"), "{screen}");
    assert_eq!(records(&record, "goal").len(), 1, "nothing was erased");
}

/// A command run by `sh` on a pseudoterminal, as a person runs it in a
/// terminal. `tests/cli_terminal.rs` has the full set of these helpers.
#[cfg(unix)]
mod terminal {
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    const TIMEOUT: Duration = Duration::from_secs(30);

    /// `ptsname` returns a shared buffer, so one test at a time calls it.
    static PTSNAME: Mutex<()> = Mutex::new(());

    /// What the terminal has shown so far, and whether the program closed it.
    type Screen = Arc<(Mutex<(Vec<u8>, bool)>, Condvar)>;

    pub struct Running {
        child: Child,
        master: File,
        screen: Screen,
    }

    impl Running {
        /// Run `command` with `sh -c` in `cwd`, with `bin` first on `PATH`.
        pub fn start(cwd: &Path, command: &str, bin: &Path, home: &Path) -> Running {
            // SAFETY: each call is checked, and the descriptor is owned by the
            // File from here on. `ptsname` is called under a lock, and its
            // string is copied before the lock is released.
            let (master, slave_path) = unsafe {
                let fd = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
                assert!(fd >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
                let master = File::from_raw_fd(fd);
                assert_eq!(libc::grantpt(fd), 0, "grantpt: {}", std::io::Error::last_os_error());
                assert_eq!(libc::unlockpt(fd), 0, "unlockpt: {}", std::io::Error::last_os_error());
                let _guard = PTSNAME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let name = libc::ptsname(fd);
                assert!(!name.is_null(), "ptsname: {}", std::io::Error::last_os_error());
                (master, std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned())
            };
            let slave = {
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .custom_flags(libc::O_NOCTTY)
                    .open(&slave_path)
                    .unwrap()
            };
            let path = std::env::var("PATH").unwrap_or_default();
            let mut started = Command::new("/bin/sh");
            started
                .args(["-c", command])
                .current_dir(cwd)
                .env("PATH", format!("{}:{path}", bin.display()))
                .env("HOME", home)
                .env("TZ", "UTC")
                .stdin(Stdio::from(slave.try_clone().unwrap()))
                .stdout(Stdio::from(slave.try_clone().unwrap()))
                .stderr(Stdio::from(slave));
            let child = started.spawn().unwrap();
            // Only the program holds the terminal side now, so the controlling
            // side reads an end when the program exits.
            drop(started);
            let screen: Screen = Arc::new((Mutex::new((Vec::new(), false)), Condvar::new()));
            let shared = Arc::clone(&screen);
            let mut reader = master.try_clone().unwrap();
            std::thread::spawn(move || {
                let mut buffer = [0u8; 4096];
                loop {
                    // Linux reports EIO once the terminal side is closed.
                    let read = reader.read(&mut buffer).unwrap_or(0);
                    let (lock, changed) = &*shared;
                    let mut screen = lock.lock().unwrap();
                    if read == 0 {
                        screen.1 = true;
                        changed.notify_all();
                        return;
                    }
                    screen.0.extend_from_slice(&buffer[..read]);
                    changed.notify_all();
                }
            });
            Running { child, master, screen }
        }

        fn text(&self) -> String {
            let screen = self.screen.0.lock().unwrap();
            String::from_utf8_lossy(&screen.0).replace("\r\n", "\n")
        }

        /// Wait until the terminal shows `text`, or fail after the timeout.
        pub fn wait_for(&self, text: &str) {
            let (lock, changed) = &*self.screen;
            let deadline = Instant::now() + TIMEOUT;
            let mut screen = lock.lock().unwrap();
            loop {
                let shown = String::from_utf8_lossy(&screen.0).replace("\r\n", "\n");
                if shown.contains(text) {
                    return;
                }
                let now = Instant::now();
                assert!(!screen.1 && now < deadline, "the terminal never showed {text:?}; it showed:\n{shown}");
                screen = changed.wait_timeout(screen, deadline - now).unwrap().0;
            }
        }

        /// Type a line, as a person would after reading the prompt.
        pub fn answer(&mut self, line: &str) {
            self.master.write_all(format!("{line}\n").as_bytes()).unwrap();
            self.master.flush().unwrap();
        }

        /// Wait for the program to exit. Returns its exit status and what the
        /// terminal showed.
        pub fn finish(mut self) -> (i32, String) {
            let deadline = Instant::now() + TIMEOUT;
            let status = loop {
                if let Some(status) = self.child.try_wait().unwrap() {
                    break status;
                }
                if Instant::now() >= deadline {
                    let _ = self.child.kill();
                    panic!("the command did not exit; the terminal showed:\n{}", self.text());
                }
                std::thread::sleep(Duration::from_millis(20));
            };
            let (lock, changed) = &*self.screen;
            let mut screen = lock.lock().unwrap();
            while !screen.1 && Instant::now() < deadline {
                screen = changed.wait_timeout(screen, Duration::from_millis(100)).unwrap().0;
            }
            drop(screen);
            (status.code().unwrap_or(-1), self.text())
        }
    }
}
