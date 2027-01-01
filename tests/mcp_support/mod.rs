//! Every MCP tool through a real MCP client (spec section 18). This module holds
//! the client side: rmcp's own client, an athlete who answers the connector's
//! forms and pages, the athlete's computer with stand-in programs and a
//! stand-in model gateway, and the sweep that calls every tool and checks what
//! the record holds afterwards.
//!
//! `tests/mcp_tools.rs` runs the sweep against `ath mcp serve` over standard
//! input and output. `host/tests/mcp_https.rs` runs it against `ath-host`'s
//! `/mcp` over HTTPS, once with the record on a linked computer and once with a
//! copy on the host. Every value is invented. Nothing reaches the internet: the
//! gateway is on 127.0.0.1, the providers point at a closed port there, and the
//! host the commands try is 127.0.0.1 too.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use athleticstandard::mcp::catalog::TOOLS;
use athleticstandard::model::RecordType;
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::{OpenOptions, Store};
use rmcp::model::{
    CallToolRequestParams, ClientConfig, ElicitRequestParams, ElicitResult, ElicitationAction, ElicitationCapability,
    FormElicitationCapability, Implementation, ProtocolVersion, UrlElicitationCapability,
};
use rmcp::service::{ClientInitializeError, ClientLifecycleMode, ClientServiceExt, RequestContext, RunningService};
use rmcp::transport::IntoTransport;
use rmcp::{ClientHandler, ErrorData, RoleClient};
use serde_json::{json, Value};

/// The name and version the client gives, which the records it saves name.
pub const APP: &str = "probe";
pub const APP_VERSION: &str = "1.2.3";

/// The invented gateway key and model.
pub const GATEWAY_KEY: &str = "invented-gateway-key-0001";
pub const MODEL: &str = "invented/reasoner";

/// Records in the demo record.
pub const PROFILE: &str = "01890f3e-e7d3-7cc0-88c8-000000000002";
pub const DEFINITION: &str = "01890f3e-e7d3-7cc0-88c8-000000000006";
pub const POINT_MEASUREMENT: &str = "01890f3e-e7d3-7cc0-88c8-000000000007";
pub const SAMPLE: &str = "01890f3e-e7d3-7cc0-88c8-000000000008";
pub const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";
pub const RESULT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000b";
pub const PREDICTION: &str = "01890f3e-e7d3-7cc0-88c8-000000000010";
pub const GOAL: &str = "01890f3e-e7d3-7cc0-88c8-000000000018";
pub const RECORDING: &str = "01890f3e-e7d3-7cc0-88c8-000000000024";

/// A closed port on this computer, for an address nothing answers.
pub const NOWHERE: &str = "http://127.0.0.1:9";

/// The repository root, from either crate.
pub fn repository() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    if here.join("host").is_dir() {
        here.to_path_buf()
    } else {
        here.parent().unwrap().to_path_buf()
    }
}

/// The demo record's folder.
pub fn demo_folder() -> PathBuf {
    repository().join("examples/demo-athlete")
}

pub fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        // A checkout may hold SQLite's own side files; the record is the file itself.
        if name.ends_with("-wal") || name.ends_with("-shm") {
            continue;
        }
        let target = to.join(&name);
        if path.is_dir() {
            copy_folder(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

// ---- Folders ---------------------------------------------------------------------------

/// A private temporary folder, named by its real path, removed at the end.
pub struct Folder {
    pub path: PathBuf,
}

impl Folder {
    /// A folder straight in the system's temporary folder.
    pub fn new(prefix: &str) -> Folder {
        Folder::new_in(&temporary_folder(), prefix)
    }

    /// A folder inside `base`, a folder whose path has no symbolic link in it.
    /// A folder that is never dropped, such as one held in a `static`, goes
    /// under a folder the next run of the test program removes.
    pub fn new_in(base: &Path, prefix: &str) -> Folder {
        let path = base.join(format!("{prefix}{}", athleticstandard::ids::new_record_id()));
        private(&path);
        Folder { path }
    }
}

/// The system's temporary folder, by its real path.
fn temporary_folder() -> PathBuf {
    athleticstandard::files::simplified(std::fs::canonicalize(std::env::temp_dir()).unwrap())
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Make a folder only its owner can open, as the record's checks want.
pub fn private(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
}

// ---- The athlete's computer ----------------------------------------------------------------

/// A home folder, a training folder with a copy of the demo record, stand-in
/// programs, a stand-in scheduler and password store, and a stand-in gateway.
pub struct Computer {
    pub folder: Folder,
    pub home: PathBuf,
    pub bin: PathBuf,
    pub record: PathBuf,
    pub gateway: Gateway,
    /// The gateway key is in the environment, not in the password store.
    pub key_in_environment: bool,
}

impl Computer {
    /// A computer with a copy of the demo record. On Windows the password store
    /// is never reached, so the gateway key is always in the environment there.
    pub fn new(key_in_environment: bool) -> Computer {
        Computer::with_record(&demo_folder(), key_in_environment)
    }

    /// A computer with a copy of the demo record, in a folder inside `base`.
    pub fn new_in(base: &Path, key_in_environment: bool) -> Computer {
        Computer::with_record_in(base, &demo_folder(), key_in_environment)
    }

    /// A computer with a copy of the record in `source`, a folder that holds
    /// `athlete.ath.sqlite`.
    pub fn with_record(source: &Path, key_in_environment: bool) -> Computer {
        Computer::with_record_in(&temporary_folder(), source, key_in_environment)
    }

    fn with_record_in(base: &Path, source: &Path, key_in_environment: bool) -> Computer {
        let folder = Folder::new_in(base, "ath-mcp-computer-");
        let home = folder.path.join("home");
        let bin = folder.path.join("bin");
        let training = folder.path.join("training");
        for path in [&home, &bin, &training, &folder.path.join("tmp"), &folder.path.join("store")] {
            private(path);
        }
        copy_folder(source, &training);
        let computer = Computer {
            home,
            bin,
            record: training.join("athlete.ath.sqlite"),
            gateway: Gateway::start(),
            key_in_environment: key_in_environment || cfg!(windows),
            folder,
        };
        computer.stand_in_store();
        computer
    }

    /// A computer whose record does not exist yet.
    pub fn empty() -> Computer {
        let empty = Folder::new("ath-mcp-empty-");
        let computer = Computer::with_record(&empty.path, false);
        assert!(!computer.record.exists());
        computer
    }

    pub fn training(&self) -> PathBuf {
        self.record.parent().unwrap().to_path_buf()
    }

    pub fn scheduler(&self) -> PathBuf {
        self.folder.path.join("scheduler")
    }

    /// The environment a connector or a linked computer runs with. It holds
    /// only these values, so no key or setting of the person running the tests
    /// reaches a command.
    pub fn env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        let home = self.home.display().to_string();
        env.insert("HOME".into(), home.clone());
        env.insert("USERPROFILE".into(), home);
        env.insert("APPDATA".into(), self.home.join("AppData").display().to_string());
        env.insert("PATH".into(), self.bin.display().to_string());
        let temporary = self.folder.path.join("tmp").display().to_string();
        for name in ["TMPDIR", "TEMP", "TMP"] {
            env.insert(name.into(), temporary.clone());
        }
        if let Ok(root) = std::env::var("SystemRoot") {
            env.insert("SystemRoot".into(), root);
        }
        env.insert("ATH_SCHEDULER_FOLDER".into(), self.scheduler().display().to_string());
        env.insert("ATH_GATEWAY_BASE_URL".into(), self.gateway.root.clone());
        env.insert("ATH_CONNECT_BASE_URL".into(), NOWHERE.into());
        env.insert("ATH_NO_BROWSER".into(), "1".into());
        if self.key_in_environment {
            env.insert("AI_GATEWAY_API_KEY".into(), GATEWAY_KEY.into());
        }
        env
    }

    /// Stand-ins for the password store's own programs, `security` on macOS
    /// and `secret-tool` on Linux, that keep each secret in a file in a folder
    /// of their own. Windows reaches its store through PowerShell, which the
    /// `PATH` above leaves out, so a command there finds no store at all.
    fn stand_in_store(&self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let store = self.folder.path.join("store");
            let script = format!(
                r#"#!/bin/sh
PATH=/usr/bin:/bin
store='{}'
operation="$1"
shift
service=''
account=''
secret=''
while [ $# -gt 0 ]; do
  case "$1" in
    -s|service) service="$2"; shift 2 ;;
    -a|account) account="$2"; shift 2 ;;
    -w) if [ $# -gt 1 ]; then secret="$2"; shift 2; else shift; fi ;;
    --label) shift 2 ;;
    *) shift ;;
  esac
done
file="$store/$service.$account"
case "$operation" in
  find-generic-password|lookup) [ -f "$file" ] || exit 44; cat "$file" ;;
  add-generic-password) printf '%s' "$secret" > "$file" ;;
  store) cat > "$file" ;;
  delete-generic-password|clear) rm -f "$file" ;;
esac
"#,
                store.display()
            );
            for name in ["security", "secret-tool"] {
                let path = self.bin.join(name);
                std::fs::write(&path, &script).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
    }

    /// The secrets the stand-in store holds, by account, such as `vercel`.
    pub fn saved(&self) -> BTreeMap<String, String> {
        let mut saved = BTreeMap::new();
        for entry in std::fs::read_dir(self.folder.path.join("store")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let account = name.split_once('.').map(|(_, account)| account).unwrap_or(&name).to_string();
            saved.insert(account, std::fs::read_to_string(&path).unwrap().trim_end().to_string());
        }
        saved
    }

    /// The scheduled pulls in the stand-in scheduler.
    pub fn scheduled(&self) -> usize {
        std::fs::read_dir(self.scheduler()).map(|entries| entries.count()).unwrap_or(0)
    }
}

// ---- A stand-in model gateway -------------------------------------------------------------

/// An AI gateway on 127.0.0.1 with one reasoning model, which predicts 4:50
/// for every benchmark. It keeps each request as `METHOD /path Authorization`.
pub struct Gateway {
    pub root: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Gateway {
    pub fn start() -> Gateway {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let kept = kept.clone();
                std::thread::spawn(move || answer_gateway(stream, &kept));
            }
        });
        Gateway { root, seen }
    }

    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn answer_gateway(stream: TcpStream, seen: &Mutex<Vec<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut words = line.split_whitespace();
    let (method, path) = (words.next().unwrap_or_default().to_string(), words.next().unwrap_or_default().to_string());
    let (mut length, mut authorization) = (0usize, String::new());
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
            break;
        }
        let (name, value) = header.split_once(':').unwrap_or((&header, ""));
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap_or(0),
            "authorization" => authorization = value.trim().to_string(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body);
    seen.lock().unwrap().push(format!("{method} {path} {authorization}"));
    let prediction = json!({
        "predicted_score": { "duration_s": 290 },
        "predicted_range": { "low": { "duration_s": 280 }, "high": { "duration_s": 300 } },
        "confidence": "moderate",
        "reasoning": "An invented answer from the test gateway.",
    });
    let (status, reply) = match (method.as_str(), path.as_str()) {
        ("GET", "/models") => {
            ("200 OK", json!({ "data": [{ "id": MODEL, "type": "language", "tags": ["reasoning"] }] }))
        }
        ("POST", "/chat/completions") => {
            ("200 OK", json!({ "model": MODEL, "choices": [{ "message": { "content": prediction.to_string() } }] }))
        }
        _ => ("404 Not Found", json!({ "error": "not here" })),
    };
    let reply = reply.to_string();
    let mut stream = stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
}

// ---- The athlete, who answers forms and pages ---------------------------------------------

/// What the athlete does with a link to a page elsewhere, such as a host's
/// approval page. True when they did what the page asked.
pub type Opener = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// What the athlete does when the connector asks.
#[derive(Default)]
pub struct Answers {
    /// The ID typed in a confirmation form. `None` declines the form.
    pub typed: Option<String>,
    /// What is typed on a page on this computer. `None` declines the link.
    pub page: Option<String>,
    /// What the athlete does with any other link. `None` declines it.
    pub opener: Option<Opener>,
    /// Every form and link the connector asked for, as JSON.
    pub asked: Vec<Value>,
}

/// The client handler: a chat app that can show forms and open links, with
/// the athlete in front of it.
#[derive(Clone, Default)]
pub struct Athlete {
    pub answers: Arc<Mutex<Answers>>,
}

impl ClientHandler for Athlete {
    fn get_info(&self) -> ClientConfig {
        let mut info = ClientConfig::default();
        info.protocol_version = ProtocolVersion::V_2025_11_25;
        info.client_info = Implementation::new(APP, APP_VERSION);
        info.capabilities.elicitation = Some(
            ElicitationCapability::new()
                .with_form(FormElicitationCapability::new())
                .with_url(UrlElicitationCapability::new()),
        );
        info
    }

    async fn create_elicitation(
        &self,
        request: ElicitRequestParams,
        _context: RequestContext<RoleClient>,
    ) -> Result<ElicitResult, ErrorData> {
        let (typed, page, opener) = {
            let mut answers = self.answers.lock().unwrap();
            answers.asked.push(serde_json::to_value(&request).unwrap());
            (answers.typed.clone(), answers.page.clone(), answers.opener.clone())
        };
        match request {
            ElicitRequestParams::FormElicitationParams { .. } => Ok(match typed {
                Some(id) => ElicitResult::new(ElicitationAction::Accept).with_content(json!({ "id": id })),
                None => ElicitResult::new(ElicitationAction::Decline),
            }),
            ElicitRequestParams::UrlElicitationParams { url, .. } => {
                let opened = match (page, opener) {
                    // The athlete opens the page on this computer and types the value.
                    (Some(value), _) if url.starts_with("http://127.0.0.1:") => {
                        tokio::task::spawn_blocking(move || fill_page(&url, &value)).await.unwrap();
                        true
                    }
                    (_, Some(opener)) if !url.starts_with("http://127.0.0.1:") => {
                        tokio::task::spawn_blocking(move || opener(&url)).await.unwrap()
                    }
                    _ => false,
                };
                let action = if opened { ElicitationAction::Accept } else { ElicitationAction::Decline };
                Ok(ElicitResult::new(action))
            }
            // A kind of request this app does not know is declined.
            _ => Ok(ElicitResult::new(ElicitationAction::Decline)),
        }
    }
}

/// Fill a page `ath` serves on 127.0.0.1: read its form, then send `value`.
fn fill_page(address: &str, value: &str) -> String {
    let send = |method: &str, body: &str| {
        let rest = address.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        let origin = if method == "POST" { format!("Origin: http://{host}\r\n") } else { String::new() };
        write!(
            stream,
            "{method} /{path} HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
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

// ---- The client -----------------------------------------------------------------------------

/// Which protocol the client speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// MCP 2025-11-25: `initialize`, and forms and links asked while a call waits.
    Initialize,
    /// MCP 2026-07-28: `server/discover`, and forms and links returned as
    /// "input required", which the client answers in its next call.
    Discover,
}

/// rmcp's client, used from a test's own thread.
pub struct Client {
    runtime: tokio::runtime::Handle,
    service: Option<RunningService<RoleClient, Athlete>>,
    pub athlete: Athlete,
    called: BTreeSet<String>,
}

impl Client {
    /// Connect over `transport` and greet the connector.
    pub fn connect<T, E, A>(
        runtime: &tokio::runtime::Handle,
        transport: T,
        protocol: Protocol,
    ) -> Result<Client, Box<ClientInitializeError>>
    where
        T: IntoTransport<RoleClient, E, A> + Send + 'static,
        E: std::error::Error + Send + Sync + 'static,
    {
        let athlete = Athlete::default();
        let lifecycle = match protocol {
            Protocol::Initialize => ClientLifecycleMode::Initialize,
            Protocol::Discover => {
                ClientLifecycleMode::Discover { preferred_versions: vec![ProtocolVersion::V_2026_07_28] }
            }
        };
        let service = runtime.block_on(athlete.clone().serve_with_lifecycle(transport, lifecycle)).map_err(Box::new)?;
        Ok(Client { runtime: runtime.clone(), service: Some(service), athlete, called: BTreeSet::new() })
    }

    fn service(&self) -> &RunningService<RoleClient, Athlete> {
        self.service.as_ref().unwrap()
    }

    /// Every tool the connector lists, as JSON.
    pub fn tools(&self) -> Vec<Value> {
        let listed = self.runtime.block_on(self.service().list_all_tools()).expect("tools/list");
        listed.iter().map(|tool| serde_json::to_value(tool).unwrap()).collect()
    }

    /// Call a tool and give its result as JSON. A protocol error is an `Err`.
    pub fn try_call(&mut self, tool: &str, inputs: Value) -> Result<Value, String> {
        self.called.insert(tool.to_string());
        let arguments = inputs.as_object().cloned().unwrap_or_default();
        let params = CallToolRequestParams::new(tool.to_string()).with_arguments(arguments);
        let service = self.service.as_ref().unwrap();
        let done = self
            .runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(120), service.call_tool(params)).await });
        match done {
            Ok(Ok(result)) => Ok(serde_json::to_value(&result).unwrap()),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => panic!("{tool} gave no answer within two minutes"),
        }
    }

    /// Call a tool and give its result as JSON.
    pub fn call(&mut self, tool: &str, inputs: Value) -> Value {
        self.try_call(tool, inputs).unwrap_or_else(|error| panic!("{tool}: {error}"))
    }

    /// Preview a saving tool.
    pub fn preview(&mut self, tool: &str, inputs: Value) -> Value {
        self.call("preview", json!({ "tool": tool, "inputs": inputs }))
    }

    /// The ID the athlete types in the next confirmation form, or `None` to decline it.
    pub fn types(&self, id: Option<&str>) {
        self.athlete.answers.lock().unwrap().typed = id.map(str::to_string);
    }

    /// What the athlete types on the next page, or `None` to decline the link.
    pub fn types_on_page(&self, value: Option<&str>) {
        self.athlete.answers.lock().unwrap().page = value.map(str::to_string);
    }

    /// What the athlete does with a link to a page elsewhere, or `None` to decline it.
    pub fn opens(&self, opener: Option<Opener>) {
        self.athlete.answers.lock().unwrap().opener = opener;
    }

    /// The forms and links asked for since the last time, as JSON.
    pub fn asked(&self) -> Vec<Value> {
        std::mem::take(&mut self.athlete.answers.lock().unwrap().asked)
    }

    /// The tools this client called.
    pub fn called(&self) -> &BTreeSet<String> {
        &self.called
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(service) = self.service.take() {
            let _ =
                self.runtime.block_on(async { tokio::time::timeout(Duration::from_secs(10), service.cancel()).await });
        }
    }
}

/// The first text of a result.
pub fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap_or_default().to_string()
}

/// A result that is not a refusal, and its structured content.
pub fn done(tool: &str, result: &Value) -> Value {
    assert_ne!(result["isError"], true, "{tool} was refused: {result}");
    result["structuredContent"].clone()
}

/// A refusal whose text holds `words`.
pub fn refused(tool: &str, result: &Value, words: &str) {
    assert_eq!(result["isError"], true, "{tool} was not refused: {result}");
    assert!(text(result).contains(words), "{tool}: expected {words:?} in {result}");
}

/// Every tool name: one for each command, and `preview`.
pub fn every_tool() -> BTreeSet<String> {
    let mut names: BTreeSet<String> = TOOLS.iter().map(|tool| tool.name()).collect();
    names.insert("preview".into());
    names
}

// ---- The record, read where it is ---------------------------------------------------------

/// The record the tools change, read directly, not through the connector.
pub trait Record {
    /// The current records of one type, or of every type, as `ath records
    /// list` shows them. Deleted records are left out.
    fn records(&self, record_type: Option<&str>) -> Vec<Value>;
    /// One record, deleted or not. `None` when it is not there at all.
    fn record(&self, record_id: &str) -> Option<Value>;
    /// Every revision of one record.
    fn history(&self, record_id: &str) -> Vec<Value>;
    fn database_id(&self) -> String;
    /// The record's file, when it is on this computer.
    fn file(&self) -> Option<PathBuf>;
}

/// A record file on this computer.
pub struct LocalRecord(pub PathBuf);

impl LocalRecord {
    fn open(&self) -> Store {
        Store::open(&self.0, OpenOptions { read_only: true, allow_outdated_schema: true }).unwrap()
    }
}

impl Record for LocalRecord {
    fn records(&self, record_type: Option<&str>) -> Vec<Value> {
        let options = ListOptions {
            record_type: record_type.map(|name| RecordType::parse(name).unwrap()),
            include_deleted: false,
            limit: 10_000,
        };
        self.open().list_records(&options).unwrap().iter().map(|record| record.to_value()).collect()
    }

    fn record(&self, record_id: &str) -> Option<Value> {
        self.open().get_record(record_id).unwrap().map(|record| record.to_value())
    }

    fn history(&self, record_id: &str) -> Vec<Value> {
        self.open().revisions(record_id).unwrap().iter().map(|revision| revision.to_value()).collect()
    }

    fn database_id(&self) -> String {
        self.open().metadata().database_id.clone()
    }

    fn file(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }
}

/// True when two JSON values hold the same data. The command prints `270` where
/// the library holds `270.0`, so numbers are compared by value.
pub fn same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left.as_f64() == right.as_f64(),
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| same(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| right.get(key).is_some_and(|other| same(value, other)))
        }
        _ => left == right,
    }
}

fn ids(records: &[Value]) -> Vec<String> {
    records.iter().map(|record| record["record_id"].as_str().unwrap().to_string()).collect()
}

/// The record IDs of one type that are new since `before`.
fn added(record: &dyn Record, record_type: &str, before: &[String]) -> Vec<String> {
    ids(&record.records(Some(record_type))).into_iter().filter(|id| !before.contains(id)).collect()
}

// ---- The sweep ----------------------------------------------------------------------------------

/// Where the tools run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    /// `ath mcp serve` on the athlete's computer.
    Computer,
    /// A hosted connector that sends each call to a linked computer.
    Linked,
    /// A hosted connector that runs each call on its copy of the record.
    HostCopy,
}

impl Home {
    fn hosted(self) -> bool {
        self != Home::Computer
    }
}

/// What a sweep needs besides the client and the record.
pub struct Sweep<'a> {
    pub home: Home,
    /// The athlete's computer, when the record is on one.
    pub computer: Option<&'a Computer>,
    /// A package of the demo record whose profile changed on another
    /// computer, for the import conflict. Only on the athlete's own computer,
    /// because only there can a tool name a file.
    pub conflicting_package: Option<PathBuf>,
}

/// Call every tool, and `preview`, through `client`, and check what the
/// record holds afterwards. The record starts as a copy of the demo record,
/// with full access.
pub fn sweep(client: &mut Client, record: &dyn Record, sweep: &Sweep<'_>) {
    let home = sweep.home;
    let on_copy = home == Home::HostCopy;
    let listed: BTreeSet<String> =
        client.tools().iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(listed, every_tool(), "full access lists every tool");

    // A tool the copy on a host cannot run is refused with the same words each time.
    let needs_computer = |client: &mut Client, tool: &str, inputs: Value| {
        let result = client.call(tool, inputs);
        refused(tool, &result, "needs the athlete's computer");
    };
    // A secret or a sign-in is never started from a hosted chat (D384).
    let needs_person = |client: &mut Client, tool: &str, inputs: Value| {
        let result = client.call(tool, inputs);
        refused(tool, &result, "needs a secret or a sign-in");
        assert!(client.asked().is_empty(), "{tool} asked the athlete for nothing");
    };

    reads(client, record, home);
    gateway_and_keys(client, record, sweep);
    if let Some(package) = &sweep.conflicting_package {
        conflicts(client, record, package);
    } else if on_copy {
        for (tool, inputs) in [
            ("import", json!({})),
            ("conflicts_show", json!({})),
            ("conflicts_resolve", json!({ "record_id": PROFILE, "choice": "local" })),
        ] {
            needs_computer(client, tool, inputs);
        }
    } else {
        // A hosted connector names no file on the computer, so nothing can be imported.
        let before = record.records(None).len();
        let import = client.call("import", json!({}));
        assert_eq!(import["isError"], true, "{import}");
        let named = client.call("import", json!({ "path": demo_folder().display().to_string() }));
        assert_eq!(named["isError"], true, "a hosted call names no file: {named}");
        assert_eq!(record.records(None).len(), before, "nothing was imported");
        refused("conflicts_show", &client.call("conflicts_show", json!({})), "no temporary import conflicts");
        let resolve = client.call("conflicts_resolve", json!({ "record_id": PROFILE, "choice": "local" }));
        refused("conflicts_resolve", &resolve, "no temporary import conflicts");
    }
    if home == Home::Computer {
        whoop_import(client, record);
    }
    saves(client, record, home);
    if on_copy {
        for (tool, inputs) in
            [("apply", json!({ "calculation": "best-efforts", "record": WORKOUT })), ("export", json!({}))]
        {
            needs_computer(client, tool, inputs);
        }
        // An erase runs on the copy, through the host's own erasure, with the
        // ID typed in the form.
        erase(client, record);
        // Each of these says what is true for a copy, and names the route that works.
        refused("migrate", &client.call("migrate", json!({})), "`ath-host migrate`");
        refused("repair", &client.call("repair", json!({})), "ask the person who runs this host");
    } else {
        apply(client, record);
        erase(client, record);
        export(client, record, home, sweep.computer);
        migrate_current(client, record);
        repair(client, record);
    }
    if on_copy {
        for (tool, inputs) in [
            ("update", json!({})),
            ("init", json!({ "name": "Invented Athlete" })),
            ("skill", json!({})),
            ("skill_install", json!({})),
            ("connect_list", json!({})),
            ("connect_status", json!({})),
            ("disconnect", json!({ "provider": "whoop" })),
            ("pull", json!({ "provider": "whoop" })),
            ("sync_on", json!({ "provider": "whoop" })),
            ("sync_off", json!({ "provider": "whoop" })),
            ("sync_status", json!({})),
            ("share", json!({})),
            ("host_sync", json!({})),
            ("host_status", json!({})),
            ("host_resolve", json!({ "record_id": GOAL, "keep": "mine" })),
            ("host_disconnect", json!({})),
        ] {
            needs_computer(client, tool, inputs);
        }
    } else {
        computer_only(client, record, sweep.computer.expect("a computer"));
    }
    // The steps only the athlete can take.
    if home == Home::Computer {
        pages(client, sweep.computer.unwrap());
    } else {
        for (tool, inputs) in [
            ("key_set", json!({ "gateway": "vercel" })),
            ("connect_garmin", json!({})),
            ("connect_polar", json!({ "client_id": "invented-client" })),
            ("connect_whoop", json!({ "client_id": "invented-client" })),
            ("connect_withings", json!({ "client_id": "invented-client" })),
            ("connect_ultrahuman", json!({ "client_id": "invented-client" })),
            ("connect_google", json!({ "client_id": "invented-client" })),
            ("host_connect", json!({ "url": NOWHERE, "client_id": "invented-app" })),
            ("host_sign_in", json!({})),
            ("host_test_kit", json!({ "url": NOWHERE, "client_id": "invented-app" })),
        ] {
            needs_person(client, tool, inputs);
        }
    }
    // Preview takes only a saving tool's name.
    let wrong = client.try_call("preview", json!({ "tool": "stats", "inputs": {} }));
    assert!(wrong.as_ref().is_err_and(|error| error.contains("preview needs the name of a saving tool")), "{wrong:?}");

    let missing: Vec<String> = every_tool().difference(client.called()).cloned().collect();
    assert!(missing.is_empty(), "the sweep did not call {missing:?}");
}

/// The copy of the `athletic-standard` tool skill in `.agents/skills`, from
/// `ath skill`.
fn tool_skill(skills: &Value) -> Value {
    let copies = skills["copies"].as_array().unwrap();
    let wanted = Path::new(".agents").join("skills").join("athletic-standard");
    let found = copies.iter().find(|copy| Path::new(copy["path"].as_str().unwrap()).ends_with(&wanted));
    found.cloned().unwrap_or_else(|| panic!("no copy in .agents/skills: {skills}"))
}

/// The tools that read, checked against the record itself.
fn reads(client: &mut Client, record: &dyn Record, home: Home) {
    let stats = done("stats", &client.call("stats", json!({})));
    assert_eq!(stats["database_id"], record.database_id(), "{stats}");
    assert_eq!(stats["current_records"]["total"], record.records(None).len(), "{stats}");
    assert_eq!(stats["current_records"]["by_type"]["goal"], 1, "{stats}");

    let goals = record.records(Some("goal"));
    let listed = done("records_list", &client.call("records_list", json!({ "type": "goal" })));
    assert_eq!(ids(listed["records"].as_array().unwrap()), ids(&goals), "{listed}");
    assert!(same(&listed["records"][0]["data"], &goals[0]["data"]), "the tool returns the stored data: {listed}");

    let shown = done("records_show", &client.call("records_show", json!({ "record_id": GOAL, "history": true })));
    assert_eq!(shown["record"]["current_revision"], goals[0]["current_revision"], "{shown}");
    assert_eq!(shown["history"].as_array().unwrap().len(), record.history(GOAL).len(), "{shown}");

    let found = done("lookup", &client.call("lookup", json!({ "reference": GOAL })));
    assert_eq!(found["answer"], "available", "{found}");
    assert_eq!(found["current_revision"], goals[0]["current_revision"], "{found}");

    let sample = record.record(SAMPLE).unwrap();
    let series = done("series", &client.call("series", json!({ "quantity": "heart_rate" })));
    assert_eq!(series["days"][0]["source_id"], sample["data"]["source_id"], "{series}");
    assert!(series["days"][0]["sample_count"].as_u64().unwrap() >= 1, "{series}");

    let stored = record.record(RECORDING).unwrap();
    let recordings = done("recordings", &client.call("recordings", json!({ "recording": RECORDING })));
    let first = &recordings["recordings"][0];
    assert_eq!(first["recording_id"], RECORDING, "{recordings}");
    assert_eq!(first["workout_session_id"], stored["data"]["workout_session_id"], "{recordings}");
    assert!(!first["readings"].as_array().unwrap().is_empty(), "{recordings}");

    let summary =
        done("calculate", &client.call("calculate", json!({ "operation": "summary", "quantity": "heart_rate" })));
    assert_eq!(summary["input"]["record_references"][0]["record_id"], SAMPLE, "{summary}");
    assert!(summary["result"][0]["count"].as_u64().unwrap() >= 1, "{summary}");

    let check = done("check", &client.call("check", json!({})));
    assert_eq!(check["valid"], true, "{check}");

    if home == Home::HostCopy {
        return;
    }
    let providers = done("connect_list", &client.call("connect_list", json!({})));
    assert!(providers["result"].as_array().unwrap().iter().any(|provider| provider["connect"] == "whoop"));
    let status = done("connect_status", &client.call("connect_status", json!({})));
    assert!(status["result"].as_array().unwrap().iter().all(|provider| provider["state"] == "not connected"));
    let scheduled = done("sync_status", &client.call("sync_status", json!({})));
    assert_eq!(scheduled, json!({ "scheduler": "the test scheduler folder", "entries": [] }));
    let share = done("share", &client.call("share", json!({})));
    assert_eq!(share, json!({ "built": false, "latest_report": null }));
    let skills = done("skill", &client.call("skill", json!({})));
    assert_eq!(tool_skill(&skills)["state"], "missing", "{skills}");
    refused("host_status", &client.call("host_status", json!({})), "is not connected to a host");
}

/// Keys, models, a prediction made by the gateway, and a backtest.
fn gateway_and_keys(client: &mut Client, record: &dyn Record, sweep: &Sweep<'_>) {
    if sweep.home == Home::HostCopy {
        let predictions = record.records(Some("prediction")).len();
        let evidence = client.preview("predict", json!({ "benchmark": "fran" }));
        refused("predict", &evidence, "needs the athlete's computer");
        for (tool, inputs) in [
            ("key", json!({})),
            ("key_clear", json!({ "gateway": "vercel" })),
            ("models", json!({})),
            ("predict", json!({ "benchmark": "fran" })),
            ("backtest", json!({ "model": [MODEL] })),
        ] {
            refused(tool, &client.call(tool, inputs), "needs the athlete's computer");
        }
        assert_eq!(record.records(Some("prediction")).len(), predictions, "nothing was saved");
        return;
    }
    let computer = sweep.computer.unwrap();
    let keys = done("key", &client.call("key", json!({})));
    assert_eq!(keys["saved"], json!([]), "{keys}");
    if sweep.home == Home::Computer && !computer.key_in_environment {
        // The athlete types the key on a page; it never passes through the chat.
        client.types_on_page(Some(GATEWAY_KEY));
        let saved = client.call("key_set", json!({ "gateway": "vercel" }));
        let output = done("key_set", &saved);
        assert!(output["output"].as_str().unwrap().contains("saved a vercel key"), "{saved}");
        assert!(!saved.to_string().contains(GATEWAY_KEY), "the reply never holds the key: {saved}");
        assert_eq!(computer.saved().get("vercel").map(String::as_str), Some(GATEWAY_KEY));
        let asked = client.asked();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(asked[0]["mode"], "url", "{asked:?}");
        let keys = done("key", &client.call("key", json!({})));
        assert_eq!(keys["saved"], json!(["vercel"]), "{keys}");
        client.types_on_page(None);
    } else {
        assert_eq!(keys["environment"], json!(["vercel"]), "{keys}");
    }

    let models = done("models", &client.call("models", json!({})));
    assert_eq!(models["models"], json!([{ "id": MODEL }]), "{models}");
    let chosen = done("models", &client.call("models", json!({ "default": MODEL })));
    assert_eq!(chosen["default"], MODEL, "{chosen}");
    let saved_model = record.file().unwrap().with_file_name("athlete.ath.model");
    assert!(std::fs::read_to_string(&saved_model).unwrap().contains(MODEL), "{}", saved_model.display());

    let predictions = ids(&record.records(Some("prediction")));
    let evidence = done("preview", &client.preview("predict", json!({ "benchmark": "fran" })));
    assert_eq!(evidence["purpose"], "prediction_evidence", "{evidence}");
    assert_eq!(evidence["benchmark"]["record_id"], DEFINITION, "{evidence}");
    assert_eq!(ids(&record.records(Some("prediction"))), predictions, "a preview saves nothing");
    let predicted = done("predict", &client.call("predict", json!({ "benchmark": "fran" })));
    let new = added(record, "prediction", &predictions);
    assert_eq!(new.len(), 1, "{predicted}");
    let stored = record.record(&new[0]).unwrap();
    assert_eq!(stored["data"]["predicted_score"]["duration_s"], 290.0, "{stored}");
    assert_eq!(stored["data"]["authorship"]["author"]["model"], MODEL, "{stored}");

    let report = done("backtest", &client.call("backtest", json!({ "model": [MODEL] })));
    let file = PathBuf::from(report["report"].as_str().unwrap());
    assert!(file.is_file(), "{report}");
    assert_eq!(file.parent(), record.file().unwrap().parent(), "the report is beside the record");
    let share = done("share", &client.call("share", json!({})));
    assert_eq!(share["latest_report"], report["report"], "{share}");
    // Only the stand-in gateway was asked, with the invented key.
    let seen = computer.gateway.seen();
    assert!(seen.iter().any(|request| request.starts_with("POST /chat/completions")), "{seen:?}");
    assert!(seen.iter().all(|request| request.ends_with(&format!("Bearer {GATEWAY_KEY}"))), "{seen:?}");

    let cleared = done("key_clear", &client.call("key_clear", json!({ "gateway": "vercel" })));
    if sweep.home == Home::Computer && !computer.key_in_environment {
        assert!(computer.saved().is_empty(), "{cleared}");
        let keys = done("key", &client.call("key", json!({})));
        assert_eq!(keys["saved"], json!([]), "{keys}");
    } else {
        assert_eq!(cleared["output"], "no gateway key was saved.", "{cleared}");
    }
}

/// An import whose profile changed both here and in the package: preview,
/// show, resolve, and import.
fn conflicts(client: &mut Client, record: &dyn Record, package: &Path) {
    let package = package.display().to_string();
    refused("conflicts_show", &client.call("conflicts_show", json!({})), "no temporary import conflicts");
    let profile = record.record(PROFILE).unwrap();
    let mut data = profile["data"].clone();
    data["name"] = json!("Local Name");
    let revision = profile["current_revision"].as_u64().unwrap();
    done("correct", &client.call("correct", json!({ "record_id": PROFILE, "revision": revision, "data": data })));

    let preview = done("preview", &client.preview("import", json!({ "path": package })));
    assert_eq!(preview["conflicts"][0]["record_id"], PROFILE, "{preview}");
    assert_eq!(record.record(PROFILE).unwrap()["data"]["name"], "Local Name", "a preview imports nothing");
    let shown = done("conflicts_show", &client.call("conflicts_show", json!({ "record_id": PROFILE })));
    assert_eq!(shown["conflicts"][0]["local"]["data"]["name"], "Local Name", "{shown}");
    assert_eq!(shown["conflicts"][0]["imported"]["data"]["name"], "Imported Name", "{shown}");
    let resolved = client.call("conflicts_resolve", json!({ "record_id": PROFILE, "choice": "imported" }));
    let resolved = done("conflicts_resolve", &resolved);
    assert_eq!(resolved["unresolved_conflicts"], 0, "{resolved}");
    done("import", &client.call("import", json!({ "path": package })));
    let stored = record.record(PROFILE).unwrap();
    assert_eq!(stored["data"]["name"], "Imported Name", "{stored}");
    assert_eq!(stored["current_revision"], revision + 2, "{stored}");
}

/// A provider export from a full path on the computer.
fn whoop_import(client: &mut Client, record: &dyn Record) {
    let path = repository().join("tests/fixtures/exports/whoop").display().to_string();
    let before = record.records(None).len();
    let preview = done("preview", &client.preview("import", json!({ "path": path })));
    assert_eq!(preview["write_confirmed"], false, "{preview}");
    let new = preview["new_records"].as_array().unwrap().len();
    assert!(new > 0, "{preview}");
    assert_eq!(record.records(None).len(), before, "a preview imports nothing");
    let imported = done("import", &client.call("import", json!({ "path": path })));
    assert_eq!(imported["new_record_count"], new, "{imported}");
    assert_eq!(record.records(None).len(), before + new);
}

/// The saving tools every home runs: log, link, grade, correct, and delete.
fn saves(client: &mut Client, record: &dyn Record, home: Home) {
    // log: a preview saves nothing, and the save names the app as its agent.
    let reports = ids(&record.records(Some("athlete_report")));
    let entry = json!({ "entry": "sore quads 4/5" });
    let preview = done("preview", &client.preview("log", entry.clone()));
    assert_eq!(preview["records"][0]["record_type"], "athlete_report", "{preview}");
    assert_eq!(ids(&record.records(Some("athlete_report"))), reports, "a preview saves nothing");
    let logged = done("log", &client.call("log", entry));
    let new = added(record, "athlete_report", &reports);
    assert_eq!(new.len(), 1, "{logged}");
    let report = new[0].clone();
    assert_eq!(logged["records"][0]["record_id"], report, "{logged}");
    let stored = record.record(&report).unwrap();
    assert_eq!(stored["data"]["report_type"], "soreness", "{stored}");
    let changed_by = &record.history(&report)[0]["changed_by"];
    assert_eq!(changed_by["agent"], APP, "{changed_by}");
    assert_eq!(changed_by["agent_version"], APP_VERSION, "{changed_by}");

    // link: to another workout when the record has one.
    let result = record.record(RESULT).unwrap();
    let revision = result["current_revision"].as_u64().unwrap();
    let session = ids(&record.records(Some("workout_session")))
        .into_iter()
        .find(|id| id != WORKOUT)
        .unwrap_or_else(|| WORKOUT.to_string());
    let inputs = json!({ "result_id": RESULT, "session_id": session, "revision": revision });
    let preview = done("preview", &client.preview("link", inputs.clone()));
    assert_eq!(preview["new_workout_session_id"], session, "{preview}");
    assert_eq!(record.record(RESULT).unwrap()["current_revision"], revision, "a preview saves nothing");
    done("link", &client.call("link", inputs));
    let linked = record.record(RESULT).unwrap();
    assert_eq!(linked["current_revision"], revision + 1, "{linked}");
    assert_eq!(linked["data"]["workout_session_id"], session, "{linked}");

    // grade: the demo prediction against the demo result.
    let grades = ids(&record.records(Some("prediction_grade")));
    let inputs = json!({ "prediction_id": PREDICTION, "result": RESULT });
    done("preview", &client.preview("grade", inputs.clone()));
    assert_eq!(ids(&record.records(Some("prediction_grade"))), grades, "a preview saves nothing");
    done("grade", &client.call("grade", inputs));
    let new = added(record, "prediction_grade", &grades);
    assert_eq!(new.len(), 1, "one new grade");
    // A grade names the link between the prediction and the result it was graded on.
    let grade = record.record(&new[0]).unwrap();
    let link = record.record(grade["data"]["prediction_result_link"]["record_id"].as_str().unwrap()).unwrap();
    assert_eq!(link["data"]["prediction"]["record_id"], PREDICTION, "{link}");
    assert_eq!(link["data"]["benchmark_result"]["record_id"], RESULT, "{link}");

    // correct: the workout's activity.
    let workout = record.record(WORKOUT).unwrap();
    let revision = workout["current_revision"].as_u64().unwrap();
    let mut data = workout["data"].clone();
    data["activity_type"] = json!("Rowing");
    let inputs = json!({ "record_id": WORKOUT, "revision": revision, "data": data });
    let preview = done("preview", &client.preview("correct", inputs.clone()));
    assert_eq!(preview["after"]["activity_type"], "Rowing", "{preview}");
    assert_eq!(record.record(WORKOUT).unwrap()["current_revision"], revision, "a preview saves nothing");
    done("correct", &client.call("correct", inputs.clone()));
    let corrected = record.record(WORKOUT).unwrap();
    assert_eq!(corrected["current_revision"], revision + 1, "{corrected}");
    assert_eq!(corrected["data"]["activity_type"], "Rowing", "{corrected}");
    let again = client.call("correct", inputs);
    if home == Home::HostCopy {
        // On the copy on a host, the same save with the same inputs soon after
        // is a retry after a lost reply, and saves nothing twice (D389).
        assert_eq!(again["isError"], false, "{again}");
        assert!(text(&again).contains("so nothing new was saved"), "{again}");
        assert!(again["structuredContent"]["repeat"]["first_saved_at"].is_string(), "{again}");
    } else {
        // Elsewhere the old revision is stale now.
        assert_eq!(again["isError"], true, "{again}");
    }
    assert_eq!(record.record(WORKOUT).unwrap()["current_revision"], revision + 1);

    // delete: the report logged above.
    let inputs = json!({ "record_id": report, "revision": 1 });
    let preview = done("preview", &client.preview("delete", inputs.clone()));
    assert_eq!(preview["record_type"], "athlete_report", "{preview}");
    assert_eq!(record.record(&report).unwrap()["is_deleted"], false, "a preview saves nothing");
    let deleted = done("delete", &client.call("delete", inputs));
    assert_eq!(deleted["deleted_record_id"], report, "{deleted}");
    assert_eq!(record.record(&report).unwrap()["is_deleted"], true);
}

/// A calculation skill on the demo workout's power recording.
fn apply(client: &mut Client, record: &dyn Record) {
    let results = ids(&record.records(Some("calculation_result")));
    // The connector adds `--save` itself, so `apply` offers no `save` input.
    // The preview shows the calculation and the record the save would write.
    let inputs = json!({ "calculation": "best-efforts", "record": WORKOUT });
    let preview = done("preview", &client.preview("apply", inputs.clone()));
    assert_eq!(preview["result"]["result"]["efforts"][0]["recording_id"], RECORDING, "{preview}");
    assert_eq!(preview["would_save"]["record_type"], "calculation_result", "{preview}");
    assert_eq!(preview["write_confirmed"], false, "{preview}");
    assert_eq!(ids(&record.records(Some("calculation_result"))), results, "a preview saves nothing");
    done("apply", &client.call("apply", inputs));
    let new = added(record, "calculation_result", &results);
    assert_eq!(new.len(), 1, "one calculation result");
}

/// Erasing needs the record ID typed in a form.
fn erase(client: &mut Client, record: &dyn Record) {
    let inputs = json!({ "record_id": GOAL, "revision": 1 });
    let preview = done("preview", &client.preview("erase", inputs.clone()));
    assert_eq!(preview["root_record_id"], GOAL, "{preview}");
    client.types(None);
    let declined = client.call("erase", inputs.clone());
    assert!(text(&declined).contains("did not confirm"), "{declined}");
    client.types(Some("not the id"));
    let wrong = client.call("erase", inputs.clone());
    assert!(text(&wrong).contains("did not match"), "{wrong}");
    assert!(record.record(GOAL).is_some(), "nothing was erased");
    client.types(Some(GOAL));
    let erased = done("erase", &client.call("erase", inputs));
    assert_eq!(erased["erased_record_ids"], json!([GOAL]), "{erased}");
    assert!(record.record(GOAL).is_none(), "the goal is gone");
    let asked = client.asked();
    assert_eq!(asked.len(), 3, "a form each time: {asked:?}");
    assert!(asked.iter().all(|form| form["mode"] == "form" && form["message"].as_str().unwrap().contains(GOAL)));
    client.types(None);
}

/// A complete package in a new folder, named by its full path.
fn export(client: &mut Client, record: &dyn Record, home: Home, computer: Option<&Computer>) {
    let directory = computer.unwrap().folder.path.join("exported");
    let named = json!({ "directory": directory.display().to_string() });
    if home == Home::Linked {
        let refused = client.call("export", named);
        assert_eq!(refused["isError"], true, "a hosted call names no folder: {refused}");
        assert!(!directory.exists());
        return;
    }
    let exported = done("export", &client.call("export", named));
    assert_eq!(exported["database_id"], record.database_id(), "{exported}");
    let files = exported["manifest"]["files"].as_array().unwrap();
    assert!(files.iter().any(|file| file["file"] == "athlete.ath.json"), "{exported}");
    for file in files {
        assert!(directory.join(file["file"].as_str().unwrap()).is_file(), "{file}");
    }
}

/// `migrate` on a record that is current asks for the database ID, then
/// changes nothing.
fn migrate_current(client: &mut Client, record: &dyn Record) {
    let database = record.database_id();
    client.types(Some(&database));
    let migrated = done("migrate", &client.call("migrate", json!({})));
    assert!(migrated["output"].as_str().unwrap().contains("no migration is required"), "{migrated}");
    client.types(None);
    client.asked();
}

/// `repair` fixes a typed row whose value no longer matches its saved revision.
fn repair(client: &mut Client, record: &dyn Record) {
    let file = record.file().unwrap();
    let damage = rusqlite::Connection::open(&file).unwrap();
    damage
        .execute(
            "UPDATE point_measurements SET standard_value = standard_value + 1 WHERE record_id = ?1",
            [POINT_MEASUREMENT],
        )
        .unwrap();
    drop(damage);
    // A record that fails its check ends the command with status 1, and the
    // tool still returns the whole result.
    let check = client.call("check", json!({ "validate_export": false }));
    assert_eq!(check["isError"], true, "{check}");
    assert_eq!(check["structuredContent"]["valid"], false, "{check}");
    assert_eq!(check["structuredContent"]["issues"][0]["record_id"], POINT_MEASUREMENT, "{check}");
    let preview = done("preview", &client.preview("repair", json!({})));
    assert_eq!(preview["repair_candidates"], 1, "{preview}");
    let repaired = done("repair", &client.call("repair", json!({})));
    assert_eq!(repaired["repaired_record_count"], 1, "{repaired}");
    let check = done("check", &client.call("check", json!({})));
    assert_eq!(check["valid"], true, "{check}");
}

/// The tools that need the athlete's computer, on a record that is on one.
fn computer_only(client: &mut Client, record: &dyn Record, computer: &Computer) {
    let skill = computer.training().join(".agents/skills/athletic-standard/SKILL.md");
    let installed = done("skill_install", &client.call("skill_install", json!({})));
    assert!(installed["skill_installed"].as_array().unwrap().len() > 1, "{installed}");
    assert!(skill.is_file(), "{}", skill.display());
    let skills = done("skill", &client.call("skill", json!({})));
    assert_eq!(tool_skill(&skills)["state"], "installed", "{skills}");

    refused("update", &client.call("update", json!({})), "was not installed globally");
    let profile = record.record(PROFILE).unwrap();
    refused("init", &client.call("init", json!({ "name": "Invented Athlete" })), "already exists");
    assert_eq!(record.record(PROFILE).unwrap(), profile, "the record was not replaced");

    // No provider is connected, so nothing reaches one.
    refused("sync_on", &client.call("sync_on", json!({ "provider": "whoop" })), "is not connected");
    assert_eq!(computer.scheduled(), 0, "nothing was scheduled");
    let pull = client.call("pull", json!({ "provider": "whoop" }));
    assert_eq!(pull["isError"], true, "{pull}");
    assert_eq!(pull["structuredContent"]["providers"][0]["requests"], 0, "{pull}");
    let off = done("sync_off", &client.call("sync_off", json!({ "provider": "whoop" })));
    assert_eq!(off, json!({ "provider": "whoop", "removed": [] }));
    let disconnected = done("disconnect", &client.call("disconnect", json!({ "provider": "whoop" })));
    assert_eq!(disconnected["cancelled_at_provider"], "not_connected", "{disconnected}");

    // No host is connected.
    for (tool, inputs) in [
        ("host_sync", json!({})),
        ("host_resolve", json!({ "record_id": PROFILE, "keep": "mine" })),
        ("host_disconnect", json!({})),
    ] {
        refused(tool, &client.call(tool, inputs), "is not connected to a host");
    }
}

/// The steps only the athlete takes, on a page on this computer: each tool
/// asks for its page, and a declined link saves nothing.
fn pages(client: &mut Client, computer: &Computer) {
    client.types_on_page(None);
    for (tool, inputs) in [
        ("connect_garmin", json!({})),
        ("connect_polar", json!({ "client_id": "invented-client" })),
        ("connect_whoop", json!({ "client_id": "invented-client" })),
        ("connect_withings", json!({ "client_id": "invented-client" })),
        ("connect_ultrahuman", json!({ "client_id": "invented-client" })),
        ("connect_google", json!({ "client_id": "invented-client" })),
    ] {
        let result = client.call(tool, inputs);
        let asked = client.asked();
        // Every page is on this computer, and the chat app is only asked to open it.
        for page in &asked {
            assert_eq!(page["mode"], "url", "{tool}: {asked:?}");
            assert!(page["url"].as_str().unwrap().starts_with("http://127.0.0.1:"), "{tool}: {asked:?}");
        }
        if cfg!(windows) {
            // With no password store, a command may stop before its page.
            assert_eq!(result["isError"], true, "{tool}: {result}");
        } else {
            refused(tool, &result, "did not open the page, so nothing was saved");
            assert_eq!(asked.len(), 1, "{tool}: {asked:?}");
        }
    }
    assert!(computer.saved().is_empty(), "no secret was saved: {:?}", computer.saved());
    if computer.key_in_environment {
        // There is no password store to save a key in.
        let refused = client.call("key_set", json!({ "gateway": "openrouter" }));
        assert_eq!(refused["isError"], true, "{refused}");
        client.asked();
    }
    // The host is a closed port on this computer.
    let file = computer.training().join("from-host.ath.sqlite");
    let inputs = json!({ "url": NOWHERE, "client_id": "invented-app", "to": file.display().to_string() });
    refused("host_connect", &client.call("host_connect", inputs), "Could not read the host's sign-in metadata");
    assert!(!file.exists(), "no record was made");
    refused("host_sign_in", &client.call("host_sign_in", json!({})), "is not connected to a host");
    let kit = client.call("host_test_kit", json!({ "url": NOWHERE, "client_id": "invented-app" }));
    refused("host_test_kit", &kit, "Could not read the host's sign-in metadata");
}
