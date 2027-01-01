//! The hosted MCP connector end to end (spec section 18): sign-in and 401
//! answers, the approval page, both record homes, and the directory step.
//! Chat apps call `/mcp` over real HTTP. A linked computer runs the root
//! crate's `link::answer` on a copy of the demo record in a private folder. Each
//! test checks what was stored, not only the replies.

mod support;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ath_host::api::{ErasureStopped, ListedErasure, Wrote};
use ath_host::config::{ConnectorConfig, DataService, Operator};
use ath_host::connector::links::Timing;
use ath_host::directory::NotedRecord;
use athleticstandard::mcp::handler::ToolCall;
use athleticstandard::mcp::link::{self, ComputerMessage, HostMessage, PROTOCOL};
use athleticstandard::mcp::settings::Access;
use athleticstandard::model::RecordType;
use athleticstandard::store::read::ListOptions;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use support::*;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

// ---- The host and its sign-in provider -----------------------------------------------

struct Connected {
    host: Host,
    provider: ConnectorProvider,
    /// Tells the host to stop, as SIGTERM does.
    stop: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    /// `serve_until`, which returns once the host has stopped.
    served: Mutex<Option<tokio::task::JoinHandle<std::io::Result<()>>>>,
}

/// A host in directory mode with the connector, whose public address is the
/// address it listens on.
fn connector_host() -> Connected {
    connector_host_with(|_| {})
}

/// A connector host with settings that `change` changes first.
fn connector_host_with(change: impl FnOnce(&mut ath_host::config::Config)) -> Connected {
    let provider = connector_provider();
    let data = temporary("ath-host-connector-");
    let listener = runtime().block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let address = listener.local_addr().unwrap();
    let mut config = config(&data, Mode::Directory, &format!("{}/jwks", provider.issuer));
    config.public_url = format!("http://{address}");
    config.sign_in.issuer = provider.issuer.clone();
    // The host API accepts only these apps; the connector accepts any.
    config.sign_in.allowed_clients = vec![ATHLETE_APP.into(), COMPUTER_APP.into()];
    config.operator = Some(Operator {
        name: "The test operator".into(),
        contact: "operator@example.org".into(),
        services: vec![DataService { name: "This test machine".into(), purpose: "stores the records".into() }],
    });
    config.connector = Some(ConnectorConfig {
        pages_client_id: PAGES_APP.into(),
        pages_client_secret_env: None,
        computer_client_id: Some(COMPUTER_APP.into()),
        scopes: ConnectorConfig::default_scopes(),
        test_photo_server: None,
    });
    change(&mut config);
    let state = runtime().block_on(ath_host::start(config)).unwrap();
    // The host serves as `ath-host serve` does, and stops when told.
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let served = runtime().spawn(ath_host::serve_until(listener, state.clone(), async move {
        let _ = stopped.await;
    }));
    Connected {
        host: Host { url: format!("http://{address}"), state },
        provider,
        stop: Mutex::new(Some(stop)),
        served: Mutex::new(Some(served)),
    }
}

impl Connected {
    /// Tell the host to stop, as SIGTERM does for `ath-host serve`.
    fn stop_host(&self) {
        let _ = self.stop.lock().unwrap().take().unwrap().send(());
    }

    /// Wait until the host has stopped.
    fn wait_stopped(&self, limit: Duration) {
        let served = self.served.lock().unwrap().take().unwrap();
        let done = runtime().block_on(async { tokio::time::timeout(limit, served).await });
        done.expect("the host stopped in time").unwrap().unwrap();
    }

    /// A chat app's token: its audience is the `/mcp` address.
    fn chat_token(&self, subject: &str, client: &str) -> String {
        token_with(json!({
            "iss": self.provider.issuer, "sub": subject, "aud": format!("{}/mcp", self.host.url),
            "client_id": client, "name": subject, "exp": far_future(),
        }))
    }

    /// A token for the host API, as `ath host connect` and `ath mcp link` get one.
    fn api_token(&self, subject: &str, client: &str) -> String {
        token_with(json!({
            "iss": self.provider.issuer, "sub": subject, "aud": AUDIENCE, "azp": client,
            "name": subject, "exp": far_future(),
        }))
    }

    fn principal(&self, subject: &str) -> String {
        let directory = &self.host.state.directory;
        runtime().block_on(directory.principal(&self.provider.issuer, subject, None)).unwrap().principal_id
    }

    /// A copy of the demo record on this host, as `ath host connect` makes one.
    fn host_copy(&self, subject: &str) -> String {
        let owner = self.api_token(subject, ATHLETE_APP);
        let created = call("POST", &format!("{}/v1/athletes", self.host.url), &owner, Some(json!({})), None);
        assert_eq!(created.status, 201, "{}", created.json);
        let id = created.json["athlete_id"].as_str().unwrap().to_string();
        let url = format!("{}/v1/athletes/{id}/package", self.host.url);
        let restored = send_bytes("PUT", &url, &owner, &demo_package_zip());
        assert_eq!(restored.status, 200, "{}", restored.json);
        id
    }

    /// The athlete ID of the one copy on this host that `subject` owns.
    fn copy_of(&self, subject: &str) -> String {
        let principal = self.principal(subject);
        let owned = runtime().block_on(self.host.state.directory.athletes_owned_by(&principal)).unwrap();
        assert_eq!(owned.len(), 1, "{owned:?}");
        owned[0].resource_id.clone()
    }

    /// The records of one type in the copy on this host.
    fn copy_records(&self, id: &str, record_type: RecordType) -> Vec<athleticstandard::model::CurrentRecord> {
        let options = ListOptions { record_type: Some(record_type), include_deleted: false, limit: 1000 };
        runtime().block_on(self.host.state.storage.read(id, move |store| store.list_records(&options))).unwrap()
    }
}

/// A copy of the demo record in a private folder, for a linked computer.
fn demo_record() -> PathBuf {
    let folder = temporary("ath-host-computer-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    copy_folder(&demo_root(), &folder);
    folder.join("athlete.ath.sqlite")
}

fn database_id(record: &Path) -> String {
    let store = athleticstandard::store::Store::open(record, Default::default()).unwrap();
    store.metadata().database_id.clone()
}

fn local_records(record: &Path, record_type: RecordType) -> usize {
    let store = athleticstandard::store::Store::open(record, Default::default()).unwrap();
    let options = ListOptions { record_type: Some(record_type), include_deleted: false, limit: 1000 };
    store.list_records(&options).unwrap().len()
}

// ---- A chat app ---------------------------------------------------------------------------

/// One chat app talking to `/mcp`.
struct Chat {
    url: String,
    token: String,
    session: Option<String>,
    modern: bool,
    capabilities: Value,
    next: u64,
    /// The app's answer to a form or a link the host asks it to show.
    answer: Value,
    /// Every request to show a form or a link.
    asked: Vec<Value>,
}

impl Chat {
    /// An app on MCP 2025-11-25, which keeps a session.
    fn legacy(url: &str, token: String, capabilities: Value) -> Chat {
        Chat::legacy_named(url, token, capabilities, "Probe Chat")
    }

    /// An app on MCP 2025-11-25 that calls itself `title`.
    fn legacy_named(url: &str, token: String, capabilities: Value, title: &str) -> Chat {
        let mut chat = Chat::modern(url, token, capabilities);
        chat.modern = false;
        let greeting = chat.post(
            json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
                "protocolVersion": "2025-11-25", "capabilities": chat.capabilities.clone(),
                "clientInfo": { "name": "probe-chat", "title": title, "version": "1.2.3" } } }),
            Some(0),
        );
        assert_eq!(greeting["result"]["serverInfo"]["name"], "ath", "{greeting}");
        assert!(chat.session.is_some(), "a session starts");
        chat.post(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), None);
        chat
    }

    /// An app on MCP 2026-07-28, which sends who it is with every request.
    fn modern(url: &str, token: String, capabilities: Value) -> Chat {
        Chat {
            url: url.to_string(),
            token,
            session: None,
            modern: true,
            capabilities,
            next: 1,
            answer: json!({ "action": "decline" }),
            asked: Vec::new(),
        }
    }

    /// Send one message and return the reply to `id`. A request the host sends
    /// meanwhile is answered with `self.answer`.
    fn post(&mut self, message: Value, id: Option<u64>) -> Value {
        let mut request = ureq::post(&format!("{}/mcp", self.url))
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Accept", "application/json, text/event-stream")
            .set("Content-Type", "application/json");
        if let Some(session) = &self.session {
            request = request.set("Mcp-Session-Id", session).set("MCP-Protocol-Version", "2025-11-25");
        }
        if self.modern {
            request = request.set("MCP-Protocol-Version", "2026-07-28");
            if let Some(method) = message["method"].as_str() {
                request = request.set("Mcp-Method", method);
            }
            if message["method"] == "tools/call" {
                request = request.set("Mcp-Name", message["params"]["name"].as_str().unwrap());
            }
            if message["method"] == "resources/read" {
                request = request.set("Mcp-Name", message["params"]["uri"].as_str().unwrap());
            }
        }
        let response = match request.send_string(&message.to_string()) {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(error) => panic!("the request failed: {error}"),
        };
        let status = response.status();
        if let Some(session) = response.header("mcp-session-id") {
            self.session = Some(session.to_string());
        }
        let Some(id) = id else { return json!({ "status": status }) };
        let media = response.header("content-type").unwrap_or_default().to_string();
        if media.starts_with("application/json") {
            return response.into_json().unwrap();
        }
        for line in BufReader::new(response.into_reader()).lines() {
            let line = line.unwrap();
            let Some(data) = line.strip_prefix("data:").map(str::trim).filter(|data| !data.is_empty()) else {
                continue;
            };
            let message: Value = serde_json::from_str(data).unwrap();
            if message["method"] == "elicitation/create" {
                self.asked.push(message["params"].clone());
                let reply = json!({ "jsonrpc": "2.0", "id": message["id"].clone(), "result": self.answer.clone() });
                self.post(reply, None);
                continue;
            }
            if message["id"] == json!(id) {
                return message;
            }
        }
        panic!("the event stream ended without the reply (status {status})")
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        let mut params = params;
        if self.modern {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": self.capabilities.clone(),
                "io.modelcontextprotocol/clientInfo": { "name": "probe-chat", "title": "Probe Chat", "version": "1.2.3" }
            });
        }
        self.post(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }), Some(id))
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let reply = self.request("tools/call", json!({ "name": name, "arguments": arguments }));
        assert!(reply.get("error").is_none(), "{name}: {reply}");
        reply["result"].clone()
    }

    fn preview(&mut self, tool: &str, inputs: Value) -> Value {
        self.call("preview", json!({ "tool": tool, "inputs": inputs }))
    }

    fn names(&mut self) -> Vec<String> {
        let listed = self.request("tools/list", json!({}));
        listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect()
    }
}

fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap_or_default().to_string()
}

/// The approval link in a result.
fn approval_link(result: &Value) -> String {
    text(result)
        .split_whitespace()
        .find(|word| word.contains("/account/approve?request="))
        .unwrap_or_else(|| panic!("no approval link in {result}"))
        .to_string()
}

// ---- A browser on the host's pages -----------------------------------------------------------

/// A browser that keeps cookies and signs in as `subject` at the provider.
struct Browser {
    agent: ureq::Agent,
    cookies: HashMap<String, String>,
    subject: String,
    /// The `Referrer-Policy` of the last page shown, which decides the `Origin`
    /// a browser sends with that page's forms.
    referrer_policy: Option<String>,
}

struct PageReply {
    status: u16,
    location: Option<String>,
    headers: HashMap<String, String>,
    body: String,
}

impl Browser {
    fn new(subject: &str) -> Browser {
        Browser {
            agent: ureq::AgentBuilder::new().redirects(0).build(),
            cookies: HashMap::new(),
            subject: subject.into(),
            referrer_policy: None,
        }
    }

    fn cookie_header(&self) -> String {
        self.cookies.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; ")
    }

    fn keep(&mut self, response: ureq::Response) -> PageReply {
        for set in response.all("set-cookie") {
            let pair = set.split(';').next().unwrap_or_default();
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            assert!(set.contains("Secure") && set.contains("HttpOnly") && set.contains("SameSite"), "{set}");
            if value.is_empty() || set.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_string(), value.to_string());
            }
        }
        let headers: HashMap<String, String> = response
            .headers_names()
            .into_iter()
            .filter_map(|name| response.header(&name).map(|v| (name, v.to_string())))
            .collect();
        if headers.get("content-type").is_some_and(|media| media.starts_with("text/html")) {
            self.referrer_policy = headers.get("referrer-policy").cloned();
        }
        PageReply {
            status: response.status(),
            location: response.header("location").map(str::to_string),
            headers,
            body: response.into_string().unwrap_or_default(),
        }
    }

    fn get(&mut self, url: &str) -> PageReply {
        let request = self.agent.get(url).set("Cookie", &self.cookie_header());
        let response = match request.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(error) => panic!("{url}: {error}"),
        };
        self.keep(response)
    }

    /// Download a file, and give its status, its media type, and its bytes.
    fn download(&mut self, url: &str) -> (u16, String, Vec<u8>) {
        let request = self.agent.get(url).set("Cookie", &self.cookie_header());
        let response = match request.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(error) => panic!("{url}: {error}"),
        };
        let status = response.status();
        let media = response.header("content-type").unwrap_or_default().to_string();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).unwrap();
        (status, media, bytes)
    }

    /// Send a form as a browser does. Under the Fetch standard, a form on a page
    /// whose referrer policy is `no-referrer` is sent with `Origin: null`.
    fn post(&mut self, url: &str, fields: &[(&str, &str)]) -> PageReply {
        let origin = match self.referrer_policy.as_deref() {
            Some("no-referrer") => "null".to_string(),
            _ => url.split('/').take(3).collect::<Vec<_>>().join("/"),
        };
        self.post_from(url, fields, &origin)
    }

    /// Send a form with this `Origin`.
    fn post_from(&mut self, url: &str, fields: &[(&str, &str)], origin: &str) -> PageReply {
        let request = self.agent.post(url).set("Cookie", &self.cookie_header()).set("Origin", origin);
        let response = match request.send_form(fields) {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(error) => panic!("{url}: {error}"),
        };
        self.keep(response)
    }

    /// Open a page and follow every redirect, through the sign-in provider.
    fn open(&mut self, url: &str) -> PageReply {
        let mut url = url.to_string();
        for _ in 0..10 {
            let reply = self.get(&url);
            let Some(location) = reply.location.clone() else { return reply };
            let base = url.split('/').take(3).collect::<Vec<_>>().join("/");
            url = if location.starts_with('/') { format!("{base}{location}") } else { location };
            if url.contains("/authorize?") {
                url = format!("{url}&login_hint={}", self.subject);
            }
        }
        panic!("too many redirects")
    }
}

/// A value of a field in a page's form.
fn field(page: &str, name: &str) -> String {
    let marker = format!("name=\"{name}\" value=\"");
    let start = page.find(&marker).unwrap_or_else(|| panic!("no {name} in the page")) + marker.len();
    page[start..start + page[start..].find('"').unwrap()].to_string()
}

/// Approve a chat app on the approval page as `subject`, with these choices.
fn approve(link: &str, subject: &str, choices: &[(&str, &str)]) -> String {
    let mut browser = Browser::new(subject);
    let page = browser.open(link);
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("What you agree to") && page.body.contains("The test operator"), "{}", page.body);
    let csrf = field(&page.body, "csrf");
    let request = field(&page.body, "request");
    let record = field(&page.body, "record");
    let mut fields = vec![("csrf", csrf.as_str()), ("request", request.as_str()), ("consent", "yes")];
    if !choices.iter().any(|(name, _)| *name == "record") {
        fields.push(("record", record.as_str()));
    }
    fields.extend_from_slice(choices);
    let base = link.split('/').take(3).collect::<Vec<_>>().join("/");
    let done = browser.post(&format!("{base}/account/approve"), &fields);
    assert_eq!(done.status, 200, "{}", done.body);
    done.body
}

// ---- A linked computer ------------------------------------------------------------------------

/// A computer linked over the WebSocket, running `link::answer` as `ath mcp
/// link --run` does.
struct Computer {
    calls: Arc<AtomicUsize>,
    /// Set when a call arrived while another was still running.
    overlapped: Arc<AtomicBool>,
    /// Every message the host sent.
    seen: Arc<Mutex<Vec<String>>>,
    closed: Arc<Mutex<Option<(u16, String)>>>,
    /// How long the computer takes before it runs each call.
    delay: Arc<Mutex<Duration>>,
    /// Makes the computer stop reading without closing the connection, as a
    /// computer that went to sleep or lost its network does.
    freeze: Arc<tokio::sync::Notify>,
    task: tokio::task::JoinHandle<()>,
}

impl Computer {
    fn stop(self) {
        // Ending the reader ends the writer, and the link closes.
        self.task.abort();
        let _ = runtime().block_on(self.task);
        // Give the host a moment to see the link close.
        std::thread::sleep(Duration::from_millis(200));
    }

    /// Take this long before running each call from now on.
    fn slow_down(&self, delay: Duration) {
        *self.delay.lock().unwrap() = delay;
    }

    /// Stop reading, and answer nothing, without closing the connection.
    fn go_silent(&self) {
        self.freeze.notify_one();
    }

    fn closed(&self) -> Option<(u16, String)> {
        for _ in 0..50 {
            if let Some(closed) = self.closed.lock().unwrap().clone() {
                return Some(closed);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }
}

/// The HTTP status the host answers a link with this token: 101 when it
/// opens the WebSocket.
fn link_status(connected: &Connected, token: &str) -> u16 {
    let address = format!("{}/v1/links", connected.host.url.replace("http://", "ws://"));
    let token = token.to_string();
    runtime().block_on(async move {
        let mut request = address.into_client_request().unwrap();
        request.headers_mut().insert("Authorization", format!("Bearer {token}").parse().unwrap());
        match tokio_tungstenite::connect_async(request).await {
            Ok(_) => 101,
            Err(tokio_tungstenite::tungstenite::Error::Http(response)) => response.status().as_u16(),
            Err(error) => panic!("the link failed: {error}"),
        }
    })
}

/// Link a computer that sends no link identity, or the code and reason the
/// host closed the link with.
fn link_computer(
    connected: &Connected,
    subject: &str,
    record: &Path,
    limit: Access,
    protocol: u32,
) -> Result<Computer, (u16, String)> {
    let hello = ComputerMessage::Hello {
        protocol,
        ath_version: "3.3.0".into(),
        database_id: Some(database_id(record)),
        computer_id: None,
        new_link: false,
    };
    link_with(connected, subject, record, limit, hello)
}

/// Link the computer with the link identity `computer_id`, as `ath mcp link`
/// does when `new_link` is true, and as `ath mcp link --run` does when it is
/// false.
fn link_as(connected: &Connected, record: &Path, computer_id: &str, new_link: bool) -> Result<Computer, (u16, String)> {
    let hello = athleticstandard::mcp::relay::hello(&database_id(record), Some(computer_id), new_link);
    link_with(connected, "athlete-1", record, Access::Full, hello)
}

/// Link a computer that says `hello`.
fn link_with(
    connected: &Connected,
    subject: &str,
    record: &Path,
    limit: Access,
    hello: ComputerMessage,
) -> Result<Computer, (u16, String)> {
    let address = format!("{}/v1/links", connected.host.url.replace("http://", "ws://"));
    let token = connected.api_token(subject, COMPUTER_APP);
    let record = record.to_path_buf();
    runtime().block_on(async move {
        let mut request = address.into_client_request().unwrap();
        request.headers_mut().insert("Authorization", format!("Bearer {token}").parse().unwrap());
        // As `ath mcp link` reads them: a call with photos can be about 34 MB.
        let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_frame_size(Some(48 << 20))
            .max_message_size(Some(48 << 20));
        let (mut socket, _) = tokio_tungstenite::connect_async_with_config(request, Some(config), false).await.unwrap();
        socket.send(Message::Text(serde_json::to_string(&hello).unwrap().into())).await.unwrap();
        match socket.next().await {
            Some(Ok(Message::Text(text))) => {
                let welcome: HostMessage = serde_json::from_str(&text).unwrap();
                assert!(matches!(welcome, HostMessage::Welcome { protocol: PROTOCOL, .. }), "{welcome:?}");
            }
            Some(Ok(Message::Close(Some(frame)))) => return Err((u16::from(frame.code), frame.reason.to_string())),
            other => panic!("the host answered {other:?}"),
        }
        let calls = Arc::new(AtomicUsize::new(0));
        let overlapped = Arc::new(AtomicBool::new(false));
        let closed = Arc::new(Mutex::new(None));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (counted, overlap, close, kept) = (calls.clone(), overlapped.clone(), closed.clone(), seen.clone());
        // Each call runs in its own task, as a computer could, so a second call
        // the host sent while one was running would be seen.
        let running = Arc::new(AtomicUsize::new(0));
        let delay = Arc::new(Mutex::new(Duration::ZERO));
        let freeze = Arc::new(tokio::sync::Notify::new());
        let (waits, frozen) = (delay.clone(), freeze.clone());
        let (mut sink, mut stream) = socket.split();
        let (answers, mut outgoing) = tokio::sync::mpsc::unbounded_channel::<ComputerMessage>();
        let writer = tokio::spawn(async move {
            while let Some(answer) = outgoing.recv().await {
                if sink.send(Message::Text(serde_json::to_string(&answer).unwrap().into())).await.is_err() {
                    break;
                }
            }
        });
        let task = tokio::spawn(async move {
            let env = BTreeMap::new();
            loop {
                let next = tokio::select! {
                    next = stream.next() => next,
                    _ = frozen.notified() => {
                        // Hold the connection open and read nothing more.
                        std::future::pending::<()>().await;
                        None
                    }
                };
                let Some(Ok(message)) = next else { break };
                let message = match message {
                    Message::Text(text) => {
                        kept.lock().unwrap().push(text.to_string());
                        serde_json::from_str::<HostMessage>(&text).unwrap()
                    }
                    Message::Close(frame) => {
                        *close.lock().unwrap() = frame.map(|frame| (u16::from(frame.code), frame.reason.to_string()));
                        break;
                    }
                    _ => continue,
                };
                let call = matches!(message, HostMessage::Call { .. });
                if call {
                    counted.fetch_add(1, Ordering::SeqCst);
                    if running.fetch_add(1, Ordering::SeqCst) > 0 {
                        overlap.store(true, Ordering::SeqCst);
                    }
                }
                let (record, env, limit) = (record.clone(), env.clone(), limit.clone());
                let (answers, running) = (answers.clone(), running.clone());
                let delay = *waits.lock().unwrap();
                tokio::spawn(async move {
                    if call {
                        tokio::time::sleep(delay).await;
                    }
                    let answer = tokio::task::spawn_blocking(move || link::answer(message, &record, &env, &limit))
                        .await
                        .unwrap();
                    if call {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        running.fetch_sub(1, Ordering::SeqCst);
                    }
                    if let Some(answer) = answer {
                        let _ = answers.send(answer);
                    }
                });
            }
            writer.abort();
        });
        Ok(Computer { calls, overlapped, closed, seen, delay, freeze, task })
    })
}

/// Wait until `check` holds, for at most 10 seconds.
fn wait_until(what: &str, check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !check() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A host copy, a linked computer with the same record, and a chat app the
/// athlete approved with full access, on a host whose links keep `timing`.
fn linked_and_approved(timing: Timing) -> (Connected, PathBuf, Computer, Chat) {
    let connected = connector_host();
    connected.host.state.connector.links.set_timing(timing);
    connected.host_copy("athlete-1");
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    (connected, record, computer, chat)
}

/// Make one call from another chat connection of the same app, on its own thread.
fn call_beside(connected: &Connected, chat: &Chat, tool: &str, inputs: Value) -> std::thread::JoinHandle<Value> {
    let (host, token, tool) = (connected.host.url.clone(), chat.token.clone(), tool.to_string());
    std::thread::spawn(move || Chat::modern(&host, token, json!({})).call(&tool, inputs))
}

// ---- Sign-in ---------------------------------------------------------------------------------

#[test]
fn chat_apps_find_the_sign_in_and_need_a_token_for_the_mcp_address() {
    let connected = connector_host();
    let base = &connected.host.url;
    let metadata: Value =
        ureq::get(&format!("{base}/.well-known/oauth-protected-resource/mcp")).call().unwrap().into_json().unwrap();
    assert_eq!(metadata["resource"], format!("{base}/mcp"));
    assert_eq!(metadata["authorization_servers"], json!([connected.provider.issuer]));
    assert!(metadata["scopes_supported"].as_array().unwrap().contains(&json!("offline_access")));

    let post = |token: Option<&str>| {
        let mut request = ureq::post(&format!("{base}/mcp")).set("Accept", "application/json, text/event-stream");
        if let Some(token) = token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let greeting = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe-chat", "version": "1.2.3" } } });
        match request.send_json(greeting) {
            Ok(response) => (response.status(), response.header("www-authenticate").map(str::to_string)),
            Err(ureq::Error::Status(status, response)) => {
                (status, response.header("www-authenticate").map(str::to_string))
            }
            Err(error) => panic!("{error}"),
        }
    };
    let (status, challenge) = post(None);
    assert_eq!(status, 401);
    let challenge = challenge.unwrap();
    assert!(
        challenge.contains(&format!("resource_metadata=\"{base}/.well-known/oauth-protected-resource/mcp\""))
            && challenge.contains("scope=\"openid profile email offline_access\""),
        "{challenge}"
    );
    // A token for the host API cannot stand in for one for the connector.
    let api = connected.api_token("athlete-1", ATHLETE_APP);
    let (status, challenge) = post(Some(&api));
    assert_eq!(status, 401);
    assert!(challenge.unwrap().contains("invalid_token"));
    let expired = token_with(json!({
        "iss": connected.provider.issuer, "sub": "athlete-1", "aud": format!("{base}/mcp"),
        "client_id": "chat-app", "exp": 1_000_000,
    }));
    assert_eq!(post(Some(&expired)).0, 401);
    let other_issuer = token_with(json!({
        "iss": "https://elsewhere.example", "sub": "athlete-1", "aud": format!("{base}/mcp"),
        "client_id": "chat-app", "exp": far_future(),
    }));
    assert_eq!(post(Some(&other_issuer)).0, 401);
    // And a token for the connector cannot reach the host API.
    let chat = connected.chat_token("athlete-1", "chat-app");
    assert_eq!(call("GET", &format!("{base}/v1/me"), &chat, None, None).status, 401);

    // A chat app registers itself with the provider, and the connector accepts
    // its client ID although the host API does not.
    let registered: Value = ureq::post(&format!("{}/register", connected.provider.issuer))
        .send_json(json!({ "client_name": "Probe Chat", "redirect_uris": ["https://chat.example/callback"] }))
        .unwrap()
        .into_json()
        .unwrap();
    let client = registered["client_id"].as_str().unwrap();
    assert!(connected.provider.registered.lock().unwrap().contains(&client.to_string()));
    let token = connected.chat_token("athlete-1", client);
    assert_eq!(post(Some(&token)).0, 200);
    assert_eq!(
        call("GET", &format!("{base}/v1/me"), &connected.api_token("athlete-1", client), None, None).status,
        401
    );

    let capabilities = call("GET", &format!("{base}/v1/capabilities"), "", None, None);
    let connector = &capabilities.json["connector"];
    assert_eq!(connector["mcp"], format!("{base}/mcp"));
    assert_eq!(connector["links"], format!("{}/v1/links", base.replace("http://", "ws://")));
    assert_eq!(connector["account"], format!("{base}/account"));
    assert_eq!(connector["link_protocol"], json!(PROTOCOL));
    assert_eq!(connector["computer_client_id"], COMPUTER_APP);
}

/// When the host cannot read the provider's signing keys, a chat app's good
/// token is not called invalid: the host answers with its own error, so the app
/// keeps the token and does not ask the athlete to connect again.
#[test]
fn a_failure_to_read_the_signing_keys_is_the_host_s_error() {
    // Nothing listens on port 9 of this machine.
    let connected = connector_host_with(|config| config.sign_in.jwks_uri = Some("http://127.0.0.1:9/jwks".into()));
    let token = connected.chat_token("athlete-1", "chat-app");
    let greeting = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe-chat", "version": "1.2.3" } } });
    let request = ureq::post(&format!("{}/mcp", connected.host.url))
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {token}"));
    let (status, challenge) = match request.send_json(greeting) {
        Ok(response) => (response.status(), response.header("www-authenticate").map(str::to_string)),
        Err(ureq::Error::Status(status, response)) => (status, response.header("www-authenticate").map(str::to_string)),
        Err(error) => panic!("{error}"),
    };
    assert_eq!(status, 500, "{challenge:?}");
    assert!(!challenge.unwrap_or_default().contains("invalid_token"));
}

#[test]
fn check_sign_in_names_what_a_chat_app_would_refuse() {
    use ath_host::connector::check;
    let connected = connector_host();
    let config = &connected.host.state.config;
    let findings = check::check_sign_in(config);
    assert!(findings.iter().all(|finding| finding.ok), "{}", check::render(&findings));
    assert!(check::render(&findings).ends_with(CHECK_SIGN_IN_OK), "{}", check::render(&findings));
    let settings = json!({ "issuer": "https://other.example", "code_challenge_methods_supported": ["plain"] });
    let findings = check::review(config, "https://other.example/.well-known/openid-configuration", &settings);
    let problems: Vec<&str> =
        findings.iter().filter(|finding| !finding.ok).map(|finding| finding.text.as_str()).collect();
    for expected in [
        "names itself https://other.example",
        "authorization_endpoint",
        "token_endpoint",
        "S256",
        "authorization_response_iss_parameter_supported",
        "client_id_metadata_document_supported",
        "registration_endpoint",
    ] {
        assert!(problems.iter().any(|problem| problem.contains(expected)), "no problem names {expected}: {problems:?}");
    }
    assert!(check::render(&findings).contains("7 problems"), "{}", check::render(&findings));
}

/// The client ID of an invented WorkOS environment. WorkOS gives it as the
/// audience to every app registered by hand and to every service.
const ENVIRONMENT_CLIENT: &str = "client_01TESTENV";

/// A connector host set up as for WorkOS: `sign_in.audience` is the
/// environment's client ID, and the service may use the host API.
fn workos_host() -> Connected {
    connector_host_with(|config| {
        config.sign_in.audience = ENVIRONMENT_CLIENT.into();
        config.sign_in.allowed_clients.push(SERVICE_APP.into());
    })
}

/// A token from the connector's provider with this audience, naming its app in
/// `client_id`, as WorkOS does.
fn token_with_audience(connected: &Connected, audience: &str, subject: &str, client: &str) -> String {
    token_with(json!({
        "iss": connected.provider.issuer, "sub": subject, "aud": audience, "client_id": client,
        "name": subject, "exp": far_future(),
    }))
}

/// The status `/mcp` answers a first message with this token.
fn mcp_status(connected: &Connected, token: &str) -> u16 {
    let greeting = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe-chat", "version": "1.2.3" } } });
    let request = ureq::post(&format!("{}/mcp", connected.host.url))
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {token}"));
    match request.send_json(greeting) {
        Ok(response) => response.status(),
        Err(ureq::Error::Status(status, _)) => status,
        Err(error) => panic!("{error}"),
    }
}

/// With WorkOS, the host API takes a token whose audience is the environment's
/// client ID, as every app registered by hand gets, and a token for the host's
/// own address, as an app that registers itself gets. It refuses a token for
/// `/mcp` and any other audience. `/mcp` still takes only a token for `/mcp`.
#[test]
fn a_workos_host_api_takes_the_environment_client_id_and_its_own_address() {
    let connected = workos_host();
    let base = connected.host.url.clone();
    let me = |token: &str| call("GET", &format!("{base}/v1/me"), token, None, None);

    let hand_made = token_with_audience(&connected, ENVIRONMENT_CLIENT, "athlete-1", ATHLETE_APP);
    let answer = me(&hand_made);
    assert_eq!(answer.status, 200, "{}", answer.json);
    assert_eq!(answer.json["client_id"], ATHLETE_APP);
    let own_address = token_with_audience(&connected, &base, "athlete-1", ATHLETE_APP);
    assert_eq!(me(&own_address).status, 200);

    let mcp = token_with_audience(&connected, &format!("{base}/mcp"), "athlete-1", ATHLETE_APP);
    let refused = me(&mcp);
    assert_eq!(refused.status, 401);
    assert!(refused.json["error"]["message"].as_str().unwrap().contains("InvalidAudience"), "{}", refused.json);
    for other in ["client_01OTHERENV", AUDIENCE, "https://elsewhere.example"] {
        let token = token_with_audience(&connected, other, "athlete-1", ATHLETE_APP);
        assert_eq!(me(&token).status, 401, "a token for {other}");
    }

    // The audience names the whole WorkOS environment, so the app list keeps
    // the environment's other apps out.
    let other_app = token_with_audience(&connected, ENVIRONMENT_CLIENT, "athlete-1", "client_01OTHERAPP");
    let refused = me(&other_app);
    assert_eq!(refused.status, 401);
    assert_eq!(refused.json["error"]["message"], "This host does not accept tokens issued to this app");

    // A WorkOS service's token always has the environment's client ID as its
    // audience and its own client ID as its subject.
    let service = token_with_audience(&connected, ENVIRONMENT_CLIENT, SERVICE_APP, SERVICE_APP);
    assert_eq!(me(&service).json["client_id"], SERVICE_APP);
    let created = call("POST", &format!("{base}/v1/athletes"), &service, Some(json!({})), None);
    assert_eq!(created.status, 403, "signed in as the service: {}", created.json);
    assert_eq!(created.json["error"]["message"], "A service adds data to records; it never owns one");

    // A computer links with the host API's audience too.
    let computer = token_with_audience(&connected, ENVIRONMENT_CLIENT, "athlete-1", COMPUTER_APP);
    assert_eq!(link_status(&connected, &computer), 101);

    // `/mcp` refuses a host API token, and takes a token for `/mcp`.
    let chat_app = token_with_audience(&connected, ENVIRONMENT_CLIENT, "athlete-1", "chat-app");
    assert_eq!(mcp_status(&connected, &chat_app), 401);
    assert_eq!(mcp_status(&connected, &own_address), 401);
    assert_eq!(mcp_status(&connected, &connected.chat_token("athlete-1", "chat-app")), 200);
}

/// The host's own pages ask the provider for the host's own address, at
/// sign-in and at the token step, never for `sign_in.audience`. They take a
/// token for that address and one with the environment's client ID, as WorkOS
/// gives the pages' app, and refuse a token for `/mcp`.
#[test]
fn the_host_pages_ask_for_the_host_address_and_take_both_audiences() {
    let connected = workos_host();
    let base = connected.host.url.clone();
    let start = Browser::new("athlete-1").get(&format!("{base}/account/sign-in"));
    let location = url::Url::parse(start.location.as_deref().expect("a redirect to the provider")).unwrap();
    let resource = location.query_pairs().find(|(name, _)| name == "resource").map(|(_, value)| value.into_owned());
    assert_eq!(resource.as_deref(), Some(base.as_str()));

    let account = Browser::new("athlete-1").open(&format!("{base}/account"));
    assert_eq!(account.status, 200, "{}", account.body);
    assert!(account.body.contains("/account/export"), "{}", account.body);
    let asked: Vec<Asked> =
        connected.provider.asked.lock().unwrap().iter().filter(|asked| asked.client == PAGES_APP).cloned().collect();
    assert!(asked.iter().any(|asked| asked.step == "authorize") && asked.iter().any(|asked| asked.step == "token"));
    assert!(asked.iter().all(|asked| asked.resource.as_deref() == Some(base.as_str())), "{asked:?}");

    // WorkOS ignores the resource for an app registered by hand.
    *connected.provider.hand_made_audience.lock().unwrap() = Some(ENVIRONMENT_CLIENT.into());
    let account = Browser::new("athlete-2").open(&format!("{base}/account"));
    assert_eq!(account.status, 200, "{}", account.body);
    assert!(account.body.contains("/account/export"), "{}", account.body);

    *connected.provider.hand_made_audience.lock().unwrap() = Some(format!("{base}/mcp"));
    let token_steps = || {
        connected
            .provider
            .asked
            .lock()
            .unwrap()
            .iter()
            .filter(|asked| asked.client == PAGES_APP && asked.step == "token")
            .count()
    };
    let before = token_steps();
    let refused = Browser::new("athlete-3").open(&format!("{base}/account"));
    assert_eq!(refused.status, 502, "{}", refused.body);
    assert!(refused.body.contains("Sign-in did not finish"), "{}", refused.body);
    // The code exchange worked, and the host refused the token it got. Without
    // these checks, a failed exchange would also pass.
    assert!(refused.body.contains("The host could not check the sign-in."), "{}", refused.body);
    assert_eq!(token_steps(), before + 1, "the pages' code exchange reached the provider");
}

/// Settings for a connector host that never starts, for the checks that read
/// only the settings.
fn connector_settings(issuer: &str, audience: &str) -> ath_host::config::Config {
    let mut config = config(&temporary("ath-host-settings-"), Mode::Directory, "http://127.0.0.1:9/jwks");
    config.public_url = "https://records.example.org".into();
    config.sign_in.issuer = issuer.into();
    config.sign_in.audience = audience.into();
    config.operator = Some(Operator {
        name: "The test operator".into(),
        contact: "operator@example.org".into(),
        services: vec![DataService { name: "This test machine".into(), purpose: "stores the records".into() }],
    });
    config.connector = Some(ConnectorConfig {
        pages_client_id: PAGES_APP.into(),
        pages_client_secret_env: None,
        computer_client_id: Some(COMPUTER_APP.into()),
        scopes: ConnectorConfig::default_scopes(),
        test_photo_server: None,
    });
    config
}

/// Settings a provider publishes with every part a chat app needs.
fn complete_provider_settings(issuer: &str) -> Value {
    json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/oauth2/authorize"),
        "token_endpoint": format!("{issuer}/oauth2/token"),
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
        "client_id_metadata_document_supported": true,
        "registration_endpoint": format!("{issuer}/oauth2/register"),
        "token_endpoint_auth_methods_supported": ["none"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "scopes_supported": ["openid", "profile", "email", "offline_access"],
    })
}

/// On a WorkOS host whose audience is `public_url`, `ath-host check-sign-in`
/// advises the environment's client ID. The advice is not a problem, so the
/// report still ends with the line that the settings look right.
#[test]
fn check_sign_in_advises_the_environment_client_id_on_workos() {
    use ath_host::connector::check;
    let workos = "https://invented-team.authkit.app";
    let address = format!("{workos}/.well-known/oauth-authorization-server");
    let config = connector_settings(workos, "https://records.example.org/");
    let findings = check::review(&config, &address, &complete_provider_settings(workos));
    let advice: Vec<&check::Finding> = findings.iter().filter(|finding| finding.advice).collect();
    assert_eq!(advice.len(), 1, "{}", check::render(&findings));
    assert!(advice[0].ok);
    assert!(advice[0].text.contains("Set sign_in.audience to that client ID"), "{}", advice[0].text);
    assert!(advice[0].text.contains("allowed_clients"), "{}", advice[0].text);
    let report = check::render(&findings);
    assert!(report.contains("\nadvice   sign_in.audience is the host's public_url"), "{report}");
    assert!(report.ends_with(CHECK_SIGN_IN_OK), "{report}");

    let set_up = connector_settings(workos, ENVIRONMENT_CLIENT);
    let findings = check::review(&set_up, &address, &complete_provider_settings(workos));
    assert!(findings.iter().all(|finding| finding.ok && !finding.advice), "{}", check::render(&findings));

    let other = "https://sign-in.example.org";
    let elsewhere = connector_settings(other, "https://records.example.org");
    let findings = check::review(
        &elsewhere,
        &format!("{other}/.well-known/openid-configuration"),
        &complete_provider_settings(other),
    );
    assert!(findings.iter().all(|finding| finding.ok && !finding.advice), "{}", check::render(&findings));
}

/// `ath-host check-sign-in` reports a problem when the provider's settings
/// leave out the address where a sign-in starts, or the address that gives
/// the tokens, or name one that a sign-in cannot use. Plain `http` is taken
/// only on this machine, as for a test provider.
#[test]
fn check_sign_in_needs_both_sign_in_addresses() {
    use ath_host::connector::check;
    let other = "https://sign-in.example.org";
    let config = connector_settings(other, "https://records.example.org");
    let address = format!("{other}/.well-known/openid-configuration");
    let complete = complete_provider_settings(other);
    for field in ["authorization_endpoint", "token_endpoint"] {
        let wrong = [
            None,
            Some(json!("")),
            Some(json!("not an address")),
            Some(json!("/oauth2/token")),
            Some(json!(42)),
            Some(json!("ftp://sign-in.example.org/oauth2/token")),
            Some(json!("http://sign-in.example.org/oauth2/token")),
        ];
        for value in wrong {
            let mut settings = complete.clone();
            match &value {
                None => {
                    settings.as_object_mut().unwrap().remove(field);
                }
                Some(value) => settings[field] = value.clone(),
            }
            let findings = check::review(&config, &address, &settings);
            let problems: Vec<&check::Finding> = findings.iter().filter(|finding| !finding.ok).collect();
            let report = check::render(&findings);
            assert_eq!(problems.len(), 1, "{field} = {value:?}: {report}");
            assert!(problems[0].text.contains(field), "{field} = {value:?}: {report}");
            assert!(
                report.ends_with("1 problem: fix it before you add the connector to Claude or ChatGPT."),
                "{report}"
            );
        }
    }

    let findings = check::review(&config, &address, &complete);
    assert!(findings.iter().all(|finding| finding.ok), "{}", check::render(&findings));
    let report = check::render(&findings);
    assert!(report.ends_with(CHECK_SIGN_IN_OK), "{report}");
    for local in ["http://127.0.0.1:8080/oauth2/token", "http://localhost:8080/oauth2/token", "http://[::1]/token"] {
        let mut settings = complete.clone();
        settings["token_endpoint"] = json!(local);
        let findings = check::review(&config, &address, &settings);
        assert!(findings.iter().all(|finding| finding.ok), "{local}: {}", check::render(&findings));
    }
}

/// The last line of `ath-host check-sign-in` when nothing would be refused.
const CHECK_SIGN_IN_OK: &str =
    "The provider's settings look right for Claude and ChatGPT. A real sign-in from a chat app is the final test.";

/// A connector host refuses to start when `sign_in.audience` is the `/mcp`
/// address, because a chat app's token would then work on the host API.
#[test]
fn a_connector_host_refuses_the_mcp_address_as_its_audience() {
    use ath_host::connector::check_config;
    for audience in ["https://records.example.org/mcp", "https://records.example.org/mcp/"] {
        let error = check_config(&connector_settings("https://sign-in.example.org", audience)).unwrap_err();
        assert!(error.contains("sign_in.audience is the connector's address"), "{error}");
    }
    assert!(check_config(&connector_settings("https://sign-in.example.org", ENVIRONMENT_CLIENT)).is_ok());
    assert!(check_config(&connector_settings("https://sign-in.example.org", "https://records.example.org")).is_ok());
    // Without the connector there is no `/mcp` address to mix up.
    let mut without = connector_settings("https://sign-in.example.org", "https://records.example.org/mcp");
    without.connector = None;
    assert!(check_config(&without).is_ok());
}

// ---- The copy on the host ------------------------------------------------------------------------

#[test]
fn an_approved_app_reads_and_saves_on_the_copy_on_the_host() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let reports_before = connected.copy_records(&id, RecordType::AthleteReport).len();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));

    // Before approval, the app lists every tool and each call returns the link.
    assert!(chat.names().contains(&"log".to_string()));
    let first = chat.call("stats", json!({}));
    assert_eq!(first["isError"], false, "a normal result: {first}");
    assert!(text(&first).contains("has not approved this app"), "{first}");
    let link = approval_link(&first);
    assert!(link.starts_with(&format!("{}/account/approve?request=", connected.host.url)), "{link}");

    // Read only.
    let done = approve(&link, "athlete-1", &[("level", "read-only")]);
    assert!(done.contains("read only"), "{done}");
    assert!(done.contains("withdraw it on your account page, then ask in the chat again"), "{done}");
    let principal = connected.principal("athlete-1");
    let approvals = runtime().block_on(connected.host.state.directory.chat_app_approvals(&principal)).unwrap();
    assert_eq!(approvals.len(), 1);
    assert_eq!((approvals[0].client_id.as_str(), &approvals[0].access), ("chat-app", &Access::ReadOnly));
    assert_eq!(approvals[0].app_name.as_deref(), Some("Probe Chat"));
    let consents = runtime().block_on(connected.host.state.directory.consents(&principal)).unwrap();
    assert_eq!(consents.len(), 1);
    assert_eq!(consents[0].version, ath_host::connector::pages::CONSENT_VERSION);
    assert_eq!(consents[0].text_sha256.len(), 64);
    assert!(
        consents[0].disclosure.contains("operator@example.org")
            && consents[0].disclosure.contains("stores the records")
    );
    // The link works once.
    let mut again = Browser::new("athlete-1");
    assert_eq!(again.open(&link).status, 404);

    let names = chat.names();
    assert!(names.contains(&"records_list".to_string()) && !names.contains(&"log".to_string()), "{names:?}");
    let stats = chat.call("stats", json!({}));
    assert_eq!(stats["isError"], false, "{stats}");
    assert!(text(&stats).ends_with("The copy on this host answered."), "{stats}");
    let listed = chat.call("records_list", json!({ "type": "workout_session" }));
    let workouts = connected.copy_records(&id, RecordType::WorkoutSession);
    assert_eq!(listed["structuredContent"]["records"].as_array().unwrap().len(), workouts.len(), "{listed}");
    assert!(!listed.to_string().contains("athlete.ath.sqlite"), "the host's own path never shows: {listed}");
    let refused = chat.call("log", json!({ "entry": "sore quads 4/5" }));
    assert_eq!(refused["isError"], true);
    assert!(text(&refused).contains("does not include log") && text(&refused).contains("account page"), "{refused}");
    assert!(!text(&refused).contains("answered"), "the host refused it, and no home ran it: {refused}");

    // Withdraw on the account page; the next call asks again.
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("Probe Chat") && account.body.contains("Withdraw"), "{}", account.body);
    assert!(account.headers["content-security-policy"].contains("default-src 'none'"));
    assert_eq!(account.headers["x-frame-options"], "DENY");
    assert!(!account.body.contains("<script"), "the pages run no script");
    let withdrawn = browser.post(
        &format!("{}/account/apps/withdraw", connected.host.url),
        &[
            ("csrf", &field(&account.body, "csrf")),
            ("client_id", "chat-app"),
            ("record", &field(&account.body, "record")),
        ],
    );
    assert_eq!(withdrawn.status, 303);
    let consents = runtime().block_on(connected.host.state.directory.consents(&principal)).unwrap();
    assert!(consents[0].withdrawn_at.is_some(), "the consent is withdrawn too");
    let asked = chat.call("records_list", json!({}));
    let link = approval_link(&asked);

    // Full access: the other reads give what the same call gives on a
    // computer with the same record.
    approve(&link, "athlete-1", &[("level", "full")]);
    let computer = demo_record();
    let recording = connected.copy_records(&id, RecordType::DeviceRecording).remove(0).record_id;
    for (tool, inputs) in [
        ("series", json!({ "quantity": "heart_rate" })),
        ("recordings", json!({ "recording": recording })),
        ("calculate", json!({ "operation": "summary", "quantity": "heart_rate" })),
        ("lookup", json!({ "reference": "01890f3e-e7d3-7cc0-88c8-000000000003" })),
    ] {
        let hosted = chat.call(tool, inputs.clone());
        assert_eq!(hosted["isError"], false, "{tool}: {hosted}");
        let call = ToolCall {
            tool: tool.into(),
            inputs: inputs.as_object().cloned().unwrap(),
            mode: athleticstandard::mcp::run::Mode::Run,
            confirmation: None,
            confirmed_list: None,
            agent: None,
            agent_version: None,
            files: Vec::new(),
        };
        let here = athleticstandard::mcp::local::execute(&call, &computer, &BTreeMap::new(), &Access::Full, true, None)
            .unwrap();
        assert_eq!(hosted["structuredContent"], here.value.unwrap(), "{tool}");
    }
    let check = chat.call("check", json!({}));
    assert_eq!(check["structuredContent"]["valid"], true, "{check}");

    // A link and a correction are saved in the copy.
    let result = connected.copy_records(&id, RecordType::BenchmarkResult).remove(0);
    let session = connected.copy_records(&id, RecordType::WorkoutSession).remove(0);
    let linked = chat.call(
        "link",
        json!({ "result_id": result.record_id, "session_id": session.record_id, "revision": result.current_revision }),
    );
    assert_eq!(linked["isError"], false, "{linked}");
    let stored = connected.copy_records(&id, RecordType::BenchmarkResult).remove(0);
    assert_eq!(stored.current_revision, result.current_revision + 1);
    let shown = stored.data.to_value();
    assert_eq!(shown.get("workout_session_id").and_then(|id| id.as_str()), Some(session.record_id.as_str()));
    let current = chat.call("records_show", json!({ "record_id": session.record_id }));
    let mut data = current["structuredContent"]["record"]["data"].clone();
    data["activity_type"] = json!("Rowing");
    let corrected = chat
        .call("correct", json!({ "record_id": session.record_id, "revision": session.current_revision, "data": data }));
    assert_eq!(corrected["isError"], false, "{corrected}");
    let stored = connected.copy_records(&id, RecordType::WorkoutSession).remove(0);
    assert_eq!(stored.data.to_value().get("activity_type").and_then(|value| value.as_str()), Some("Rowing"));

    // Preview, save, and a retry that saves nothing twice.
    let before = runtime().block_on(connected.host.state.storage.read(&id, |store| store.database_revision())).unwrap();
    let entry = json!({ "entry": "sore quads 4/5" });
    let preview = chat.preview("log", entry.clone());
    assert_eq!(preview["isError"], false, "{preview}");
    assert!(preview["structuredContent"].get("file").is_none(), "{preview}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), reports_before, "a preview saves nothing");
    let saved = chat.call("log", entry.clone());
    assert_eq!(saved["isError"], false, "{saved}");
    assert!(text(&saved).ends_with("The copy on this host answered."), "{saved}");
    let written = saved["structuredContent"]["records"].as_array().unwrap().clone();
    assert_eq!(written.len(), 1, "{saved}");
    let reports = connected.copy_records(&id, RecordType::AthleteReport);
    assert_eq!(reports.len(), reports_before + 1);
    let stored = reports.iter().find(|record| record.record_id == written[0]["record_id"]).unwrap();
    assert_eq!(stored.data.to_value().get("report_type").and_then(|value| value.as_str()), Some("soreness"));
    // The record names the chat app as its agent.
    let record_id = stored.record_id.clone();
    let history =
        runtime().block_on(connected.host.state.storage.read(&id, move |store| store.revisions(&record_id))).unwrap();
    let actor = athleticstandard::json::to_string(&history[0].to_value());
    assert!(actor.contains("probe-chat") && actor.contains("1.2.3"), "{actor}");
    let retried = chat.call("log", entry);
    assert_eq!(retried["structuredContent"]["records"][0]["record_id"], written[0]["record_id"], "{retried}");
    assert_eq!(
        connected.copy_records(&id, RecordType::AthleteReport).len(),
        reports_before + 1,
        "a retry saves nothing twice"
    );
    // The change is in the record's change log, so `ath host sync` brings it
    // to the computer.
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let changes =
        call("GET", &format!("{}/v1/athletes/{id}/changes?since={before}", connected.host.url), &owner, None, None);
    let logged = changes.json["changes"].as_array().unwrap();
    assert!(logged.iter().any(|change| change["record_id"] == written[0]["record_id"]), "{}", changes.json);
    let file =
        runtime().block_on(connected.host.state.storage.read(&id, |store| Ok(store.path().to_path_buf()))).unwrap();
    let receipts: i64 = rusqlite::Connection::open(file)
        .unwrap()
        .query_row("SELECT count(*) FROM internal_write_receipts WHERE operation = 'mcp log'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(receipts, 1, "the save keeps one receipt in the record");

    // A stale revision is refused; deleting with the right one works.
    let record_id = written[0]["record_id"].as_str().unwrap();
    let stale = chat.call("delete", json!({ "record_id": record_id, "revision": 7 }));
    assert_eq!(stale["isError"], true, "{stale}");
    assert!(text(&stale).contains("revision"), "{stale}");
    let deleted = chat.call("delete", json!({ "record_id": record_id, "revision": 1 }));
    assert_eq!(deleted["isError"], false, "{deleted}");
    assert_eq!(deleted["structuredContent"]["deleted_record_id"], record_id);
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), reports_before);

    // What needs the athlete's computer, a secret, or a file is refused.
    let pull = chat.call("sync_status", json!({}));
    assert_eq!(pull["isError"], true);
    assert!(text(&pull).contains("needs the athlete's computer"), "{pull}");
    let secret = chat.call("key_set", json!({ "gateway": "anthropic" }));
    assert_eq!(secret["isError"], true);
    assert!(text(&secret).contains("secret or a sign-in"), "{secret}");
    let tools = chat.request("tools/list", json!({}));
    let import = tools["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "import").unwrap();
    assert!(import["inputSchema"]["properties"].get("path").is_none(), "a hosted tool names no file: {import}");
}

/// A migration and a repair do not run on a copy on the host. Each refusal
/// says what is true for a copy, which may have no record on any computer, and
/// names the route that works. An erase runs there, through the host's own
/// erasure (see below).
#[test]
fn a_migration_and_a_repair_on_the_copy_say_what_works_instead() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let expected: [(&str, Value, &[&str]); 2] = [
        ("migrate", json!({}), &["does not run on the copy", "needs no update", "`ath-host migrate`", "`ath migrate`"]),
        (
            "repair",
            json!({}),
            &[
                "does not run on the copy",
                "`check`",
                "the person who runs this host",
                "`ath host sync`",
                "`ath repair`",
            ],
        ),
    ];
    for (tool, inputs, words) in expected {
        let refused = chat.call(tool, inputs);
        assert_eq!(refused["isError"], true, "{tool}: {refused}");
        let said = text(&refused);
        assert!(!said.contains("needs the athlete's computer"), "{tool}: {said}");
        for words in words {
            assert!(said.contains(words), "{tool}: expected {words:?} in {said}");
        }
    }
}

// ---- Erasing on the copy ------------------------------------------------------------------

/// A chat app that shows forms, approved for the copy with full access. It
/// types `id` when a form asks for one.
fn forms_chat(connected: &Connected, modern: bool, id: &str) -> Chat {
    let (url, token) = (connected.host.url.clone(), connected.chat_token("athlete-1", "chat-app"));
    let forms = json!({ "elicitation": { "form": {} } });
    let mut chat = if modern { Chat::modern(&url, token, forms) } else { Chat::legacy(&url, token, forms) };
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    chat.answer = json!({ "action": "accept", "content": { "id": id } });
    chat
}

/// Call `erase` and answer its form, on either protocol: the result, the
/// form's message, and on MCP 2026-07-28 the second call, which a retry after
/// a lost reply sends again.
fn erase_through_form(chat: &mut Chat, inputs: &Value) -> (Value, String, Option<Value>) {
    if !chat.modern {
        let asked = chat.asked.len();
        let result = chat.call("erase", inputs.clone());
        let form = chat.asked.get(asked).map(|form| form["message"].to_string()).unwrap_or_default();
        return (result, form, None);
    }
    let first = chat.call("erase", inputs.clone());
    if first["resultType"] != "input_required" {
        return (first, String::new(), None);
    }
    let form = first["inputRequests"]["confirm"]["params"]["message"].to_string();
    let second = json!({ "name": "erase", "arguments": inputs.clone(),
        "inputResponses": { "confirm": chat.answer.clone() }, "requestState": first["requestState"].clone() });
    (chat.request("tools/call", second.clone())["result"].clone(), form, Some(second))
}

/// What `erase` reports on a computer with the demo record, for the same
/// inputs and the ID typed in its form.
fn erased_on_a_computer(inputs: &Value) -> Value {
    let record = demo_record();
    let call = |mode, confirmation: Option<&str>, confirmed_list: Option<String>| ToolCall {
        tool: "erase".into(),
        inputs: inputs.as_object().cloned().unwrap(),
        mode,
        confirmation: confirmation.map(str::to_string),
        confirmed_list,
        agent: None,
        agent_version: None,
        files: Vec::new(),
    };
    let run = |call: ToolCall| {
        athleticstandard::mcp::local::execute(&call, &record, &BTreeMap::new(), &Access::Full, true, None).unwrap()
    };
    let preview = run(call(athleticstandard::mcp::run::Mode::Preview, None, None)).value.unwrap();
    let tool = athleticstandard::mcp::catalog::find("erase").unwrap();
    let list = athleticstandard::mcp::confirm::shown(tool, &preview).unwrap().list;
    run(call(athleticstandard::mcp::run::Mode::Save, Some(WORKOUT), list)).value.unwrap()
}

/// The record IDs in an `erase` result, sorted.
fn erased_ids(result: &Value) -> Vec<String> {
    let mut ids: Vec<String> = result["erased_record_ids"]
        .as_array()
        .unwrap_or_else(|| panic!("no erased_record_ids in {result}"))
        .iter()
        .map(|id| id.as_str().unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

/// The records each erasure note of this copy names, sorted, and how many
/// notes are not finished on the whole host.
fn erasure_notes(connected: &Connected, id: &str) -> (Vec<String>, usize) {
    let directory = &connected.host.state.directory;
    let mut noted: Vec<String> =
        runtime().block_on(directory.erasure_intents(id)).unwrap().into_iter().map(|(_, record, _)| record).collect();
    noted.sort();
    (noted, runtime().block_on(directory.unfinished_erasure_intents()).unwrap().len())
}

fn copy_holds(connected: &Connected, id: &str, record_id: &str) -> bool {
    let record_id = record_id.to_string();
    runtime()
        .block_on(connected.host.state.storage.read(id, move |store| store.get_record(&record_id)))
        .unwrap()
        .is_some()
}

/// The copy's own file, for a change made beside the host, as a wearable
/// sync would make it on a computer.
fn copy_file(connected: &Connected, id: &str) -> PathBuf {
    runtime().block_on(connected.host.state.storage.read(id, |store| Ok(store.path().to_path_buf()))).unwrap()
}

/// The copy `id` on this host, for athlete-1 and the chat app `chat-app`, as
/// the connector finds it for a call.
fn copy_home(connected: &Connected, id: &str) -> ath_host::connector::copy::HostCopy {
    let athlete = runtime().block_on(connected.host.state.directory.athlete(id)).unwrap().unwrap();
    ath_host::connector::copy::HostCopy {
        state: connected.host.state.clone(),
        athlete,
        principal_id: connected.principal("athlete-1"),
        client_id: "chat-app".into(),
        database_id: copy_database_id(connected, id),
    }
}

/// The code of the list the form for `erase` names on the demo record, for
/// these inputs.
fn demo_erase_list(inputs: &Value) -> Option<String> {
    let call = ToolCall { mode: athleticstandard::mcp::run::Mode::Preview, ..erase_call(inputs, None, None) };
    let preview =
        athleticstandard::mcp::local::execute(&call, &demo_record(), &BTreeMap::new(), &Access::Full, true, None)
            .unwrap();
    let tool = athleticstandard::mcp::catalog::find("erase").unwrap();
    athleticstandard::mcp::confirm::shown(tool, &preview.value.unwrap()).unwrap().list
}

/// A save of `erase`, as the connector's form fills it: the ID the athlete
/// typed and the code of the list the form named.
fn erase_call(inputs: &Value, confirmation: Option<&str>, confirmed_list: Option<String>) -> ToolCall {
    ToolCall {
        tool: "erase".into(),
        inputs: inputs.as_object().cloned().unwrap(),
        mode: athleticstandard::mcp::run::Mode::Save,
        confirmation: confirmation.map(str::to_string),
        confirmed_list,
        agent: Some("probe-chat".into()),
        agent_version: None,
        files: Vec::new(),
    }
}

/// A chat app with full access that shows forms erases on the copy, through
/// the host's own erasure. It notes each record it erases in the directory
/// first and completes each note after, and its result has the shape `ath
/// erase` reports on a computer. A computer whose record `ath host connect`
/// keeps in step gets the erasure on its next `ath host sync`, on either
/// protocol.
#[test]
fn an_erase_on_the_copy_goes_through_the_host_s_erasure_and_reaches_the_computer() {
    use athleticstandard::runtime::host_sync::{self, Host as SyncClient};
    let inputs = json!({ "record_id": WORKOUT, "revision": 1 });
    let on_computer = erased_on_a_computer(&inputs);
    assert_eq!(erased_ids(&on_computer).len(), 9, "{on_computer}");
    for modern in [false, true] {
        let connected = connector_host();
        let id = connected.host_copy("athlete-1");
        let owner = connected.api_token("athlete-1", ATHLETE_APP);
        let laptop = temporary("ath-host-kept-in-step-").join("athlete.ath.sqlite");
        let client = SyncClient::new(&connected.host.url, &owner);
        host_sync::connect(&client, None, &laptop, None, None).unwrap();
        assert_eq!(local_records(&laptop, RecordType::WorkoutSession), 1);

        let mut chat = forms_chat(&connected, modern, WORKOUT);
        // A preview names an attached file from the record's folder, never by
        // the host's own path.
        let nutrition = json!({ "record_id": "01890f3e-e7d3-7cc0-88c8-00000000000f", "revision": 1 });
        let preview = chat.preview("erase", nutrition);
        assert_eq!(preview["isError"], false, "{preview}");
        let photo = Path::new("attachments").join("01890f3e-e7d3-7cc0-88c8-00000000000e.png");
        assert_eq!(preview["structuredContent"]["attachments"][0]["path"], photo.display().to_string(), "{preview}");
        let folder = copy_file(&connected, &id).parent().unwrap().display().to_string();
        assert_no_host_folder(&preview, &folder);

        let (erased, form, _) = erase_through_form(&mut chat, &inputs);
        assert!(form.contains("9 records and no files"), "modern {modern}: {form}");
        assert_eq!(erased["isError"], false, "modern {modern}: {erased}");
        assert!(text(&erased).ends_with("The copy on this host answered."), "{erased}");
        let shown = &erased["structuredContent"];
        let keys = |value: &Value| value.as_object().unwrap().keys().cloned().collect::<BTreeSet<String>>();
        assert_eq!(keys(shown), keys(&on_computer), "the shape `ath erase` reports: {shown}");
        assert_eq!(erased_ids(shown), erased_ids(&on_computer), "the same list as on a computer");
        assert_eq!(shown["erased_attachment_count"], 0, "{shown}");
        assert!(!copy_holds(&connected, &id, WORKOUT), "the workout is erased on the copy");
        let (noted, unfinished) = erasure_notes(&connected, &id);
        assert_eq!(noted, erased_ids(shown), "one note for each record the erasure removed");
        assert_eq!(unfinished, 0, "each note is completed");

        // The audit log keeps the change, as for the other saves on a copy.
        let principal = connected.principal("athlete-1");
        let events = runtime().block_on(connected.host.state.directory.audit_of(&principal)).unwrap();
        let change = events
            .iter()
            .find(|event| event.tool.as_deref() == Some("erase") && event.action == "change")
            .unwrap_or_else(|| panic!("no erase change in {events:?}"));
        assert_eq!((change.actor.as_str(), change.client_id.as_deref()), ("chat_app", Some("chat-app")));
        assert_eq!((change.home.as_deref(), change.athlete_id.as_deref()), (Some("copy"), Some(id.as_str())));

        // The computer kept in step gets the erasure on its next sync. It
        // erases the workout, and with it every record that depends on it.
        let synced = host_sync::sync(&client, &laptop).unwrap();
        assert!(synced.erased.iter().any(|record| record == WORKOUT), "modern {modern}: {:?}", synced.erased);
        let store = athleticstandard::store::Store::open(&laptop, Default::default()).unwrap();
        for record in erased_ids(shown) {
            assert!(
                store.get_record(&record).unwrap().is_none(),
                "modern {modern}: {record} is erased on the computer"
            );
        }
    }
}

/// A wrong ID in the form, or a list that changed after the form, erases
/// nothing and leaves no note. The copy also checks the list itself before it
/// writes its notes, and refuses a call whose ID the athlete did not type
/// (D378, D403). The check in the step that erases is tested on its own
/// below.
#[test]
fn a_wrong_id_or_a_changed_list_erases_nothing_on_the_copy() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let inputs = json!({ "record_id": WORKOUT, "revision": 1 });
    let mut chat = forms_chat(&connected, true, "01890f3e-e7d3-7cc0-88c8-000000000018");
    let (wrong, _, _) = erase_through_form(&mut chat, &inputs);
    assert!(text(&wrong).contains("did not match, so nothing was changed"), "{wrong}");
    assert!(copy_holds(&connected, &id, WORKOUT));
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "no note");

    // A recording of the workout arrives after the form was shown.
    chat.answer = json!({ "action": "accept", "content": { "id": WORKOUT } });
    let first = chat.call("erase", inputs.clone());
    assert_eq!(first["resultType"], "input_required", "{first}");
    assert!(first["inputRequests"]["confirm"]["params"]["message"].to_string().contains("9 records"), "{first}");
    add_workout_recording(&copy_file(&connected, &id));
    let second = json!({ "name": "erase", "arguments": inputs.clone(),
        "inputResponses": { "confirm": chat.answer.clone() }, "requestState": first["requestState"].clone() });
    let changed = chat.request("tools/call", second)["result"].clone();
    assert_eq!(changed["isError"], true, "{changed}");
    assert!(text(&changed).contains("changed after the athlete saw the form"), "{changed}");
    assert!(text(&changed).contains("there are now 10 records and no files"), "{changed}");
    assert!(copy_holds(&connected, &id, WORKOUT));
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "no note");

    // The copy itself: the list the athlete confirmed must be the list it
    // erases, and only the ID typed in the form confirms it.
    let copy = copy_home(&connected, &id);
    let nine = demo_erase_list(&inputs);
    let call = |confirmation: Option<&str>| erase_call(&inputs, confirmation, nine.clone());
    let stale = runtime().block_on(copy.execute(call(Some(WORKOUT)), Access::Full, None)).unwrap().0;
    assert_eq!(stale.ran.status, 1, "{stale:?}");
    assert!(stale.ran.stderr.contains("changed after the preview, so nothing was erased"), "{stale:?}");
    assert!(stale.ran.stderr.contains("It now lists 10 records and no files"), "{stale:?}");
    let untyped = runtime().block_on(copy.execute(call(None), Access::Full, None));
    assert!(untyped.as_ref().is_err_and(|said| said.contains("typed in the form")), "{untyped:?}");
    let other =
        runtime().block_on(copy.execute(call(Some("01890f3e-e7d3-7cc0-88c8-000000000018")), Access::Full, None));
    assert!(other.as_ref().is_err_and(|said| said.contains("did not match")), "{other:?}");
    let chosen = Access::Choose { categories: Vec::new(), changes: true };
    let narrow = runtime().block_on(copy.execute(call(Some(WORKOUT)), chosen, None));
    assert!(narrow.as_ref().is_err_and(|said| said.contains("full access")), "{narrow:?}");
    assert!(copy_holds(&connected, &id, WORKOUT), "nothing was erased");
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "no note");
}

/// Erasing is for the record's owner. A chat app with chosen data is refused
/// with a reason that names full access, before any form.
#[test]
fn a_chat_app_with_chosen_data_is_told_that_erase_needs_full_access() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let forms = json!({ "elicitation": { "form": {} } });
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), forms);
    approve(
        &approval_link(&chat.call("stats", json!({}))),
        "athlete-1",
        &[("level", "choose"), ("share", "completed_workouts"), ("changes", "yes")],
    );
    chat.answer = json!({ "action": "accept", "content": { "id": WORKOUT } });
    let refused = chat.call("erase", json!({ "record_id": WORKOUT, "revision": 1 }));
    assert_eq!(refused["isError"], true, "{refused}");
    let said = text(&refused);
    assert!(said.contains("only an app with full access can use it"), "{said}");
    assert!(said.contains("account page"), "{said}");
    assert!(chat.asked.is_empty(), "no form was shown: {:?}", chat.asked);
    assert!(copy_holds(&connected, &id, WORKOUT));
}

/// A retry after a lost reply gets the first result and erases nothing more,
/// with no new form, on either protocol (D389).
#[test]
fn a_repeated_erase_on_the_copy_returns_the_first_result() {
    let inputs = json!({ "record_id": WORKOUT, "revision": 1 });
    for modern in [false, true] {
        let connected = connector_host();
        let id = connected.host_copy("athlete-1");
        let mut chat = forms_chat(&connected, modern, WORKOUT);
        let (first, _, second) = erase_through_form(&mut chat, &inputs);
        assert_eq!(first["isError"], false, "modern {modern}: {first}");
        let revision = runtime().block_on(connected.host.state.storage.read(&id, |store| store.database_revision()));
        let asked = chat.asked.len();

        let repeated = match second {
            Some(second) => chat.request("tools/call", second)["result"].clone(),
            None => chat.call("erase", inputs.clone()),
        };
        assert_eq!(repeated["isError"], false, "modern {modern}: {repeated}");
        let said = text(&repeated);
        assert!(said.contains("repeats") && said.contains("nothing more was erased"), "{said}");
        let (shown, was) = (&repeated["structuredContent"], &first["structuredContent"]);
        assert_eq!(erased_ids(shown), erased_ids(was), "{repeated}");
        assert_eq!(shown["database_revision"], was["database_revision"], "{repeated}");
        assert!(shown["repeat"]["first_saved_at"].is_string(), "{repeated}");
        assert_eq!(chat.asked.len(), asked, "no new form");
        let now = runtime().block_on(connected.host.state.storage.read(&id, |store| store.database_revision()));
        assert_eq!(now.unwrap(), revision.unwrap(), "nothing changed");
        assert_eq!(erasure_notes(&connected, &id).0.len(), erased_ids(was).len(), "no new note");
        let principal = connected.principal("athlete-1");
        let events = runtime().block_on(connected.host.state.directory.audit_of(&principal)).unwrap();
        let changes = events.iter().filter(|event| event.tool.as_deref() == Some("erase") && event.action == "change");
        assert_eq!(changes.count(), 1, "the repeat changed nothing: {events:?}");
    }
}

/// An erase's receipt names the copy it erased on. The same inputs on another
/// copy of this person, with the same record IDs, find no repeat there, so the
/// athlete sees the form and that copy is erased too. A repeat on each copy
/// then gets that copy's own first result.
#[test]
fn a_repeated_erase_matches_only_the_copy_it_was_made_on() {
    let connected = connector_host();
    let (copies, _) = copies_of_one_record(&connected, 2);
    let _chat = forms_chat(&connected, false, WORKOUT);
    let inputs = json!({ "record_id": WORKOUT, "revision": 1 });
    let call = erase_call(&inputs, Some(WORKOUT), demo_erase_list(&inputs));
    let (first, second) = (copy_home(&connected, &copies[0]), copy_home(&connected, &copies[1]));

    let (erased, note) = runtime().block_on(first.execute(call.clone(), Access::Full, None)).unwrap();
    assert_eq!(erased.ran.status, 0, "{erased:?}");
    assert!(note.is_none(), "{note:?}");
    assert!(!copy_holds(&connected, &copies[0], WORKOUT));
    assert!(copy_holds(&connected, &copies[1], WORKOUT), "the other copy keeps the workout");

    let found = runtime().block_on(second.repeated(&call)).unwrap();
    assert!(found.is_none(), "no repeat on the other copy: {found:?}");
    let (there, note) = runtime().block_on(second.execute(call.clone(), Access::Full, None)).unwrap();
    assert_eq!(there.ran.status, 0, "{there:?}");
    assert!(note.is_none(), "an erasure, not a repeat: {note:?}");
    assert!(!copy_holds(&connected, &copies[1], WORKOUT), "the other copy is erased too");
    let (noted, unfinished) = erasure_notes(&connected, &copies[1]);
    assert_eq!(noted, erased_ids(there.value.as_ref().unwrap()), "{noted:?}");
    assert_eq!(unfinished, 0);

    for copy in [&first, &second] {
        let (repeat, note) = runtime().block_on(copy.repeated(&call)).unwrap().expect("each copy keeps a receipt");
        assert!(note.is_some_and(|note| note.contains("repeats")), "{repeat:?}");
        assert!(repeat.value.unwrap()["repeat"]["first_saved_at"].is_string());
    }
}

/// An owner tool says which access has it. A tool that only reads, such as
/// `check`, is listed for read only too, so chosen data names both. A tool
/// that changes the record, such as `erase`, is for full access only, and
/// read only gets the same reason.
#[test]
fn an_owner_tool_s_refusal_names_the_access_that_has_it() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let forms = json!({ "elicitation": { "form": {} } });
    let mut chosen = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), forms.clone());
    approve(
        &approval_link(&chosen.call("stats", json!({}))),
        "athlete-1",
        &[("level", "choose"), ("share", "completed_workouts"), ("changes", "yes")],
    );
    let check = chosen.call("check", json!({}));
    assert_eq!(check["isError"], true, "{check}");
    let said = text(&check);
    assert!(
        said.starts_with(
            "check is for the record's owner, so only an app with full access or read-only access can use it."
        ),
        "{said}"
    );
    assert!(said.contains("account page"), "{said}");

    let mut read_only = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "other-chat"), forms);
    approve(&approval_link(&read_only.call("stats", json!({}))), "athlete-1", &[("level", "read-only")]);
    read_only.answer = json!({ "action": "accept", "content": { "id": WORKOUT } });
    let erase = read_only.call("erase", json!({ "record_id": WORKOUT, "revision": 1 }));
    assert_eq!(erase["isError"], true, "{erase}");
    let said = text(&erase);
    assert!(said.starts_with("erase is for the record's owner, so only an app with full access can use it."), "{said}");
    assert!(!said.contains("read-only access"), "{said}");
    assert!(read_only.asked.is_empty(), "no form was shown: {:?}", read_only.asked);
    assert!(copy_holds(&connected, &id, WORKOUT));
    let checked = read_only.call("check", json!({}));
    assert_eq!(checked["isError"], false, "read only lists check: {checked}");
}

/// `ath-host restore` erases again what a chat app erased on the copy, after
/// it restores a backup made before. A record that came to depend on the
/// workout only after that backup has its own note, so it is erased again too
/// (D264).
#[test]
fn a_restore_after_an_erase_on_the_copy_erases_each_record_again() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = forms_chat(&connected, false, WORKOUT);
    let logged = chat.call("log", json!({ "entry": "sore quads 4/5" }));
    let report = logged["structuredContent"]["records"][0]["record_id"].as_str().unwrap().to_string();
    let output = temporary("ath-host-backups-");
    let backed_up = runtime().block_on(ath_host::backup::backup_all(&connected.host.state, &output)).unwrap();
    let zip = std::fs::read(&backed_up[0].file).unwrap();

    // After the backup, the soreness report comes to name the workout.
    let shown = chat.call("records_show", json!({ "record_id": report }));
    let mut data = shown["structuredContent"]["record"]["data"].clone();
    data["workout_session_id"] = json!(WORKOUT);
    let corrected = chat.call("correct", json!({ "record_id": report, "revision": 1, "data": data }));
    assert_eq!(corrected["isError"], false, "{corrected}");

    let (erased, form, _) = erase_through_form(&mut chat, &json!({ "record_id": WORKOUT, "revision": 1 }));
    assert!(form.contains("10 records and no files"), "{form}");
    assert_eq!(erased["isError"], false, "{erased}");
    let gone = erased_ids(&erased["structuredContent"]);
    assert!(gone.contains(&report), "{gone:?}");

    runtime().block_on(ath_host::backup::restore_athlete(&connected.host.state, &id, &zip)).unwrap();
    for record in &gone {
        assert!(!copy_holds(&connected, &id, record), "{record} stays erased after the restore");
    }
    assert!(copy_holds(&connected, &id, "01890f3e-e7d3-7cc0-88c8-000000000018"), "the goal was not erased");
}

/// An app that cannot show forms cannot erase on the copy. The refusal says
/// what works for a copy, which has no terminal command: an app that can show
/// forms, the main app's erasure, or a computer kept in step and `ath host
/// sync`.
#[test]
fn an_app_without_forms_is_told_what_erases_a_copy() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let refused = chat.call("erase", json!({ "record_id": WORKOUT, "revision": 1 }));
    assert_eq!(refused["isError"], true, "{refused}");
    let said = text(&refused);
    for words in [
        "cannot show forms",
        "Nothing was erased",
        "a chat app that can show forms and that the athlete approved with full access",
        "main app for this record on the host, which gets the whole record",
        "`ath erase`",
        "`ath host sync`",
    ] {
        assert!(said.contains(words), "expected {words:?} in {said}");
    }
    assert!(!said.contains("in a terminal instead") && !said.contains("--revision"), "no terminal command: {said}");
    assert!(copy_holds(&connected, &id, WORKOUT));
}

/// An erasure of a record with many dependents notes, completes, and takes
/// back every note, past the number one statement writes.
#[test]
fn many_erasure_notes_are_written_completed_and_taken_back() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let directory = &connected.host.state.directory;
    let records: Vec<String> = (0..1201).map(|index| format!("01890f3e-e7d3-7cc0-88c8-{index:012}")).collect();
    let noted: Vec<NotedRecord> = records
        .iter()
        .map(|record_id| NotedRecord { record_id: record_id.clone(), revision: 1, stored_name: None })
        .collect();
    let (_, intents) = runtime().block_on(directory.record_erasure_intents(&id, &noted, "athlete_request")).unwrap();
    assert_eq!(intents.len(), records.len());
    assert_eq!(intents.iter().collect::<BTreeSet<_>>().len(), records.len(), "each note has its own ID");
    let (noted, unfinished) = erasure_notes(&connected, &id);
    assert_eq!(noted, records, "one note for each record");
    assert_eq!(unfinished, records.len());

    let (done, left) = intents.split_at(801);
    runtime().block_on(directory.complete_erasure_intents(done)).unwrap();
    assert_eq!(erasure_notes(&connected, &id).1, left.len(), "the rest are still open");
    runtime().block_on(directory.withdraw_erasure_intents(intents.as_slice())).unwrap();
    let (noted, unfinished) = erasure_notes(&connected, &id);
    assert_eq!(noted, records[..801].to_vec(), "only an unfinished note is taken back");
    assert_eq!(unfinished, 0);
}

/// An erasure that stops after its notes are made takes back the note of each
/// record that is still there, so neither a host start nor a restore erases
/// it later.
#[test]
fn an_erasure_that_stops_after_its_notes_takes_them_back() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let state = &connected.host.state;
    let epoch = runtime().block_on(state.storage.access_epoch(&id)).unwrap();
    let erasure = ath_host::api::Erasure {
        record_id: WORKOUT.into(),
        expected_revision: 1,
        reason: athleticstandard::model::ErasureReasonCode::AthleteRequest,
        confirmed_list: None,
    };
    // Access changed while the erasure waited, so its write refuses after the
    // notes are made.
    let stopped = runtime().block_on(ath_host::api::erase_listed(state, &id, epoch + 1, erasure));
    assert!(matches!(stopped, Err(ath_host::api::ErasureStopped::Library(_))), "{stopped:?}");
    assert!(copy_holds(&connected, &id, WORKOUT), "nothing was erased");
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "the notes are taken back");
    assert_eq!(runtime().block_on(ath_host::backup::finish_erasures(state)).unwrap(), 0);
    assert!(copy_holds(&connected, &id, WORKOUT));
}

/// With libSQL storage, a changed access epoch stops the write before it
/// runs, so the host knows nothing was erased. The erasure takes back its
/// notes at once, and answers as the library's refusal does in folder
/// storage, without reading the record again.
#[test]
fn a_changed_epoch_with_libsql_storage_is_a_certain_refusal() {
    let (connected, _bucket, _) = remote_connector_host();
    let id = connected.host_copy("athlete-1");
    let state = &connected.host.state;
    let epoch = runtime().block_on(state.storage.access_epoch(&id)).unwrap();
    let erasure = ath_host::api::Erasure {
        record_id: WORKOUT.into(),
        expected_revision: 1,
        reason: athleticstandard::model::ErasureReasonCode::AthleteRequest,
        confirmed_list: None,
    };
    let stopped = runtime().block_on(ath_host::api::erase_listed(state, &id, epoch + 1, erasure));
    match &stopped {
        Err(ErasureStopped::Library(error)) => {
            assert!(error.to_string().contains("Access to this record changed"), "{error}")
        }
        other => panic!("not a certain refusal: {other:?}"),
    }
    assert!(copy_holds(&connected, &id, WORKOUT), "nothing was erased");
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "the notes are taken back");
}

/// A host API erasure that is refused erases nothing then, and leaves no note,
/// so a host that starts erases nothing later. One that works notes each
/// record it erases, as the copy's erasure does.
#[test]
fn a_refused_host_api_erasure_leaves_no_note_for_a_host_start() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let address = format!("{}/v1/athletes/{id}/records/{WORKOUT}/erasure", connected.host.url);
    let stale = json!({ "expected_revision": 7, "reason_code": "athlete_request" });
    let refused = call("POST", &address, &owner, Some(stale), None);
    assert_eq!(refused.status, 409, "{}", refused.json);
    assert_eq!(runtime().block_on(ath_host::backup::finish_erasures(&connected.host.state)).unwrap(), 0);
    assert!(copy_holds(&connected, &id, WORKOUT), "nothing was erased");
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "no note");

    let right = json!({ "expected_revision": 1, "reason_code": "athlete_request" });
    let erased = call("POST", &address, &owner, Some(right), None);
    assert_eq!(erased.status, 200, "{}", erased.json);
    assert!(!copy_holds(&connected, &id, WORKOUT));
    let (noted, unfinished) = erasure_notes(&connected, &id);
    assert_eq!((noted.len(), unfinished), (9, 0), "{noted:?}");
}

/// The nutrition entry of the demo record, and the stored name of the photo
/// attached to it.
const NUTRITION: &str = "01890f3e-e7d3-7cc0-88c8-00000000000f";
const NUTRITION_PHOTO: &str = "01890f3e-e7d3-7cc0-88c8-00000000000e.png";

/// No text in `value` holds the host's own folder, in the form the system
/// writes it or in the form JSON text writes it, where each backslash of a
/// Windows path is doubled.
fn assert_no_host_folder(value: &Value, folder: &str) {
    fn strings(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) => found.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
            Value::Object(map) => map.values().for_each(|item| strings(item, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    strings(value, &mut found);
    for text in found {
        assert!(!text.contains(folder), "the host's folder shows in {text}");
    }
    let escaped = serde_json::to_string(folder).unwrap();
    let escaped = &escaped[1..escaped.len() - 1];
    assert!(!value.to_string().contains(escaped), "the host's folder shows in {value}");
}

/// A form can wait minutes for the athlete on MCP 2025-11-25. When the owner's
/// main app freezes the record for a move meanwhile, the erasure is refused
/// and notes nothing, though the connector found the copy active. The freeze
/// raises the access epoch, so a save that read the epoch before it fails too.
/// The host API's erasure checks the same.
#[test]
fn an_erasure_whose_form_waited_is_refused_when_the_record_freezes_for_a_move() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let state = &connected.host.state;
    let _chat = forms_chat(&connected, false, WORKOUT);
    let inputs = json!({ "record_id": WORKOUT, "revision": 1 });
    // The connector found the copy while it was active, and showed the form.
    let copy = copy_home(&connected, &id);
    let before = runtime().block_on(state.storage.access_epoch(&id)).unwrap();

    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let freeze = format!("{}/v1/athletes/{id}/move/freeze", connected.host.url);
    let frozen = call("POST", &freeze, &owner, Some(json!({ "destination": "https://destination.test" })), None);
    assert_eq!(frozen.status, 200, "{}", frozen.json);
    assert!(runtime().block_on(state.storage.access_epoch(&id)).unwrap() > before, "the freeze raises the epoch");

    let erased = runtime().block_on(copy.execute(
        erase_call(&inputs, Some(WORKOUT), demo_erase_list(&inputs)),
        Access::Full,
        None,
    ));
    assert!(erased.as_ref().is_err_and(|said| said.contains("moving to another host")), "{erased:?}");
    assert!(copy_holds(&connected, &id, WORKOUT), "nothing was erased");
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "no note");

    let entry = ToolCall {
        tool: "log".into(),
        inputs: json!({ "entry": "sore quads 4/5" }).as_object().cloned().unwrap(),
        mode: athleticstandard::mcp::run::Mode::Save,
        confirmation: None,
        confirmed_list: None,
        agent: Some("probe-chat".into()),
        agent_version: None,
        files: Vec::new(),
    };
    let reports = connected.copy_records(&id, RecordType::AthleteReport).len();
    let logged = runtime().block_on(copy.execute(entry, Access::Full, None));
    assert!(logged.as_ref().is_err_and(|said| said.contains("moving to another host")), "{logged:?}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), reports, "nothing was saved");

    let erasure = ath_host::api::Erasure {
        record_id: WORKOUT.into(),
        expected_revision: 1,
        reason: athleticstandard::model::ErasureReasonCode::AthleteRequest,
        confirmed_list: None,
    };
    let stopped = runtime().block_on(ath_host::api::erase_listed(state, &id, before, erasure));
    assert!(matches!(&stopped, Err(ErasureStopped::Host(error)) if error.code == "host_moving"), "{stopped:?}");
    assert!(copy_holds(&connected, &id, WORKOUT));
    assert_eq!(erasure_notes(&connected, &id), (Vec::new(), 0), "no note");
}

/// With libSQL storage, the working copy holds no photo until an export asks
/// for one, as after a restart. An erasure still removes each photo it lists
/// from the bucket, by its stored name, and counts it.
#[test]
fn an_erased_photo_leaves_the_bucket_when_the_working_copy_holds_no_photo() {
    let (connected, bucket, _) = remote_connector_host();
    let id = connected.host_copy("athlete-1");
    let key = format!("{id}/attachments/{NUTRITION_PHOTO}");
    assert!(bucket.objects.lock().unwrap().contains_key(&key), "the photo is in the bucket");
    let _chat = forms_chat(&connected, false, NUTRITION);
    runtime().block_on(connected.host.state.storage.discard_working_copy(&id));

    let inputs = json!({ "record_id": NUTRITION, "revision": 1 });
    let copy = copy_home(&connected, &id);
    let call = erase_call(&inputs, Some(NUTRITION), demo_erase_list(&inputs));
    let (erased, note) = runtime().block_on(copy.execute(call, Access::Full, None)).unwrap();
    assert_eq!(erased.ran.status, 0, "{erased:?}");
    assert!(note.is_none(), "{note:?}");
    let value = erased.value.unwrap();
    assert_eq!(value["erased_attachment_count"], 1, "the form said 1 file: {value}");
    assert!(!bucket.objects.lock().unwrap().contains_key(&key), "the photo left the bucket");
    assert!(!copy_holds(&connected, &id, NUTRITION));
    assert_eq!(erasure_notes(&connected, &id).1, 0, "each note is completed");
}

/// With libSQL storage, an erasure that a computer sends with `ath host sync`
/// removes the erased photo from the bucket too, by its stored name, though
/// the working copy holds no photo. Its note names the stored name, and is
/// completed once the photo is gone.
#[test]
fn a_synced_erasure_removes_the_photo_from_the_bucket_when_the_working_copy_holds_no_photo() {
    use athleticstandard::runtime::host_sync::{self, Host as SyncClient};
    let (connected, bucket, _) = remote_connector_host();
    let id = connected.host_copy("athlete-1");
    let key = format!("{id}/attachments/{NUTRITION_PHOTO}");
    assert!(bucket.objects.lock().unwrap().contains_key(&key), "the photo is in the bucket");
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let laptop = temporary("ath-host-synced-erasure-").join("athlete.ath.sqlite");
    let client = SyncClient::new(&connected.host.url, &owner);
    host_sync::connect(&client, None, &laptop, None, None).unwrap();

    // The athlete erases the nutrition entry on the computer, with its photo.
    let mut store = athleticstandard::store::Store::open(&laptop, Default::default()).unwrap();
    let preview = athleticstandard::package::preview_erasure(&store, NUTRITION, 1).unwrap();
    assert_eq!(preview.attachments.len(), 1, "{preview:?}");
    let reason = athleticstandard::model::ErasureReasonCode::AthleteRequest;
    athleticstandard::package::erase_record(&mut store, &preview, reason, None).unwrap();
    drop(store);

    // As after a restart, the working copy holds no photo.
    runtime().block_on(connected.host.state.storage.discard_working_copy(&id));
    host_sync::sync(&client, &laptop).unwrap();
    assert!(!copy_holds(&connected, &id, NUTRITION), "the entry is erased on the copy");
    assert!(!bucket.objects.lock().unwrap().contains_key(&key), "the photo left the bucket");
    let notes = runtime().block_on(connected.host.state.directory.erasure_notes(&id)).unwrap();
    let photo = notes
        .iter()
        .find(|note| note.stored_name.as_deref() == Some(NUTRITION_PHOTO))
        .unwrap_or_else(|| panic!("no note names the photo: {notes:?}"));
    assert!(photo.completed_at.is_some(), "{photo:?}");
    assert_eq!(erasure_notes(&connected, &id).1, 0, "each note is completed");
}

/// An erasure whose records are gone but whose photo cannot be removed says
/// that the records are erased, with the result `ath erase` reports, and that
/// the host tries the file again. Its receipt is kept, so a retry gets the
/// first result, and the audit log keeps a change. The photo's note stays
/// unfinished, and a host that starts removes the file.
#[cfg(unix)]
#[test]
fn an_erasure_whose_photo_stays_says_the_records_are_gone_and_the_host_removes_it_later() {
    use std::os::unix::fs::PermissionsExt;
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = forms_chat(&connected, false, NUTRITION);
    let folder = copy_file(&connected, &id).parent().unwrap().join("attachments");
    let photo = folder.join(NUTRITION_PHOTO);
    assert!(photo.exists());
    // A folder nobody may change: the photo in it cannot be removed.
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let inputs = json!({ "record_id": NUTRITION, "revision": 1 });
    let (erased, _, _) = erase_through_form(&mut chat, &inputs);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert_eq!(erased["isError"], false, "{erased}");
    let said = text(&erased);
    assert!(said.contains("The records are erased for good, but 1 file could not be removed"), "{said}");
    assert!(said.contains("The host tries again when it next starts"), "{said}");
    assert!(!said.contains("ath command"), "{said}");
    let shown = &erased["structuredContent"];
    assert!(erased_ids(shown).contains(&NUTRITION.to_string()), "{shown}");
    assert!(shown["database_revision"].is_u64(), "{shown}");
    assert!(!copy_holds(&connected, &id, NUTRITION), "the records are gone");
    assert!(photo.exists(), "the photo stayed");
    let principal = connected.principal("athlete-1");
    let events = runtime().block_on(connected.host.state.directory.audit_of(&principal)).unwrap();
    assert!(
        events.iter().any(|event| event.tool.as_deref() == Some("erase") && event.action == "change"),
        "{events:?}"
    );
    assert_eq!(erasure_notes(&connected, &id).1, 1, "the photo's note waits for its file");

    let repeated = chat.call("erase", inputs);
    assert_eq!(repeated["isError"], false, "{repeated}");
    assert!(text(&repeated).contains("repeats"), "{repeated}");

    runtime().block_on(ath_host::backup::finish_erasures(&connected.host.state)).unwrap();
    assert!(!photo.exists(), "a host that starts removes the photo");
    assert_eq!(erasure_notes(&connected, &id).1, 0, "and completes its note");
}

/// The step that erases lists what goes again, and erases nothing when a
/// record came to depend on the one named after the notes were written. It
/// is the only check of that change, because the library's erasure compares
/// with the list it is given. Both the confirmed wording and the host API's
/// wording say nothing was erased and name the new count.
#[test]
fn the_step_that_erases_erases_nothing_when_the_list_changed_after_the_notes() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let file = copy_file(&connected, &id);
    let mut store = athleticstandard::store::Store::open(&file, Default::default()).unwrap();
    let noted = athleticstandard::package::preview_erasure(&store, WORKOUT, 1).unwrap();
    let code = ath_host::api::erasure_code(&noted);
    // After the notes, a recording of the workout arrives.
    add_workout_recording(&file);
    for (confirmed, words) in [
        (true, "changed after the preview, so nothing was erased"),
        (false, "changed while it was being erased, so nothing was erased"),
    ] {
        let erasure = ListedErasure {
            record_id: WORKOUT.into(),
            expected_revision: 1,
            code: code.clone(),
            confirmed,
            reason: athleticstandard::model::ErasureReasonCode::AthleteRequest,
        };
        match ath_host::api::erase_if_unchanged(&mut store, None, &erasure).unwrap() {
            Wrote::Refused(error) => {
                let said = error.to_string();
                assert!(said.contains(words), "{said}");
                assert!(said.contains("It now lists 10 records and no files"), "{said}");
            }
            other => panic!("the changed list was erased: {other:?}"),
        }
        assert!(store.get_record(WORKOUT).unwrap().is_some(), "nothing was erased");
    }
}

/// The notes of an erasure that stopped name the list the athlete confirmed.
/// When a record came to depend on the workout before the host starts again,
/// the host erases each noted record whose own list is still within what the
/// athlete confirmed, and leaves the workout and the new record: erasing the
/// workout would erase a record the athlete never saw. A list that did not
/// change is erased whole.
#[test]
fn a_host_that_starts_erases_no_more_than_the_athlete_confirmed() {
    let connected = connector_host();
    let state = &connected.host.state;
    let note_workout = |id: &str| {
        let listed = runtime()
            .block_on(state.storage.read(id, |store| athleticstandard::package::preview_erasure(store, WORKOUT, 1)))
            .unwrap();
        let noted: Vec<NotedRecord> = listed
            .records
            .iter()
            .map(|record| NotedRecord {
                record_id: record.record_id.clone(),
                revision: record.current_revision,
                stored_name: None,
            })
            .collect();
        // The host stopped after it wrote the notes and before its write.
        runtime().block_on(state.directory.record_erasure_intents(id, &noted, "athlete_request")).unwrap();
        listed.records.into_iter().map(|record| record.record_id).collect::<Vec<_>>()
    };
    let changed = connected.host_copy("athlete-1");
    let listed = note_workout(&changed);
    let unchanged = connected.host_copy("athlete-1");
    note_workout(&unchanged);
    add_workout_recording(&copy_file(&connected, &changed));
    let recording = "01890f3e-e7d3-7cc0-88c8-0000000000a1";

    runtime().block_on(ath_host::backup::finish_erasures(state)).unwrap();
    assert!(copy_holds(&connected, &changed, WORKOUT), "the workout stays, with the record that came later");
    assert!(copy_holds(&connected, &changed, recording), "the recording the athlete never saw stays");
    let left: Vec<&String> = listed.iter().filter(|record| copy_holds(&connected, &changed, record)).collect();
    assert_eq!(left, vec![&WORKOUT.to_string()], "every other confirmed record is erased");
    for record in &listed {
        assert!(!copy_holds(&connected, &unchanged, record), "{record} is erased where nothing changed");
    }
    assert_eq!(erasure_notes(&connected, &changed).1 + erasure_notes(&connected, &unchanged).1, 0, "no note waits");
    let noted = erasure_notes(&connected, &changed).0;
    assert!(!noted.contains(&WORKOUT.to_string()), "the note of the workout that stays is taken back: {noted:?}");
}

/// An erasure whose outcome the host could not tell may in fact have erased
/// the records. A restore then puts back a backup made before the athlete
/// confirmed the erasure, with the workout at an older revision. The restore
/// erases the workout and the records that depend on it again, because each
/// is at or below the revision the athlete confirmed, and no record the
/// athlete did not see depends on it.
#[test]
fn a_restore_erases_a_record_the_athlete_confirmed_at_a_later_revision() {
    let connected = connector_host();
    let state = &connected.host.state;
    let id = connected.host_copy("athlete-1");
    let output = temporary("ath-host-backups-");
    let backed_up = runtime().block_on(ath_host::backup::backup_all(state, &output)).unwrap();
    let zip = std::fs::read(&backed_up[0].file).unwrap();

    // After the backup, the athlete corrects the workout to revision 2.
    let mut chat = forms_chat(&connected, false, WORKOUT);
    let shown = chat.call("records_show", json!({ "record_id": WORKOUT }));
    let mut data = shown["structuredContent"]["record"]["data"].clone();
    data["activity_type"] = json!("Rowing");
    let corrected = chat.call("correct", json!({ "record_id": WORKOUT, "revision": 1, "data": data }));
    assert_eq!(corrected["isError"], false, "{corrected}");

    // The athlete confirms the list at revision 2. The erasure erases it, and
    // the host cannot read the record after, so the notes stay unfinished.
    let listed = runtime()
        .block_on(state.storage.read(&id, |store| athleticstandard::package::preview_erasure(store, WORKOUT, 2)))
        .unwrap();
    let noted: Vec<NotedRecord> = listed
        .records
        .iter()
        .map(|record| NotedRecord {
            record_id: record.record_id.clone(),
            revision: record.current_revision,
            stored_name: None,
        })
        .collect();
    runtime().block_on(state.directory.record_erasure_intents(&id, &noted, "athlete_request")).unwrap();
    let reason = athleticstandard::model::ErasureReasonCode::AthleteRequest;
    runtime()
        .block_on(
            state.storage.write(&id, None, move |store, _| {
                athleticstandard::package::erase_record(store, &listed, reason, None)
            }),
        )
        .unwrap();

    runtime().block_on(ath_host::backup::restore_athlete(state, &id, &zip)).unwrap();
    for record in &noted {
        assert!(!copy_holds(&connected, &id, &record.record_id), "{} stays erased after the restore", record.record_id);
    }
    assert_eq!(erasure_notes(&connected, &id).1, 0, "no note waits");
    assert!(copy_holds(&connected, &id, "01890f3e-e7d3-7cc0-88c8-000000000018"), "the goal was not erased");
}

/// With libSQL storage, several host processes can run at once. A host that
/// starts leaves a young erasure note alone, because a process that still
/// runs may be making that erasure. Once the note is older than the lease, a
/// start finishes it.
#[test]
fn a_host_that_starts_leaves_a_young_erasure_of_another_process_alone() {
    let (connected, _bucket, _) = remote_connector_host();
    let state = &connected.host.state;
    let id = connected.host_copy("athlete-1");
    let listed = runtime()
        .block_on(state.storage.read(&id, |store| athleticstandard::package::preview_erasure(store, WORKOUT, 1)))
        .unwrap();
    let noted: Vec<NotedRecord> = listed
        .records
        .iter()
        .map(|record| NotedRecord {
            record_id: record.record_id.clone(),
            revision: record.current_revision,
            stored_name: None,
        })
        .collect();
    // Another process wrote these notes and is making its write now.
    runtime().block_on(state.directory.record_erasure_intents(&id, &noted, "athlete_request")).unwrap();
    assert_eq!(runtime().block_on(ath_host::backup::finish_erasures(state)).unwrap(), 0);
    assert!(copy_holds(&connected, &id, WORKOUT), "the running erasure is left alone");
    assert_eq!(erasure_notes(&connected, &id).1, noted.len());

    // Long after, nothing runs that erasure any more.
    let aged = state.directory.db().execute(
        "UPDATE erasure_intents SET requested_at = '2026-01-01T00:00:00.000Z' WHERE resource_id = ?1",
        vec![athleticstandard::store::replica::SqlValue::Text(id.clone())],
    );
    runtime().block_on(aged).unwrap();
    assert_eq!(runtime().block_on(ath_host::backup::finish_erasures(state)).unwrap(), noted.len());
    assert!(!copy_holds(&connected, &id, WORKOUT), "a later start finishes it");
    assert_eq!(erasure_notes(&connected, &id).1, 0);
}

/// Through a hosted connector, a tool that no access can use where the record
/// is gets the refusal that is true there, not one that sends the athlete to
/// approve the app again with full access.
#[test]
fn a_tool_no_access_can_use_on_the_copy_is_not_sent_to_full_access() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(
        &approval_link(&chat.call("stats", json!({}))),
        "athlete-1",
        &[("level", "choose"), ("share", "completed_workouts"), ("changes", "yes")],
    );
    for (tool, inputs, words) in [
        ("pull", json!({ "provider": "whoop" }), "needs the athlete's computer"),
        ("key_set", json!({ "gateway": "anthropic" }), "secret or a sign-in"),
    ] {
        let refused = chat.call(tool, inputs);
        assert_eq!(refused["isError"], true, "{tool}: {refused}");
        let said = text(&refused);
        assert!(said.contains(words), "{tool}: {said}");
        assert!(!said.contains("full access"), "{tool}: {said}");
    }
    // A tool that runs on the copy still names the access it needs.
    let erase = chat.call("erase", json!({ "record_id": WORKOUT, "revision": 1 }));
    assert!(text(&erase).contains("only an app with full access can use it"), "{erase}");
    assert!(copy_holds(&connected, &id, WORKOUT));
}

/// A refusal from the library in the erase save can name the copy's file. The
/// answer leaves out the host's own folder, as every other answer on a copy
/// does.
#[test]
fn a_refused_erase_on_the_copy_shows_no_host_folder() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let _chat = forms_chat(&connected, false, NUTRITION);
    let folder = copy_file(&connected, &id).parent().unwrap().to_path_buf();
    // The photo is no longer a regular file when the save lists what goes.
    let photo = folder.join("attachments").join(NUTRITION_PHOTO);
    std::fs::remove_file(&photo).unwrap();
    std::fs::create_dir(&photo).unwrap();
    let inputs = json!({ "record_id": NUTRITION, "revision": 1 });
    let copy = copy_home(&connected, &id);
    let call = erase_call(&inputs, Some(NUTRITION), demo_erase_list(&inputs));
    let (stopped, _) = runtime().block_on(copy.execute(call, Access::Full, None)).unwrap();
    assert_eq!(stopped.ran.status, 1, "{stopped:?}");
    assert!(stopped.ran.stderr.contains("not a regular file"), "{stopped:?}");
    assert!(stopped.ran.stderr.contains(&Path::new("attachments").join(NUTRITION_PHOTO).display().to_string()));
    assert!(!stopped.ran.stderr.contains(&folder.display().to_string()), "{stopped:?}");
    assert!(copy_holds(&connected, &id, NUTRITION));
}

/// The same save with the same inputs within 10 to 20 minutes counts once
/// (D389), so a lost reply is never saved twice. A real second entry with the
/// same words is then not saved either, so the result says it repeats the first
/// save, when that was, and how to save it again.
#[test]
fn a_repeated_save_says_it_repeats_the_first() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let before = connected.copy_records(&id, RecordType::AthleteReport).len();
    let entry = json!({ "entry": "sore quads 4/5" });
    let first = chat.call("log", entry.clone());
    assert!(!text(&first).contains("repeats"), "{first}");
    assert!(first["structuredContent"].get("repeat").is_none(), "{first}");
    let saved = first["structuredContent"]["records"][0]["record_id"].as_str().unwrap().to_string();
    let lookup = saved.clone();
    let made = runtime()
        .block_on(connected.host.state.storage.read(&id, move |store| store.revision(&lookup, 1)))
        .unwrap()
        .unwrap()
        .became_known_at;

    let second = chat.call("log", entry.clone());
    assert_eq!(second["isError"], false, "{second}");
    let summary = text(&second);
    assert!(summary.contains(&format!("repeats one made at {made}")), "{summary}");
    assert!(summary.contains("nothing new was saved") && summary.contains("`at`"), "{summary}");
    assert_eq!(second["structuredContent"]["repeat"]["first_saved_at"], made, "{second}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), before + 1);

    // With `at`, the inputs differ, and it is saved.
    let again = chat.call("log", json!({ "entry": "sore quads 4/5", "at": "2026-12-26T08:00:00.000Z" }));
    assert_eq!(again["isError"], false, "{again}");
    assert!(!text(&again).contains("repeats"), "{again}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), before + 2);

    // A repeat of a save whose record was deleted since says so.
    let deleted = chat.call("delete", json!({ "record_id": saved, "revision": 1 }));
    assert_eq!(deleted["isError"], false, "{deleted}");
    let after_delete = chat.call("log", entry);
    assert!(text(&after_delete).contains("has since been deleted"), "{after_delete}");
}

/// A repeat returns the records as the first save wrote them, with that save's
/// database revision. When a record changed since, the result names its current
/// revision apart and the summary says so (spec section 15.3).
#[test]
fn a_repeat_after_a_correction_shows_the_first_version_and_names_the_newer_one() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let entry = json!({ "entry": "sore quads 4/5" });
    let first = chat.call("log", entry.clone());
    assert_eq!(first["isError"], false, "{first}");
    let written = first["structuredContent"]["records"][0].clone();
    let record_id = written["record_id"].as_str().unwrap().to_string();
    let mut data = written["data"].clone();
    data["rating"] = json!(2);
    let corrected = chat.call("correct", json!({ "record_id": record_id, "revision": 1, "data": data }));
    assert_eq!(corrected["isError"], false, "{corrected}");

    let repeated = chat.call("log", entry);
    assert_eq!(repeated["isError"], false, "{repeated}");
    let shown = &repeated["structuredContent"];
    assert_eq!(shown["database_revision"], first["structuredContent"]["database_revision"], "{repeated}");
    assert_eq!(shown["records"][0], written, "the record as the first save wrote it: {repeated}");
    assert_eq!(
        shown["repeat"]["changed_since"],
        json!([{ "record_id": record_id, "current_revision": 2 }]),
        "{repeated}"
    );
    let summary = text(&repeated);
    assert!(summary.contains(&format!("Record {record_id} has changed since that save")), "{summary}");
    assert!(summary.contains("at revision 1, and it is now at revision 2"), "{summary}");

    // A repeat with nothing changed since names nothing.
    let again = json!({ "entry": "sore quads 3/5" });
    chat.call("log", again.clone());
    let unchanged = chat.call("log", again);
    assert_eq!(unchanged["structuredContent"]["repeat"]["changed_since"], json!([]), "{unchanged}");
    assert!(!text(&unchanged).contains("changed since"), "{unchanged}");
}

/// The first version a repeat returns goes through the same filter as any
/// result, so a part the app cannot read stays hidden (D374).
#[test]
fn a_repeat_of_a_correction_with_chosen_data_hides_what_the_app_cannot_read() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let url = connected.host.url.clone();
    let mut full = Chat::legacy(&url, connected.chat_token("athlete-1", "full-app"), json!({}));
    approve(&approval_link(&full.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let mut chosen = Chat::legacy(&url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(
        &approval_link(&chosen.call("stats", json!({}))),
        "athlete-1",
        &[("level", "choose"), ("share", "completed_workouts"), ("changes", "yes")],
    );
    let workout = connected.copy_records(&id, RecordType::WorkoutSession).remove(0);
    let show = |chat: &mut Chat| {
        chat.call("records_show", json!({ "record_id": workout.record_id }))["structuredContent"]["record"]["data"]
            .clone()
    };
    let revision = workout.current_revision;
    let mut data = show(&mut full);
    data["description"] = json!("SECRET easy loop past my house");
    let secret = full.call("correct", json!({ "record_id": workout.record_id, "revision": revision, "data": data }));
    assert_eq!(secret["isError"], false, "{secret}");

    let mut sent = show(&mut chosen);
    assert!(sent.get("description").is_none(), "{sent}");
    sent["activity_type"] = json!("Rowing");
    let inputs = json!({ "record_id": workout.record_id, "revision": revision + 1, "data": sent });
    let corrected = chosen.call("correct", inputs.clone());
    assert_eq!(corrected["isError"], false, "{corrected}");
    let mut later = show(&mut full);
    later["activity_type"] = json!("Cycling");
    let changed =
        full.call("correct", json!({ "record_id": workout.record_id, "revision": revision + 2, "data": later }));
    assert_eq!(changed["isError"], false, "{changed}");

    let repeated = chosen.call("correct", inputs);
    assert_eq!(repeated["isError"], false, "{repeated}");
    let record = &repeated["structuredContent"]["records"][0];
    assert_eq!(record["current_revision"], revision + 2, "{repeated}");
    assert_eq!(record["data"]["activity_type"], "Rowing", "{repeated}");
    assert!(!repeated.to_string().contains("SECRET"), "the repeat hides the description: {repeated}");
    assert_eq!(
        repeated["structuredContent"]["repeat"]["changed_since"],
        json!([{ "record_id": workout.record_id, "current_revision": revision + 3 }]),
        "{repeated}"
    );
}

/// When the athlete narrows an app's access after a save, a repeat of that
/// save names no record the app can no longer read, not even by its ID.
#[test]
fn a_repeat_after_the_access_narrows_names_no_hidden_record() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let entry = json!({ "entry": "sore quads 4/5" });
    let first = chat.call("log", entry.clone());
    let written = first["structuredContent"]["records"][0].clone();
    let record_id = written["record_id"].as_str().unwrap().to_string();
    let mut data = written["data"].clone();
    data["rating"] = json!(2);
    let corrected = chat.call("correct", json!({ "record_id": record_id, "revision": 1, "data": data }));
    assert_eq!(corrected["isError"], false, "{corrected}");

    // The athlete withdraws the approval, then shares only workouts.
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let withdrawn = browser.post(
        &format!("{}/account/apps/withdraw", connected.host.url),
        &[
            ("csrf", &field(&account.body, "csrf")),
            ("client_id", "chat-app"),
            ("record", &field(&account.body, "record")),
        ],
    );
    assert_eq!(withdrawn.status, 303);
    approve(
        &approval_link(&chat.call("stats", json!({}))),
        "athlete-1",
        &[("level", "choose"), ("share", "completed_workouts"), ("changes", "yes")],
    );

    let repeated = chat.call("log", entry);
    assert_eq!(repeated["isError"], false, "{repeated}");
    assert_eq!(repeated["structuredContent"]["records"], json!([]), "{repeated}");
    assert_eq!(repeated["structuredContent"]["repeat"]["changed_since"], json!([]), "{repeated}");
    assert!(!repeated.to_string().contains(&record_id), "the repeat names no hidden record: {repeated}");
}

/// An app that sees the whole record, and one that shares session feedback and
/// may change it. Each is approved on the copy of `athlete-1`.
fn full_and_feedback_apps(connected: &Connected) -> (Chat, Chat) {
    let url = connected.host.url.clone();
    let mut full = Chat::legacy(&url, connected.chat_token("athlete-1", "full-app"), json!({}));
    approve(&approval_link(&full.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let mut chosen = Chat::legacy(&url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(
        &approval_link(&chosen.call("stats", json!({}))),
        "athlete-1",
        &[("level", "choose"), ("share", "session_feedback"), ("changes", "yes")],
    );
    (full, chosen)
}

/// A repeat shows a record deleted since as deleted, as a read of it does.
#[test]
fn a_repeat_after_a_deletion_shows_the_record_as_deleted() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let entry = json!({ "entry": "sore quads 4/5" });
    let first = chat.call("log", entry.clone());
    let record_id = first["structuredContent"]["records"][0]["record_id"].as_str().unwrap().to_string();
    let deleted = chat.call("delete", json!({ "record_id": record_id, "revision": 1 }));
    assert_eq!(deleted["isError"], false, "{deleted}");

    let repeated = chat.call("log", entry);
    assert_eq!(repeated["isError"], false, "{repeated}");
    let record = &repeated["structuredContent"]["records"][0];
    assert_eq!(record["record_id"], record_id, "{repeated}");
    assert_eq!(record["is_deleted"], true, "{repeated}");
    assert!(text(&repeated).contains("has since been deleted"), "{repeated}");
}

/// With chosen data, a repeat leaves out a record deleted since, as a read
/// leaves out a deleted record (spec section 13.1).
#[test]
fn a_repeat_with_chosen_data_leaves_out_a_record_deleted_since() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let (mut full, mut chosen) = full_and_feedback_apps(&connected);
    let entry = json!({ "entry": "sore quads 4/5" });
    let first = chosen.call("log", entry.clone());
    assert_eq!(first["isError"], false, "{first}");
    let record_id = first["structuredContent"]["records"][0]["record_id"].as_str().unwrap().to_string();
    let deleted = full.call("delete", json!({ "record_id": record_id, "revision": 1 }));
    assert_eq!(deleted["isError"], false, "{deleted}");

    let repeated = chosen.call("log", entry);
    assert_eq!(repeated["isError"], false, "{repeated}");
    let shown = &repeated["structuredContent"];
    assert_eq!(shown["records"], json!([]), "{repeated}");
    assert_eq!(shown["repeat"]["changed_since"], json!([]), "{repeated}");
    assert!(!shown.to_string().contains("quads"), "the repeat shows no deleted entry: {repeated}");
    assert!(!repeated.to_string().contains(&record_id), "the repeat names no deleted record: {repeated}");
}

/// A record's category can follow its data: a soreness report with a rating is
/// session feedback, and one that holds only words is personal notes. When a
/// later correction moves a record out of the categories an app shares, a
/// repeat of the app's save leaves it out and names it nowhere, as a read
/// would (spec section 13.1).
#[test]
fn a_repeat_names_no_record_a_correction_moved_out_of_the_shared_categories() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let (mut full, mut chosen) = full_and_feedback_apps(&connected);
    let entry = json!({ "entry": "sore quads 4/5" });
    let first = chosen.call("log", entry.clone());
    assert_eq!(first["isError"], false, "{first}");
    let written = first["structuredContent"]["records"][0].clone();
    let record_id = written["record_id"].as_str().unwrap().to_string();
    let shown = full.call("records_show", json!({ "record_id": record_id }));
    let mut words_only = shown["structuredContent"]["record"]["data"].clone();
    for fact in ["rating", "body_region", "side", "workout_session_id", "duration_seconds", "attachment_ids"] {
        words_only.as_object_mut().unwrap().remove(fact);
    }
    let corrected = full.call("correct", json!({ "record_id": record_id, "revision": 1, "data": words_only }));
    assert_eq!(corrected["isError"], false, "{corrected}");
    let hidden = chosen.call("records_show", json!({ "record_id": record_id }));
    assert_eq!(hidden["isError"], true, "the app no longer sees the record: {hidden}");

    let repeated = chosen.call("log", entry);
    assert_eq!(repeated["isError"], false, "{repeated}");
    assert_eq!(repeated["structuredContent"]["records"], json!([]), "{repeated}");
    assert_eq!(repeated["structuredContent"]["repeat"]["changed_since"], json!([]), "{repeated}");
    assert!(!repeated.to_string().contains(&record_id), "the repeat names no hidden record: {repeated}");
}

/// The deletion's actor, as the copy keeps it.
fn copy_deleted_by(connected: &Connected, id: &str, record_id: &str) -> Value {
    let file =
        runtime().block_on(connected.host.state.storage.read(id, |store| Ok(store.path().to_path_buf()))).unwrap();
    let stored: String = rusqlite::Connection::open(file)
        .unwrap()
        .query_row("SELECT deleted_by_json FROM record_deletions WHERE record_id = ?1", [record_id], |row| row.get(0))
        .unwrap();
    serde_json::from_str(&stored).unwrap()
}

/// A link and a deletion on the copy name the chat app and its version, as
/// an entry it saves does (spec section 12.8).
#[test]
fn a_link_and_a_deletion_on_the_copy_name_the_app() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let result = connected.copy_records(&id, RecordType::BenchmarkResult).remove(0);
    let session = connected.copy_records(&id, RecordType::WorkoutSession).remove(0);
    let linked = chat.call(
        "link",
        json!({ "result_id": result.record_id, "session_id": session.record_id, "revision": result.current_revision }),
    );
    assert_eq!(linked["isError"], false, "{linked}");
    let (record_id, revision) = (result.record_id.clone(), result.current_revision + 1);
    let made = runtime()
        .block_on(connected.host.state.storage.read(&id, move |store| store.revision(&record_id, revision)))
        .unwrap()
        .unwrap();
    let actor = serde_json::to_value(&made.changed_by).unwrap();
    assert_eq!(actor, json!({ "author_type": "agent", "agent": "probe-chat", "agent_version": "1.2.3" }));

    let deleted = chat.call("delete", json!({ "record_id": result.record_id, "revision": revision }));
    assert_eq!(deleted["isError"], false, "{deleted}");
    let actor = copy_deleted_by(&connected, &id, &result.record_id);
    assert_eq!(actor, json!({ "author_type": "agent", "agent": "probe-chat", "agent_version": "1.2.3" }));
}

/// `grade` needs nothing from the computer, so it runs on the copy on the
/// host, with its preview, and a retry saves nothing twice (spec section 15.3).
#[test]
fn a_prediction_is_graded_on_the_copy_on_the_host() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let prediction = connected.copy_records(&id, RecordType::Prediction).remove(0).record_id;
    let result = connected.copy_records(&id, RecordType::BenchmarkResult).remove(0).record_id;
    let before = connected.copy_records(&id, RecordType::PredictionGrade).len();
    let inputs = json!({ "prediction_id": prediction, "result": result });
    let preview = chat.preview("grade", inputs.clone());
    assert_eq!(preview["isError"], false, "{preview}");
    assert_eq!(connected.copy_records(&id, RecordType::PredictionGrade).len(), before, "a preview saves nothing");

    let graded = chat.call("grade", inputs.clone());
    assert_eq!(graded["isError"], false, "{graded}");
    assert!(text(&graded).ends_with("The copy on this host answered."), "{graded}");
    let grade = graded["structuredContent"]["grade"]["record_id"].as_str().unwrap().to_string();
    assert!(graded["structuredContent"]["link"]["record_id"].is_string(), "{graded}");
    let grades = connected.copy_records(&id, RecordType::PredictionGrade);
    assert_eq!(grades.len(), before + 1);
    assert!(grades.iter().any(|record| record.record_id == grade));

    let again = chat.call("grade", inputs);
    assert!(text(&again).contains("repeats"), "{again}");
    assert_eq!(again["structuredContent"]["grade"]["record_id"], grade, "{again}");
    assert_eq!(again["structuredContent"]["link"], graded["structuredContent"]["link"], "{again}");
    assert_eq!(
        connected.copy_records(&id, RecordType::PredictionGrade).len(),
        before + 1,
        "a retry saves nothing twice"
    );
}

/// The audit log keeps what each chat app read and changed, with the time, the
/// tool, where it ran, and the data categories, never a value or a record
/// entry's ID (spec section 15.4).
#[test]
fn the_audit_log_keeps_what_each_chat_app_read_and_changed() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let listed = chat.call("records_list", json!({ "type": "workout_session" }));
    let saved = chat.call("log", json!({ "entry": "sore quads 4/5" }));
    assert_eq!(saved["isError"], false, "{saved}");
    let principal = connected.principal("athlete-1");
    let events = runtime().block_on(connected.host.state.directory.audit_of(&principal)).unwrap();
    let read = events.iter().find(|event| event.tool.as_deref() == Some("records_list")).expect("the read is kept");
    assert_eq!((read.actor.as_str(), read.action.as_str()), ("chat_app", "read"));
    assert_eq!(read.client_id.as_deref(), Some("chat-app"));
    assert_eq!((read.home.as_deref(), read.athlete_id.as_deref()), (Some("copy"), Some(id.as_str())));
    assert!(read.categories.iter().any(|category| category == "completed_workouts"), "{read:?}");
    let change = events.iter().find(|event| event.tool.as_deref() == Some("log")).expect("the change is kept");
    assert_eq!(change.action, "change");
    assert!(!change.categories.is_empty(), "{change:?}");
    let kept = serde_json::to_string(&events).unwrap();
    assert!(!kept.contains("sore quads"), "no value is kept: {kept}");
    // A save that repeats an earlier one changed nothing.
    chat.call("log", json!({ "entry": "sore quads 4/5" }));
    let events = runtime().block_on(connected.host.state.directory.audit_of(&principal)).unwrap();
    let logs: Vec<&str> =
        events.iter().filter(|event| event.tool.as_deref() == Some("log")).map(|event| event.action.as_str()).collect();
    assert_eq!(logs, ["change", "read"], "{events:?}");
    for record in listed["structuredContent"]["records"].as_array().unwrap() {
        assert!(!kept.contains(record["record_id"].as_str().unwrap()), "no record entry's ID is kept");
    }
}

#[test]
fn chosen_data_filters_the_copy_on_the_host() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "choose"), ("share", "completed_workouts")]);
    let names = chat.names();
    assert!(!names.contains(&"log".to_string()) && !names.contains(&"check".to_string()), "{names:?}");
    let workouts = chat.call("records_list", json!({ "type": "workout_session" }));
    assert_eq!(
        workouts["structuredContent"]["records"].as_array().unwrap().len(),
        connected.copy_records(&id, RecordType::WorkoutSession).len()
    );
    let reports = chat.call("records_list", json!({ "type": "athlete_report" }));
    assert!(reports["structuredContent"]["records"].as_array().unwrap().is_empty(), "{reports}");
    let goal = connected.copy_records(&id, RecordType::Goal).remove(0).record_id;
    let hidden = chat.call("records_show", json!({ "record_id": goal }));
    assert_eq!(hidden["isError"], true);
    assert!(text(&hidden).contains("record not found"), "{hidden}");
    // A choice with no data is refused on the page, and nothing is kept.
    let link = {
        let mut other = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "other-app"), json!({}));
        approval_link(&other.call("stats", json!({})))
    };
    let mut browser = Browser::new("athlete-1");
    let page = browser.open(&link);
    let refused = browser.post(
        &format!("{}/account/approve", connected.host.url),
        &[
            ("csrf", &field(&page.body, "csrf")),
            ("request", &field(&page.body, "request")),
            ("record", &field(&page.body, "record")),
            ("level", "choose"),
            ("consent", "yes"),
        ],
    );
    assert_eq!(refused.status, 400, "{}", refused.body);
    // A form without the session's token is refused.
    let forged = browser.post(
        &format!("{}/account/approve", connected.host.url),
        &[
            ("csrf", "forged"),
            ("request", &field(&page.body, "request")),
            ("record", &field(&page.body, "record")),
            ("level", "full"),
            ("consent", "yes"),
        ],
    );
    assert_eq!(forged.status, 403, "{}", forged.body);
    let principal = connected.principal("athlete-1");
    let approvals =
        runtime().block_on(connected.host.state.directory.chat_app_approvals_for(&principal, "other-app")).unwrap();
    assert!(approvals.is_empty());
    // Someone else cannot use the link.
    let mut stranger = Browser::new("athlete-2");
    assert_eq!(stranger.open(&link).status, 403);
}

// ---- A linked computer ---------------------------------------------------------------------------

#[test]
fn a_linked_computer_answers_with_the_narrower_access() {
    let connected = connector_host();
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    let page = Browser::new("athlete-1").open(&link);
    assert!(page.body.contains("Your record on your computer"), "{}", page.body);
    approve(&link, "athlete-1", &[("level", "full")]);
    assert_eq!(computer.calls.load(Ordering::SeqCst), 0, "nothing reached the computer before approval");

    let stats = chat.call("stats", json!({}));
    assert_eq!(stats["isError"], false, "{stats}");
    assert!(text(&stats).ends_with("The athlete's computer answered."), "{stats}");
    let listed = chat.call("records_list", json!({ "type": "workout_session" }));
    assert_eq!(
        listed["structuredContent"]["records"].as_array().unwrap().len(),
        local_records(&record, RecordType::WorkoutSession)
    );
    let before = local_records(&record, RecordType::AthleteReport);
    let saved = chat.call("log", json!({ "entry": "sore quads 4/5" }));
    assert_eq!(saved["isError"], false, "{saved}");
    assert_eq!(local_records(&record, RecordType::AthleteReport), before + 1, "the computer's record holds it");
    // A path on the computer and a secret never pass.
    let import = chat.preview("import", json!({ "path": "/Users/athlete/Downloads/export.zip" }));
    assert_eq!(import["isError"], true);
    assert!(text(&import).contains("names a file on the athlete's computer"), "{import}");
    // The hosted tool list leaves the file out, so an app sends none.
    let without = chat.preview("import", json!({}));
    assert!(text(&without).contains("Run this command on the computer instead"), "{without}");
    let secret = chat.call("key_set", json!({ "gateway": "anthropic" }));
    assert!(text(&secret).contains("secret or a sign-in"), "{secret}");
    let reached = computer.calls.load(Ordering::SeqCst);
    // The chat app's token goes no further than the host.
    let signature = chat.token.rsplit('.').next().unwrap().to_string();
    let seen = computer.seen.lock().unwrap().clone();
    assert!(seen.len() >= reached && seen.iter().all(|message| !message.contains(&signature)), "{seen:?}");

    // Calls the app makes at once wait their turn.
    let host = connected.host.url.clone();
    let token = chat.token.clone();
    let threads: Vec<_> = (0..3)
        .map(|_| {
            let (host, token) = (host.clone(), token.clone());
            std::thread::spawn(move || Chat::modern(&host, token, json!({})).call("stats", json!({})))
        })
        .collect();
    for thread in threads {
        let result = thread.join().unwrap();
        assert_eq!(result["isError"], false, "{result}");
    }
    assert_eq!(computer.calls.load(Ordering::SeqCst), reached + 3);
    assert!(!computer.overlapped.load(Ordering::SeqCst), "the computer ran one call at a time");

    // The computer's own limit narrows what the approval gives.
    computer.stop();
    let narrow = Access::Choose { categories: vec!["completed_workouts".into()], changes: false };
    let computer = link_computer(&connected, "athlete-1", &record, narrow, PROTOCOL).unwrap();
    let reports = chat.call("records_list", json!({ "type": "athlete_report" }));
    assert!(reports["structuredContent"]["records"].as_array().unwrap().is_empty(), "{reports}");
    let refused = chat.call("log", json!({ "entry": "sore quads 3/5" }));
    assert_eq!(refused["isError"], true, "{refused}");
    assert_eq!(local_records(&record, RecordType::AthleteReport), before + 1, "nothing was saved");

    // When the computer is off, the call says so, and nothing waits for later.
    let reached = computer.calls.load(Ordering::SeqCst);
    computer.stop();
    let offline = chat.call("stats", json!({}));
    assert_eq!(offline["isError"], false);
    assert_eq!(text(&offline), ath_host::connector::OFFLINE);
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(computer.calls.load(Ordering::SeqCst), 0, "no call was kept for later ({reached} before)");

    // A second athlete's computer is never reached.
    let other = demo_record();
    let theirs = link_computer(&connected, "athlete-2", &other, Access::Full, PROTOCOL).unwrap();
    let mine = chat.call("stats", json!({}));
    assert!(text(&mine).ends_with("The athlete's computer answered."), "{mine}");
    assert_eq!(theirs.calls.load(Ordering::SeqCst), 0);
    let mut stranger = Chat::legacy(&connected.host.url, connected.chat_token("athlete-2", "chat-app"), json!({}));
    let asked = stranger.call("stats", json!({}));
    assert!(text(&asked).contains("has not approved"), "{asked}");
    assert_eq!(theirs.calls.load(Ordering::SeqCst), 0);
    assert_eq!(computer.calls.load(Ordering::SeqCst), 1);

    // With a copy on the host too, the computer answers while it is linked,
    // and the copy answers when it is not.
    connected.host_copy("athlete-1");
    let both = chat.call("stats", json!({}));
    assert!(text(&both).ends_with("The athlete's computer answered."), "{both}");
    computer.stop();
    let copy = chat.call("stats", json!({}));
    assert!(text(&copy).ends_with("The copy on this host answered."), "{copy}");
    theirs.stop();
}

/// A computer that stops answering without closing its connection, as one
/// whose network dropped, is found within three pings, also while a call waits
/// on it. The call ends with a plain message, and the copy on the host answers
/// again (spec section 15.2).
#[test]
fn a_computer_that_goes_silent_is_closed_within_three_pings() {
    let ping = Duration::from_millis(300);
    // No time for a large answer: this computer sends none.
    let timing = Timing {
        ping_every: ping,
        answer_wait: Duration::from_secs(10),
        slowest_bytes_per_second: u64::MAX,
        ..Timing::default()
    };
    let (connected, _record, computer, mut chat) = linked_and_approved(timing);
    // A computer that answers the pings stays linked.
    std::thread::sleep(ping * 4);
    let answered = chat.call("stats", json!({}));
    assert!(text(&answered).ends_with("The athlete's computer answered."), "{answered}");

    computer.go_silent();
    let started = Instant::now();
    let lost = chat.call("stats", json!({}));
    assert!(text(&lost).contains("went offline before it answered"), "{lost}");
    assert!(!text(&lost).ends_with("The athlete's computer answered."), "the computer did not answer: {lost}");
    assert!(started.elapsed() < ping * 8, "the call ended after {:?}", started.elapsed());
    assert_eq!(connected.host.state.connector.links.count(), 0, "the silent link was closed");
    let copy = chat.call("stats", json!({}));
    assert!(text(&copy).ends_with("The copy on this host answered."), "{copy}");
}

/// A call waits a limited time for its turn, and is refused as busy, with
/// nothing sent, when the turn does not come. A call that ran out of time keeps
/// the computer's turn until its late answer comes, so the computer still runs
/// one call at a time (spec section 15.2).
#[test]
fn a_slow_call_keeps_the_computer_s_turn_until_it_answers() {
    let timing =
        Timing { turn_wait: Duration::from_millis(400), answer_wait: Duration::from_millis(800), ..Timing::default() };
    let (connected, _record, computer, mut chat) = linked_and_approved(timing);
    computer.slow_down(Duration::from_millis(2000));
    let slow = call_beside(&connected, &chat, "stats", json!({}));
    wait_until("the slow call reached the computer", || computer.calls.load(Ordering::SeqCst) == 1);
    let started = Instant::now();
    let queued = chat.call("stats", json!({}));
    assert!(text(&queued).contains("busy") && text(&queued).contains("was not sent"), "{queued}");
    assert!(started.elapsed() < Duration::from_millis(1500), "the turn wait has its own limit");
    let slow = slow.join().unwrap();
    assert!(text(&slow).contains("did not answer in time"), "{slow}");
    // The computer is still running the slow call, so the next call is not sent.
    let after = chat.call("stats", json!({}));
    assert!(text(&after).contains("was not sent"), "{after}");
    assert_eq!(computer.calls.load(Ordering::SeqCst), 1, "nothing more was sent while the computer was busy");
    std::thread::sleep(Duration::from_millis(1500));
    computer.slow_down(Duration::ZERO);
    let fine = chat.call("stats", json!({}));
    assert!(text(&fine).ends_with("The athlete's computer answered."), "{fine}");
    assert!(!computer.overlapped.load(Ordering::SeqCst), "the computer ran one call at a time");
}

/// Withdrawing an app's approval stops its calls that wait their turn on a
/// linked computer: they are never sent, as on the copy on the host.
#[test]
fn withdrawing_an_approval_stops_calls_that_wait_for_the_computer() {
    let (connected, record, computer, _chat) = linked_and_approved(Timing::default());
    let chat = Chat::modern(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    computer.slow_down(Duration::from_millis(1500));
    let before = local_records(&record, RecordType::AthleteReport);
    let slow = call_beside(&connected, &chat, "stats", json!({}));
    wait_until("the slow call reached the computer", || computer.calls.load(Ordering::SeqCst) == 1);
    let queued = call_beside(&connected, &chat, "log", json!({ "entry": "sore quads 4/5" }));
    let principal = connected.principal("athlete-1");
    let links = &connected.host.state.connector.links;
    let link = links.connected(&principal, &database_id(&record)).unwrap();
    wait_until("the save waits its turn", || link.calls() == 2);

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let withdrawn = browser.post(
        &format!("{}/account/apps/withdraw", connected.host.url),
        &[
            ("csrf", &field(&account.body, "csrf")),
            ("client_id", "chat-app"),
            ("record", &field(&account.body, "record")),
        ],
    );
    assert_eq!(withdrawn.status, 303, "{}", withdrawn.body);

    let queued = queued.join().unwrap();
    assert_eq!(queued["isError"], true, "{queued}");
    assert!(text(&queued).contains("changed or withdrew"), "{queued}");
    let slow = slow.join().unwrap();
    assert_eq!(slow["isError"], false, "{slow}");
    assert_eq!(computer.calls.load(Ordering::SeqCst), 1, "the save was never sent");
    assert_eq!(local_records(&record, RecordType::AthleteReport), before, "nothing was saved");
}

/// The athlete replaces the record file on the computer, so the computer links
/// with a new database ID. The approval names the old record (D389), so chat
/// asks for a new approval for the record that is here now, instead of saying
/// the computer is offline (spec section 18).
#[test]
fn a_replaced_record_file_asks_for_a_new_approval() {
    let connected = connector_host();
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let first = chat.call("stats", json!({}));
    assert!(text(&first).ends_with("The athlete's computer answered."), "{first}");
    computer.stop();

    let folder = temporary("ath-host-replaced-");
    let replaced = folder.join("athlete.ath.sqlite");
    drop(athleticstandard::store::Store::create(&replaced, Default::default()).unwrap());
    let new_id = database_id(&replaced);
    assert_ne!(new_id, database_id(&record));
    let computer = link_computer(&connected, "athlete-1", &replaced, Access::Full, PROTOCOL).unwrap();
    let asked = chat.call("stats", json!({}));
    assert!(!text(&asked).contains("offline"), "the computer is on: {asked}");
    assert!(text(&asked).contains("is not here now"), "{asked}");
    assert_eq!(computer.calls.load(Ordering::SeqCst), 0, "nothing reached the new record before approval");
    let link = approval_link(&asked);
    approve(&link, "athlete-1", &[("level", "full"), ("record", new_id.as_str())]);
    let answered = chat.call("stats", json!({}));
    assert!(text(&answered).ends_with("The athlete's computer answered."), "{answered}");
    assert_eq!(answered["structuredContent"]["database_id"], new_id, "{answered}");
    computer.stop();
}

/// A new, empty record in a private folder, with its own database ID.
fn empty_record() -> PathBuf {
    let folder = temporary("ath-host-second-");
    let record = folder.join("athlete.ath.sqlite");
    drop(athleticstandard::store::Store::create(&record, Default::default()).unwrap());
    record
}

/// One app approved for two records, each on its own laptop. The newest
/// approval is for the second record.
fn two_laptops_approved(connected: &Connected) -> (PathBuf, PathBuf, Chat) {
    let (first, second) = (demo_record(), empty_record());
    assert_ne!(database_id(&first), database_id(&second));
    let laptop = link_computer(connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    laptop.stop();
    let other = link_computer(connected, "athlete-1", &second, Access::Full, PROTOCOL).unwrap();
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full"), ("record", database_id(&second).as_str())]);
    other.stop();
    let principal = connected.principal("athlete-1");
    let approvals =
        runtime().block_on(connected.host.state.directory.chat_app_approvals_for(&principal, "chat-app")).unwrap();
    assert_eq!(approvals.len(), 2, "{approvals:?}");
    (first, second, chat)
}

/// Each call picks its record again, so a preview and its save could reach two
/// records. The host remembers which record answered a preview. A save of the
/// same call that would reach another record saves nothing and asks for a new
/// preview; a new preview on that record can then be saved
/// (D404).
#[test]
fn a_save_goes_only_to_the_record_its_preview_showed() {
    let connected = connector_host();
    let (first, second, mut chat) = two_laptops_approved(&connected);
    let (first_id, second_id) = (database_id(&first), database_id(&second));
    let entry = json!({ "entry": "sore quads 4/5" });

    // The second laptop is off, so the first answers the preview.
    let laptop = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let preview = chat.preview("log", entry.clone());
    assert_eq!(preview["isError"], false, "{preview}");
    assert!(text(&preview).ends_with("The athlete's computer answered."), "{preview}");
    assert_eq!(laptop.calls.load(Ordering::SeqCst), 1);
    laptop.stop();

    // The first laptop goes off and the second comes on, so the save would
    // reach the second record, which the athlete never saw a preview of.
    let other = link_computer(&connected, "athlete-1", &second, Access::Full, PROTOCOL).unwrap();
    let before = (local_records(&first, RecordType::AthleteReport), local_records(&second, RecordType::AthleteReport));
    let moved = chat.call("log", entry.clone());
    assert_eq!(moved["isError"], true, "{moved}");
    let said = text(&moved);
    assert!(said.contains(&first_id) && said.contains(&second_id), "it names both records: {said}");
    assert!(said.contains("nothing was saved") && said.contains("preview again"), "{said}");
    assert!(!said.contains("answered"), "no home ran it: {said}");
    assert_eq!(other.calls.load(Ordering::SeqCst), 0, "nothing reached the second laptop");
    let after = (local_records(&first, RecordType::AthleteReport), local_records(&second, RecordType::AthleteReport));
    assert_eq!(after, before, "neither record changed");

    // A new preview runs on the second record, and its save goes ahead.
    let again = chat.preview("log", entry.clone());
    assert_eq!(again["isError"], false, "{again}");
    let saved = chat.call("log", entry.clone());
    assert_eq!(saved["isError"], false, "{saved}");
    assert!(text(&saved).ends_with("The athlete's computer answered."), "{saved}");
    assert_eq!(local_records(&second, RecordType::AthleteReport), before.1 + 1);
    assert_eq!(local_records(&first, RecordType::AthleteReport), before.0);

    // The save forgot its preview, so a later save of the same call, without
    // a preview, takes the record that answers then, as before.
    other.stop();
    let laptop = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let separate = chat.call("log", entry);
    assert_eq!(separate["isError"], false, "{separate}");
    assert_eq!(local_records(&first, RecordType::AthleteReport), before.0 + 1);
    laptop.stop();
}

/// Before an erase, the connector makes its own preview and asks the athlete to
/// type the ID in a form. When the app's preview ran on another record, the
/// erase is refused before that form, so the athlete never types an ID for a
/// record the preview did not show (D404).
#[test]
fn an_erase_previewed_on_another_record_is_refused_before_its_form() {
    let connected = connector_host();
    let (first, second, _) = two_laptops_approved(&connected);
    let forms = json!({ "elicitation": { "form": {} } });
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), forms);
    let goal = {
        let store = athleticstandard::store::Store::open(&first, Default::default()).unwrap();
        let options = ListOptions { record_type: Some(RecordType::Goal), include_deleted: false, limit: 10 };
        store.list_records(&options).unwrap().remove(0)
    };
    chat.answer = json!({ "action": "accept", "content": { "id": goal.record_id } });
    let inputs = json!({ "record_id": goal.record_id, "revision": goal.current_revision });

    let laptop = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let preview = chat.preview("erase", inputs.clone());
    assert_eq!(preview["isError"], false, "{preview}");
    laptop.stop();
    let other = link_computer(&connected, "athlete-1", &second, Access::Full, PROTOCOL).unwrap();
    let refused = chat.call("erase", inputs.clone());
    assert_eq!(refused["isError"], true, "{refused}");
    let said = text(&refused);
    assert!(said.contains(&database_id(&first)) && said.contains(&database_id(&second)), "{said}");
    assert!(chat.asked.is_empty(), "no form was shown: {:?}", chat.asked);
    assert_eq!(other.calls.load(Ordering::SeqCst), 0, "nothing reached the second laptop");
    other.stop();

    // On the record the preview showed, the form comes and the erase goes ahead.
    let laptop = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let erased = chat.call("erase", inputs);
    assert_eq!(erased["isError"], false, "{erased}");
    assert_eq!(chat.asked.len(), 1, "{:?}", chat.asked);
    assert_eq!(local_records(&first, RecordType::Goal), 0, "the goal is erased");
    laptop.stop();
}

/// The computer and the copy on the host hold one record, under one database
/// ID, and the athlete approved that record. A save may land on the other home
/// from its preview when the plans agree (D404).
#[test]
fn a_save_may_move_between_the_computer_and_the_copy_of_one_record() {
    let (connected, record, computer, mut chat) = linked_and_approved(Timing::default());
    let id = connected.copy_of("athlete-1");
    let copy_before = connected.copy_records(&id, RecordType::AthleteReport).len();
    let computer_before = local_records(&record, RecordType::AthleteReport);

    // From the computer to the copy.
    let quads = json!({ "entry": "sore quads 4/5" });
    let preview = chat.preview("log", quads.clone());
    assert!(text(&preview).ends_with("The athlete's computer answered."), "{preview}");
    computer.stop();
    let saved = chat.call("log", quads);
    assert_eq!(saved["isError"], false, "{saved}");
    assert!(text(&saved).ends_with("The copy on this host answered."), "{saved}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), copy_before + 1);

    // From the copy to the computer.
    let slept = json!({ "entry": "slept badly 2/5" });
    let preview = chat.preview("log", slept.clone());
    assert!(text(&preview).ends_with("The copy on this host answered."), "{preview}");
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let saved = chat.call("log", slept);
    assert_eq!(saved["isError"], false, "{saved}");
    assert!(text(&saved).ends_with("The athlete's computer answered."), "{saved}");
    assert_eq!(local_records(&record, RecordType::AthleteReport), computer_before + 1);
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), copy_before + 1);
    computer.stop();
}

/// The copy on the host can be behind the computer, or ahead of it, until the
/// next `ath host sync`. A `log` save that lands on the other home plans the
/// entry again there, and is refused when that plan differs from the preview
/// the athlete saw (spec section 12.4, D404).
#[test]
fn a_save_that_moves_to_the_other_home_is_compared_with_the_preview_shown() {
    let (connected, record, computer, mut chat) = linked_and_approved(Timing::default());
    let id = connected.copy_of("athlete-1");
    let knee =
        json!({ "entry": "left knee pain gradually since yesterday", "answer": { "training_impact": "reduced" } });

    // The computer shows a new problem.
    let preview = chat.preview("log", knee.clone());
    assert!(text(&preview).ends_with("The athlete's computer answered."), "{preview}");
    assert_eq!(preview["structuredContent"]["records"][0]["data"]["problem_status"], "new", "{preview}");
    computer.stop();

    // Meanwhile the copy gets a report of the same knee, so the same inputs
    // there would ask whether it is the same problem.
    let other = json!({ "entry": "left knee pain gradually since monday", "answer": { "training_impact": "full" } });
    let logged = chat.call("log", other);
    assert_eq!(logged["isError"], false, "{logged}");
    let copy_before = connected.copy_records(&id, RecordType::AthleteReport).len();
    let moved = chat.call("log", knee.clone());
    assert_eq!(moved["isError"], true, "the copy would save what the athlete did not see: {moved}");
    assert!(text(&moved).contains("preview again"), "{moved}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), copy_before, "nothing was saved");
    // A new preview on the copy shows the question, and its save goes ahead.
    let again = chat.preview("log", knee.clone());
    assert_eq!(again["structuredContent"]["questions"][0]["id"], "same_problem", "{again}");
    let saved = chat.call("log", knee);
    assert_eq!(saved["isError"], false, "{saved}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), copy_before + 1);

    // The other way: the copy, with two reports of the knee, asks about the
    // same problem, and the computer, with none, would save a new problem.
    let later = json!({ "entry": "left knee pain gradually since sunday", "answer": { "training_impact": "reduced" } });
    let preview = chat.preview("log", later.clone());
    assert!(text(&preview).ends_with("The copy on this host answered."), "{preview}");
    assert_eq!(preview["structuredContent"]["questions"][0]["id"], "same_problem", "{preview}");
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let computer_before = local_records(&record, RecordType::AthleteReport);
    let moved = chat.call("log", later.clone());
    assert_eq!(moved["isError"], true, "the computer would save what the athlete did not see: {moved}");
    assert!(text(&moved).contains("preview again"), "{moved}");
    assert_eq!(local_records(&record, RecordType::AthleteReport), computer_before, "nothing was saved");
    let again = chat.preview("log", later.clone());
    assert!(text(&again).ends_with("The athlete's computer answered."), "{again}");
    let saved = chat.call("log", later);
    assert_eq!(saved["isError"], false, "{saved}");
    assert_eq!(local_records(&record, RecordType::AthleteReport), computer_before + 1);
    computer.stop();
}

/// The same record in another private folder, as on a second computer: one
/// database ID, in a file of its own.
fn same_record_elsewhere(record: &Path) -> PathBuf {
    let folder = temporary("ath-host-other-computer-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    copy_folder(record.parent().unwrap(), &folder);
    folder.join(record.file_name().unwrap())
}

/// Two computers can hold one record under one database ID, and `ath mcp
/// link` can start again between a preview and its save. Each link keeps its
/// own previews, so a `log` save that reaches another link than its preview is
/// compared on the host with the plan the athlete saw (spec section 12.4,
/// D404).
#[test]
fn a_log_save_on_another_link_of_the_record_is_compared_with_the_preview_shown() {
    let connected = connector_host();
    let first = demo_record();
    let second = same_record_elsewhere(&first);
    assert_eq!(database_id(&first), database_id(&second));
    let knee =
        json!({ "entry": "left knee pain gradually since yesterday", "answer": { "training_impact": "reduced" } });

    // The second computer gets a report of the same knee, and the first does not.
    let other = link_computer(&connected, "athlete-1", &second, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let monday = json!({ "entry": "left knee pain gradually since monday", "answer": { "training_impact": "full" } });
    let logged = chat.call("log", monday);
    assert_eq!(logged["isError"], false, "{logged}");
    other.stop();

    // The first computer shows a new problem.
    let laptop = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let preview = chat.preview("log", knee.clone());
    assert_eq!(preview["structuredContent"]["records"][0]["data"]["problem_status"], "new", "{preview}");
    laptop.stop();

    // The second computer links the record again. The same inputs there would
    // ask whether it is the same problem, so the save saves nothing.
    let other = link_computer(&connected, "athlete-1", &second, Access::Full, PROTOCOL).unwrap();
    let before = local_records(&second, RecordType::AthleteReport);
    let moved = chat.call("log", knee.clone());
    assert_eq!(moved["isError"], true, "the second computer would save what the athlete did not see: {moved}");
    let said = text(&moved);
    assert!(said.contains("Nothing was saved") && said.contains("preview again"), "{said}");
    assert_eq!(local_records(&second, RecordType::AthleteReport), before, "nothing was saved");
    assert_eq!(other.calls.load(Ordering::SeqCst), 1, "the host asked the second computer only for a preview");
    // A new preview there shows the question, and its save goes ahead.
    let again = chat.preview("log", knee.clone());
    assert_eq!(again["structuredContent"]["questions"][0]["id"], "same_problem", "{again}");
    let saved = chat.call("log", knee);
    assert_eq!(saved["isError"], false, "{saved}");
    assert_eq!(local_records(&second, RecordType::AthleteReport), before + 1);
    other.stop();

    // When `ath mcp link` starts again on the computer that showed the
    // preview, the host asks it for the preview once more, and the same plan
    // is saved.
    let slept = json!({ "entry": "slept badly 2/5" });
    let laptop = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let preview = chat.preview("log", slept.clone());
    assert_eq!(preview["isError"], false, "{preview}");
    laptop.stop();
    let laptop = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let first_before = local_records(&first, RecordType::AthleteReport);
    let saved = chat.call("log", slept);
    assert_eq!(saved["isError"], false, "{saved}");
    assert_eq!(laptop.calls.load(Ordering::SeqCst), 2, "a preview, then the save");
    assert_eq!(local_records(&first, RecordType::AthleteReport), first_before + 1);
    laptop.stop();
}

/// The copy's own memory of previews is shared by every person on the host,
/// and keeps at most 100. The host also keeps each person's previews apart, so
/// a `log` save on the copy is compared with the plan the athlete saw even
/// after many other previews on the host (spec section 12.4,
/// D404).
#[test]
fn a_log_save_on_the_copy_is_compared_after_many_other_previews_on_the_host() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let knee =
        json!({ "entry": "left knee pain gradually since yesterday", "answer": { "training_impact": "reduced" } });
    let preview = chat.preview("log", knee.clone());
    assert!(text(&preview).ends_with("The copy on this host answered."), "{preview}");
    assert_eq!(preview["structuredContent"]["records"][0]["data"]["problem_status"], "new", "{preview}");

    // Another report of the same knee, so the same inputs would now ask
    // whether it is the same problem.
    let monday = json!({ "entry": "left knee pain gradually since monday", "answer": { "training_impact": "full" } });
    let logged = chat.call("log", monday);
    assert_eq!(logged["isError"], false, "{logged}");

    // 100 previews that other people's chats make on this host. They run in
    // this process, as the copy's previews do, so they fill the same memory.
    let elsewhere = empty_record();
    for index in 0..100 {
        let call: ToolCall = serde_json::from_value(json!({
            "tool": "log", "inputs": { "entry": "sore quads 3/5" }, "mode": "preview",
            "confirmation": null, "agent": format!("other-chat-{index}"), "agent_version": null,
        }))
        .unwrap();
        let shown =
            athleticstandard::mcp::local::execute(&call, &elsewhere, &BTreeMap::new(), &Access::Full, true, None)
                .unwrap();
        assert_eq!(shown.ran.status, 0, "{shown:?}");
    }

    let before = connected.copy_records(&id, RecordType::AthleteReport).len();
    let saved = chat.call("log", knee);
    assert_eq!(saved["isError"], true, "the copy would save what the athlete did not see: {saved}");
    assert!(text(&saved).contains("preview again"), "{saved}");
    assert_eq!(connected.copy_records(&id, RecordType::AthleteReport).len(), before, "nothing was saved");
}

#[test]
fn an_unlinked_computer_and_an_old_ath_are_refused() {
    let connected = connector_host();
    let record = demo_record();
    let refused = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL + 1).err().unwrap();
    assert_eq!(refused.0, 4000);
    assert!(refused.1.contains("Update ath"), "{refused:?}");

    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let principal = connected.principal("athlete-1");
    let links = runtime().block_on(connected.host.state.directory.computer_links(&principal)).unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].database_id, database_id(&record));

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("connected now"), "{}", account.body);
    let unlinked = browser.post(
        &format!("{}/account/computers/unlink", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("link_id", &links[0].link_id)],
    );
    assert_eq!(unlinked.status, 303);
    let closed = computer.closed().expect("the host closed the link");
    assert_eq!(closed.0, 4001);
    let again = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).err().unwrap();
    assert_eq!(again.0, 4001, "{again:?}");
    let links = runtime().block_on(connected.host.state.directory.computer_links(&principal)).unwrap();
    assert!(links[0].unlinked_at.is_some());

    let account = browser.open(&format!("{}/account", connected.host.url));
    let allowed = browser.post(
        &format!("{}/account/computers/allow", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("link_id", &links[0].link_id)],
    );
    assert_eq!(allowed.status, 200, "{}", allowed.body);
    assert!(allowed.body.contains(&format!("ath mcp link {}", connected.host.url)), "{}", allowed.body);
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    assert_eq!(connected.host.state.connector.links.count(), 1);
    computer.stop();
}

/// When the athlete runs `ath mcp unlink` on the computer, the computer says
/// goodbye, and the host forgets its link: the account page lists it no more.
/// Unlike an unlink on the account page (D389), a later `ath mcp link` from that
/// computer works. Both sides run their own code here.
#[test]
fn a_computer_that_unlinks_itself_can_link_again() {
    let connected = connector_host();
    let record = demo_record();
    let links = format!("{}/v1/links", connected.host.url.replace("http://", "ws://"));
    let token = connected.api_token("athlete-1", COMPUTER_APP);
    let hello = athleticstandard::mcp::relay::hello(&database_id(&record), Some("this-computer"), true);
    let opened = athleticstandard::mcp::relay::open(&links, &token, &hello, Duration::from_secs(10));
    let (socket, _) = opened.unwrap_or_else(|error| panic!("{error}"));
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    assert_eq!(runtime().block_on(directory.computer_links(&principal)).unwrap().len(), 1);
    socket.goodbye();
    wait_until("the host forgot the link", || {
        connected.host.state.connector.links.count() == 0
            && runtime().block_on(directory.computer_links(&principal)).unwrap().is_empty()
    });
    let account = Browser::new("athlete-1").open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("No computer is linked"), "{}", account.body);
    let again = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    assert_eq!(runtime().block_on(directory.computer_links(&principal)).unwrap().len(), 1, "it linked again");
    again.stop();
}

/// `ath mcp unlink` on the computer with the link identity `computer_id`, as
/// it says goodbye to the host. Returns what the host said it did.
fn say_goodbye_as(connected: &Connected, record: &Path, computer_id: Option<&str>) -> String {
    let links = format!("{}/v1/links", connected.host.url.replace("http://", "ws://"));
    let token = connected.api_token("athlete-1", COMPUTER_APP);
    let said = athleticstandard::mcp::relay::goodbye(
        &links,
        &token,
        &database_id(record),
        computer_id,
        Duration::from_secs(10),
    );
    let said = said.unwrap_or_else(|error| panic!("{error}"));
    std::thread::sleep(Duration::from_millis(200));
    said
}

/// The link identity the host's row for this record names now.
fn holder(connected: &Connected, record: &Path) -> Option<String> {
    let principal = connected.principal("athlete-1");
    let links = runtime().block_on(connected.host.state.directory.computer_links(&principal)).unwrap();
    let row = links.into_iter().find(|link| link.database_id == database_id(record));
    row.expect("the record's row stays").computer_id
}

/// The athlete moves to a new computer with a copy of the record and runs `ath
/// mcp link` there, then `ath mcp unlink` on the old one. The new computer stays
/// connected, answers chat, and keeps its row (D407).
#[test]
fn unlinking_the_old_computer_leaves_the_new_one_linked() {
    let connected = connector_host();
    let record = demo_record();
    let old = link_as(&connected, &record, "old-computer", true).unwrap();
    let new = link_as(&connected, &record, "new-computer", true).unwrap();
    let replaced = old.closed().expect("the new computer took the link");
    assert_eq!(replaced.0, 4003, "{replaced:?}");
    assert!(replaced.1.contains("Another computer linked this record"), "{replaced:?}");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);

    let said = say_goodbye_as(&connected, &record, Some("old-computer"));
    assert!(said.contains("keeps that computer's link"), "{said}");
    assert_eq!(new.closed(), None, "the new computer is still connected");
    let answered = chat.call("stats", json!({}));
    assert!(text(&answered).ends_with("The athlete's computer answered."), "{answered}");
    assert_eq!(holder(&connected, &record).as_deref(), Some("new-computer"), "its row stays");

    // The new computer's own goodbye forgets the link, and ends its live link.
    let said = say_goodbye_as(&connected, &record, Some("new-computer"));
    assert!(said.contains("forgot this computer's link"), "{said}");
    assert_eq!(new.closed().map(|closed| closed.0), Some(4006));
    let principal = connected.principal("athlete-1");
    assert!(runtime().block_on(connected.host.state.directory.computer_links(&principal)).unwrap().is_empty());
}

/// An old computer that was asleep when a new computer linked the same record
/// never learned that it was replaced. When it wakes, it does not take the
/// link back, and its `ath mcp unlink` leaves the new computer linked. Only
/// `ath mcp link` on the old computer takes the link back.
#[test]
fn an_old_computer_that_wakes_does_not_take_the_link_back() {
    let connected = connector_host();
    let record = demo_record();
    let old = link_as(&connected, &record, "old-computer", true).unwrap();
    old.stop();
    let new = link_as(&connected, &record, "new-computer", true).unwrap();
    // `ath mcp link --run` on the old computer, after it wakes.
    let refused = link_as(&connected, &record, "old-computer", false).err().expect("the old computer is refused");
    assert_eq!(refused.0, 4003, "{refused:?}");
    assert!(refused.1.contains("ath mcp link"), "it says how to take the link back: {refused:?}");
    assert_eq!(new.closed(), None, "the new computer is still connected");
    assert_eq!(connected.host.state.connector.links.count(), 1);

    // Its saved state says nothing of the new computer, so it says goodbye.
    let said = say_goodbye_as(&connected, &record, Some("old-computer"));
    assert!(said.contains("keeps that computer's link"), "{said}");
    assert_eq!(new.closed(), None, "the new computer is still connected");
    assert_eq!(holder(&connected, &record).as_deref(), Some("new-computer"));

    // A restart of the new computer's link keeps it.
    new.stop();
    let restarted = link_as(&connected, &record, "new-computer", false).unwrap();
    // `ath mcp link` on the old computer takes the link back.
    let back = link_as(&connected, &record, "old-computer-again", true).unwrap();
    assert_eq!(restarted.closed().map(|closed| closed.0), Some(4003));
    assert_eq!(holder(&connected, &record).as_deref(), Some("old-computer-again"));
    back.stop();
}

/// An old computer that slept through both the new computer's `ath mcp link`
/// and its `ath mcp unlink` finds no link of its own when it wakes. Its `ath
/// mcp link --run` is refused for good, and makes no row, so a chat app
/// approved for the record does not reach it. Only `ath mcp link` on it links
/// it again.
#[test]
fn an_old_computer_that_slept_through_the_new_one_s_unlink_stays_unlinked() {
    let connected = connector_host();
    let record = demo_record();
    let old = link_as(&connected, &record, "old-computer", true).unwrap();
    old.stop();
    let new = link_as(&connected, &record, "new-computer", true).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let said = say_goodbye_as(&connected, &record, Some("new-computer"));
    assert!(said.contains("forgot this computer's link"), "{said}");
    assert_eq!(new.closed().map(|closed| closed.0), Some(4006));

    // `ath mcp link --run` on the old computer, after it wakes.
    let refused = link_as(&connected, &record, "old-computer", false).err().expect("the old computer is refused");
    assert_eq!(refused.0, 4002, "a refusal that lasts: {refused:?}");
    assert!(refused.1.contains("Run ath mcp link here"), "it says how to link it again: {refused:?}");
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    assert!(runtime().block_on(directory.computer_links(&principal)).unwrap().is_empty(), "no row was made");
    assert_eq!(connected.host.state.connector.links.count(), 0);
    let answered = chat.call("stats", json!({}));
    assert!(!text(&answered).ends_with("The athlete's computer answered."), "{answered}");

    // `ath mcp link` on the old computer links it again.
    let back = link_as(&connected, &record, "old-computer-again", true).unwrap();
    assert_eq!(holder(&connected, &record).as_deref(), Some("old-computer-again"));
    back.stop();
}

/// On macOS and Linux, `ath mcp unlink` stops the link process before it says
/// goodbye. The stopping process closes its link with code 4006, so the host
/// has forgotten the link when the goodbye arrives. The host's answer is still
/// true: it does not say that there was no link to forget.
#[test]
fn a_goodbye_after_the_link_process_ended_its_link_says_what_the_host_holds_now() {
    let connected = connector_host();
    let record = demo_record();
    let links = format!("{}/v1/links", connected.host.url.replace("http://", "ws://"));
    let token = connected.api_token("athlete-1", COMPUTER_APP);
    let hello = athleticstandard::mcp::relay::hello(&database_id(&record), Some("this-computer"), true);
    let opened = athleticstandard::mcp::relay::open(&links, &token, &hello, Duration::from_secs(10));
    let (socket, _) = opened.unwrap_or_else(|error| panic!("{error}"));
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    socket.goodbye();
    wait_until("the host forgot the link", || {
        connected.host.state.connector.links.count() == 0
            && runtime().block_on(directory.computer_links(&principal)).unwrap().is_empty()
    });
    let said = say_goodbye_as(&connected, &record, Some("this-computer"));
    assert!(!said.contains("had no link"), "the link was there until a moment ago: {said}");
    assert!(said.contains("holds no link of this computer now"), "{said}");
}

/// A computer that sends no link identity, as another program may, links as
/// before while no computer with an identity holds the record. It never takes
/// the link from one that does, and its goodbye never ends a live link.
#[test]
fn a_computer_without_an_identity_never_takes_or_ends_another_link() {
    let connected = connector_host();
    let record = demo_record();
    let first = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let second = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    assert_eq!(first.closed().map(|closed| closed.0), Some(4003), "the last connection wins among them");
    let said = say_goodbye_as(&connected, &record, None);
    assert!(said.contains("connected with this record now"), "{said}");
    assert_eq!(second.closed(), None);
    second.stop();

    let held = link_as(&connected, &record, "a-computer", true).unwrap();
    let refused = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).err().unwrap();
    assert_eq!(refused.0, 4003, "{refused:?}");
    let said = say_goodbye_as(&connected, &record, None);
    assert!(said.contains("connected with this record now"), "{said}");
    assert_eq!(held.closed(), None);
    held.stop();
    let said = say_goodbye_as(&connected, &record, None);
    assert!(said.contains("keeps that computer's link"), "{said}");
    assert_eq!(holder(&connected, &record).as_deref(), Some("a-computer"));
}

/// A computer that is asleep while the athlete deletes its record on the
/// account page is refused when it wakes, with a reason that says the record
/// was deleted, until the athlete chooses Allow again.
#[test]
fn a_computer_whose_record_was_deleted_stays_unlinked_until_the_athlete_allows_it() {
    let connected = connector_host();
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    computer.stop();

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let deleted = browser.post(
        &format!("{}/account/records/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("record", &database_id(&record)), ("confirm", "yes")],
    );
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(runtime().block_on(directory.chat_app_approvals(&principal)).unwrap().is_empty());
    assert!(runtime().block_on(directory.consents(&principal)).unwrap().is_empty());

    let woke = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL);
    let refused = woke.err().expect("the computer is refused");
    assert_eq!(refused.0, 4001, "{refused:?}");
    assert!(refused.1.contains("deleted"), "{refused:?}");
    let links = runtime().block_on(directory.computer_links(&principal)).unwrap();
    assert_eq!(links.len(), 1, "{links:?}");
    assert!(links[0].unlinked_at.is_some(), "{links:?}");

    let said = say_goodbye_as(&connected, &record, None);
    assert!(said.contains("already deleted") && said.contains("Allow again"), "{said}");

    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("Allow again"), "{}", account.body);
    let allowed = browser.post(
        &format!("{}/account/computers/allow", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("link_id", &links[0].link_id)],
    );
    assert_eq!(allowed.status, 200, "{}", allowed.body);
    let again = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    again.stop();
}

/// After the whole account is deleted, a computer that was asleep cannot make
/// the person and its link again by itself. Once the person signs in on the
/// account page, the computer links again.
#[test]
fn a_computer_does_not_bring_back_a_deleted_account() {
    let connected = connector_host();
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    // A second computer, with another record, stays awake.
    let awake = link_computer(&connected, "athlete-1", &empty_record(), Access::Full, PROTOCOL).unwrap();
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    computer.stop();
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let gone = browser.post(
        &format!("{}/account/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("confirm", "yes")],
    );
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(runtime().block_on(directory.principal_by_id(&principal)).unwrap().is_none());
    let closed = awake.closed().expect("the awake computer's link ended");
    assert_eq!(closed.0, 4001, "{closed:?}");
    assert!(closed.1.contains("account on this host is being deleted"), "not the record's reason: {closed:?}");

    let woke = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL);
    let refused = woke.err().expect("the computer is refused");
    assert_eq!(refused.0, 4002, "{refused:?}");
    assert!(refused.1.contains("deleted") && refused.1.contains("account page"), "{refused:?}");
    assert!(
        runtime().block_on(directory.principal_by_id(&principal)).unwrap().is_none(),
        "the computer did not make the person again"
    );
    assert!(runtime().block_on(directory.computer_links(&principal)).unwrap().is_empty());

    let page = Browser::new("athlete-1").open(&format!("{}/account", connected.host.url));
    assert_eq!(page.status, 200, "{}", page.body);
    let again = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    again.stop();
}

/// A chat app's call to `/mcp`, with its status and body.
fn mcp_greeting(connected: &Connected, token: &str) -> (u16, String) {
    let greeting = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe-chat", "version": "1.2.3" } } });
    let request = ureq::post(&format!("{}/mcp", connected.host.url))
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {token}"));
    match request.send_json(greeting) {
        Ok(response) => (response.status(), response.into_string().unwrap_or_default()),
        Err(ureq::Error::Status(status, response)) => (status, response.into_string().unwrap_or_default()),
        Err(error) => panic!("{error}"),
    }
}

/// After the whole account is deleted, neither a chat app nor an app of the
/// host API makes the person again: each is refused with a message that names
/// the account page, and the host holds no row for them. A computer is refused
/// too. Once the person signs in on the account page, each works again.
#[test]
fn only_the_host_s_own_pages_bring_back_a_deleted_account() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    let record = demo_record();
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let gone = browser.post(
        &format!("{}/account/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("confirm", "yes")],
    );
    assert_eq!(gone.status, 200, "{}", gone.body);
    let person_row = || runtime().block_on(directory.principal_by_id(&principal)).unwrap();
    assert!(person_row().is_none());
    let account_page = format!("{}/account", connected.host.url);

    let chat = connected.chat_token("athlete-1", "chat-app");
    let (status, body) = mcp_greeting(&connected, &chat);
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("deleted") && body.contains(&account_page), "{body}");
    assert!(person_row().is_none(), "a chat app did not make the person again");

    let api = connected.api_token("athlete-1", ATHLETE_APP);
    let me = call("GET", &format!("{}/v1/me", connected.host.url), &api, None, None);
    assert_eq!(me.status, 403, "{}", me.json);
    assert!(me.json.to_string().contains(&account_page), "{}", me.json);
    let create = format!("{}/v1/athletes", connected.host.url);
    let created = call("POST", &create, &api, Some(json!({})), Some("a-key-the-app-keeps"));
    assert_eq!(created.status, 403, "{}", created.json);
    assert!(person_row().is_none(), "an app of the host API did not make the person again");
    assert!(runtime().block_on(directory.all_athletes_of(&principal)).unwrap().is_empty());

    let woke = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).err().unwrap();
    assert_eq!(woke.0, 4002, "{woke:?}");
    assert!(person_row().is_none(), "a computer did not make the person again");

    let page = Browser::new("athlete-1").open(&account_page);
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(person_row().is_some(), "signing in on the account page brings the person back");
    let (status, body) = mcp_greeting(&connected, &chat);
    assert_eq!(status, 200, "{body}");
    let me = call("GET", &format!("{}/v1/me", connected.host.url), &api, None, None);
    assert_eq!(me.status, 200, "{}", me.json);
    let again = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    again.stop();
}

/// On a host that takes people by invitation only, a computer the athlete
/// unlinked does not keep its person admitted.
#[test]
fn an_unlinked_computer_alone_does_not_admit_its_person() {
    let connected = connector_host_with(|config| config.open_enrollment = false);
    let directory = &connected.host.state.directory;
    let principal = connected.principal("loner");
    let record = database_id(&demo_record());
    let linked = runtime().block_on(directory.link_computer(&principal, &record, "3.3.0", None, false)).unwrap();
    let Some(ath_host::directory::LinkStanding::Linked(row)) = linked else { panic!("the computer is linked") };
    assert!(runtime().block_on(directory.knows(&principal)).unwrap(), "a linked computer admits its person");
    assert!(runtime().block_on(directory.unlink_computer(&principal, &row.link_id)).unwrap());
    assert!(!runtime().block_on(directory.knows(&principal)).unwrap(), "an unlinked one does not");

    // The chat app is refused, but the computer still hears why it is
    // unlinked, and its goodbye is answered.
    let chat = connected.chat_token("loner", "chat-app");
    let greeting = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe-chat", "version": "1.2.3" } } });
    let refused = ureq::post(&format!("{}/mcp", connected.host.url))
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {chat}"))
        .send_json(greeting);
    assert!(matches!(refused, Err(ureq::Error::Status(403, _))), "{refused:?}");
    let unlinked = link_computer(&connected, "loner", &demo_record(), Access::Full, PROTOCOL).err().unwrap();
    assert_eq!(unlinked.0, 4001, "{unlinked:?}");
    let other = link_computer(&connected, "loner", &empty_record(), Access::Full, PROTOCOL).err().unwrap();
    assert_eq!(other.0, 4002, "{other:?}");
    assert!(other.1.contains("invitation"), "{other:?}");
    let links = format!("{}/v1/links", connected.host.url.replace("http://", "ws://"));
    let token = connected.api_token("loner", COMPUTER_APP);
    let said = athleticstandard::mcp::relay::goodbye(&links, &token, &record, None, Duration::from_secs(10)).unwrap();
    assert!(said.contains("already unlinked"), "{said}");
    assert_eq!(link_status(&connected, &connected.api_token("stranger", COMPUTER_APP)), 403, "a stranger is not");
}

/// On a host that takes people by invitation only (`open_enrollment` false),
/// the connector serves only people the host knows: an owner of a record here,
/// or someone who used an invitation. Anyone else is refused on `/v1/links`,
/// on `/mcp`, and on the approval page, with the host API's message.
#[test]
fn an_invitation_only_host_serves_only_people_it_knows() {
    let connected = connector_host_with(|config| config.open_enrollment = false);
    let refusal = "This host needs an invitation to create a record";
    let directory = &connected.host.state.directory;

    assert_eq!(link_status(&connected, &connected.api_token("stranger", COMPUTER_APP)), 403);
    let greeting = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe-chat", "version": "1.2.3" } } });
    let request = ureq::post(&format!("{}/mcp", connected.host.url))
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {}", connected.chat_token("stranger", "chat-app")));
    let (status, body) = match request.send_json(greeting) {
        Ok(response) => (response.status(), response.into_string().unwrap()),
        Err(ureq::Error::Status(status, response)) => (status, response.into_string().unwrap()),
        Err(error) => panic!("{error}"),
    };
    assert_eq!(status, 403, "{body}");
    assert!(body.contains(refusal), "{body}");
    let stranger = connected.principal("stranger");
    let code = runtime().block_on(directory.request_chat_app(&stranger, "chat-app", None)).unwrap();
    let page = Browser::new("stranger").open(&format!("{}/account/approve?request={code}", connected.host.url));
    assert_eq!(page.status, 403, "{}", page.body);
    assert!(page.body.contains(refusal), "{}", page.body);

    // A person who used an invitation keeps working on all three.
    let offer = runtime().block_on(directory.create_athlete_invitation("operator", 3600)).unwrap();
    let invited = connected.api_token("invited", ATHLETE_APP);
    let created = call(
        "POST",
        &format!("{}/v1/athletes", connected.host.url),
        &invited,
        Some(json!({ "invitation": offer.code })),
        None,
    );
    assert_eq!(created.status, 201, "{}", created.json);
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("invited", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "invited", &[("level", "read-only")]);
    let computer = link_computer(&connected, "invited", &demo_record(), Access::Full, PROTOCOL).unwrap();
    computer.stop();
}

/// On an invitation-only host, an athlete who uses only a linked computer, with
/// no copy on the host, enters an invitation code on the account page. The host
/// then knows them. A forged form, a used code, and an expired code are refused.
#[test]
fn a_stranger_uses_an_invitation_on_the_account_page() {
    let connected = connector_host_with(|config| config.open_enrollment = false);
    let directory = &connected.host.state.directory;
    let url = connected.host.url.clone();
    // The refusal says where to enter a code.
    let greeting = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe-chat", "version": "1.2.3" } } });
    let refused = match ureq::post(&format!("{url}/mcp"))
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {}", connected.chat_token("newcomer", "chat-app")))
        .send_json(greeting)
    {
        Err(ureq::Error::Status(403, response)) => response.into_string().unwrap(),
        other => panic!("{other:?}"),
    };
    assert!(refused.contains(&format!("{url}/account")), "{refused}");
    assert_eq!(link_status(&connected, &connected.api_token("newcomer", COMPUTER_APP)), 403);

    let mut browser = Browser::new("newcomer");
    let account = browser.open(&format!("{url}/account"));
    assert!(account.body.contains("Use an invitation"), "{}", account.body);
    let csrf = field(&account.body, "csrf");
    let offer = runtime().block_on(directory.create_athlete_invitation("operator", 3600)).unwrap();
    let forged = browser.post(&format!("{url}/account/invitation"), &[("csrf", "forged"), ("code", &offer.code)]);
    assert_eq!(forged.status, 403, "{}", forged.body);
    let used = browser.post(&format!("{url}/account/invitation"), &[("csrf", &csrf), ("code", &offer.code)]);
    assert_eq!(used.status, 200, "{}", used.body);
    let again = browser.post(&format!("{url}/account/invitation"), &[("csrf", &csrf), ("code", &offer.code)]);
    assert_eq!(again.status, 400, "a used code is refused: {}", again.body);
    let short = runtime().block_on(directory.create_athlete_invitation("operator", 1)).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let expired = browser.post(&format!("{url}/account/invitation"), &[("csrf", &csrf), ("code", &short.code)]);
    assert_eq!(expired.status, 400, "an expired code is refused: {}", expired.body);

    // Now the computer links, and a chat app is approved for its record.
    let record = demo_record();
    let computer = link_computer(&connected, "newcomer", &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&url, connected.chat_token("newcomer", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "newcomer", &[("level", "full")]);
    let answered = chat.call("stats", json!({}));
    assert!(text(&answered).ends_with("The athlete's computer answered."), "{answered}");
    computer.stop();
}

/// An answer larger than the host shows is refused for its call only, with a
/// plain message, and the link stays for the next call.
#[test]
fn an_answer_too_large_is_refused_and_the_link_stays() {
    let connected = connector_host();
    let record = demo_record();
    let address = format!("{}/v1/links", connected.host.url.replace("http://", "ws://"));
    let token = connected.api_token("athlete-1", COMPUTER_APP);
    let hello = ComputerMessage::Hello {
        protocol: PROTOCOL,
        ath_version: "3.3.0".into(),
        database_id: Some(database_id(&record)),
        computer_id: None,
        new_link: false,
    };
    // A computer that answers its first call with 49 MiB, then answers plainly.
    let answers = runtime().spawn(async move {
        let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_frame_size(Some(64 << 20))
            .max_message_size(Some(64 << 20));
        let mut request = address.into_client_request().unwrap();
        request.headers_mut().insert("Authorization", format!("Bearer {token}").parse().unwrap());
        let (mut socket, _) = tokio_tungstenite::connect_async_with_config(request, Some(config), false).await.unwrap();
        socket.send(Message::Text(serde_json::to_string(&hello).unwrap().into())).await.unwrap();
        let mut answered = 0;
        while let Some(Ok(message)) = socket.next().await {
            let Message::Text(text) = message else { continue };
            let Ok(HostMessage::Call { id, .. }) = serde_json::from_str::<HostMessage>(&text) else { continue };
            let refused = if answered == 0 { "x".repeat(49 << 20) } else { "the second answer".to_string() };
            let done = ComputerMessage::Done { id, executed: None, refused: Some(refused) };
            socket.send(Message::Text(serde_json::to_string(&done).unwrap().into())).await.unwrap();
            answered += 1;
            if answered == 2 {
                break;
            }
        }
    });
    wait_until("the computer linked", || connected.host.state.connector.links.count() == 1);
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let large = chat.call("stats", json!({}));
    assert!(
        text(&large).contains("more than this host takes in one answer"),
        "{}",
        &text(&large)[..200.min(text(&large).len())]
    );
    assert_eq!(connected.host.state.connector.links.count(), 1, "the link stays");
    let next = chat.call("stats", json!({}));
    assert!(text(&next).contains("the second answer"), "{next}");
    runtime().block_on(answers).unwrap();
}

/// On a hosted connector, `preview` takes photos beside `tool` and `inputs`, as
/// ChatGPT passes files, and the preview of a `log` shows the attachment the
/// save adds. Photos inside `inputs` get a plain message.
#[test]
fn a_preview_shows_the_photos_a_save_attaches() {
    let hosted = athleticstandard::mcp::handler::tool_list(true, &Access::Full);
    let preview = hosted.iter().find(|tool| tool.name == "preview").unwrap();
    let schema = serde_json::to_value(&preview.input_schema).unwrap();
    assert!(schema["properties"]["photos"].is_object(), "{schema}");
    let meta = serde_json::to_value(&preview.meta).unwrap();
    assert_eq!(meta["openai/fileParams"], json!(["photos"]), "{meta}");
    let local = athleticstandard::mcp::handler::tool_list(false, &Access::Full);
    let schema = serde_json::to_value(&local.iter().find(|tool| tool.name == "preview").unwrap().input_schema).unwrap();
    assert!(schema["properties"].get("photos").is_none(), "only a hosted connector takes photos");

    let (connected, files) = photo_server();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let before = connected.copy_records(&id, RecordType::Attachment).len();
    let shown = chat.call(
        "preview",
        json!({ "tool": "log", "inputs": { "entry": "knee is sore 3/5" }, "photos": [photo(&format!("{files}/knee.png"), Some("knee.png"))] }),
    );
    assert_eq!(shown["isError"], false, "{shown}");
    assert!(shown["structuredContent"].to_string().contains("knee.png"), "{shown}");
    assert_eq!(connected.copy_records(&id, RecordType::Attachment).len(), before, "a preview saves nothing");
    let inside = chat.request(
        "tools/call",
        json!({ "name": "preview", "arguments": { "tool": "log", "inputs": { "entry": "knee", "photos": [] } } }),
    );
    assert!(inside.to_string().contains("beside tool and inputs"), "{inside}");
}

/// One person may link only so many computers at once, each with its own
/// record. Linking the same record again replaces its link and is not counted
/// (spec section 15.4).
#[test]
fn a_person_links_only_so_many_computers() {
    let connected = connector_host_with(|config| config.limits.computer_links_per_person = 1);
    let first = demo_record();
    let computer = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    let again = link_computer(&connected, "athlete-1", &first, Access::Full, PROTOCOL).unwrap();
    assert_eq!(computer.closed().map(|closed| closed.0), Some(4003), "the same record replaced its link");
    let folder = temporary("ath-host-second-computer-");
    let second = folder.join("athlete.ath.sqlite");
    drop(athleticstandard::store::Store::create(&second, Default::default()).unwrap());
    let refused = link_computer(&connected, "athlete-1", &second, Access::Full, PROTOCOL).err().unwrap();
    assert_eq!(refused.0, 4005, "{refused:?}");
    assert!(refused.1.contains("at most 1"), "{refused:?}");
    let theirs = link_computer(&connected, "athlete-2", &second, Access::Full, PROTOCOL).unwrap();
    again.stop();
    theirs.stop();
}

/// Only the app `ath mcp link` signs in with links a computer (spec section
/// 15.2). Another app of the same person has a good token for the host API, but
/// it cannot stand in for the computer and receive the record's chat calls.
#[test]
fn only_the_computer_app_links_a_computer() {
    let connected = connector_host();
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let other = connected.api_token("athlete-1", ATHLETE_APP);
    assert_eq!(link_status(&connected, &other), 403, "another app cannot link");
    assert_eq!(connected.host.state.connector.links.count(), 1, "the computer stays linked");
    let principal = connected.principal("athlete-1");
    let links = runtime().block_on(connected.host.state.directory.computer_links(&principal)).unwrap();
    assert_eq!(links.len(), 1, "nothing was recorded for the other app");
    computer.stop();

    // A host that names no computer app links no computer.
    let unnamed = connector_host_with(|config| config.connector.as_mut().unwrap().computer_client_id = None);
    assert_eq!(link_status(&unnamed, &unnamed.api_token("athlete-1", COMPUTER_APP)), 403);
    assert_eq!(unnamed.host.state.connector.links.count(), 0);
}

/// An app may call again before the athlete finishes the approval page, as an
/// app that opened the link does. Each call gives a link, and every link works
/// until the athlete uses one. Then none of the others work.
#[test]
fn every_approval_link_works_until_one_is_used() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let first = approval_link(&chat.call("stats", json!({})));
    let second = approval_link(&chat.call("records_list", json!({})));
    assert_ne!(first, second);
    approve(&first, "athlete-1", &[("level", "read-only")]);
    let stats = chat.call("stats", json!({}));
    assert_eq!(stats["isError"], false, "{stats}");
    assert!(text(&stats).ends_with("The copy on this host answered."), "{stats}");
    let mut browser = Browser::new("athlete-1");
    assert_eq!(browser.open(&second).status, 404, "the other link stops working once one is used");

    // An app that keeps asking keeps only its newest links.
    let mut other = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "other-app"), json!({}));
    let links: Vec<String> =
        (0..=ath_host::directory::LIVE_REQUESTS).map(|_| approval_link(&other.call("stats", json!({})))).collect();
    assert_eq!(Browser::new("athlete-1").open(&links[0]).status, 404, "the oldest link was dropped");
    assert_eq!(Browser::new("athlete-1").open(&links[1]).status, 200);
}

/// An app names itself in MCP, and nothing checks the name. The approval page
/// and the consent name the app as the sign-in provider knows it: the domain of
/// a client ID that is the address of the app's own description, or else the
/// client ID. The name the app gives itself is shown as its own claim.
#[test]
fn the_approval_names_the_app_as_the_sign_in_provider_knows_it() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let client = "https://chat.example/client.json";
    let mut chat =
        Chat::legacy_named(&connected.host.url, connected.chat_token("athlete-1", client), json!({}), "Claude");
    let link = approval_link(&chat.call("stats", json!({})));
    let page = Browser::new("athlete-1").open(&link);
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(!page.body.contains("Approve Claude"), "the page does not take the app's word for its name");
    assert!(!page.body.contains("the company that runs Claude"), "{}", page.body);
    assert!(page.body.contains("chat.example"), "{}", page.body);
    assert!(page.body.contains("calls itself"), "{}", page.body);
    approve(&link, "athlete-1", &[("level", "read-only")]);
    let principal = connected.principal("athlete-1");
    let consents = runtime().block_on(connected.host.state.directory.consents(&principal)).unwrap();
    assert_eq!(consents[0].app_name.as_deref(), Some("chat.example"), "the consent keeps the name the provider knows");
    let lines = ath_host::connector::pages::consent_lines(&connected.host.state.config, "chat.example");
    assert!(lines
        .iter()
        .any(|line| line.contains("the company that runs the app the sign-in provider knows as chat.example")));
    let sha = ath_host::directory::hex(&<sha2::Sha256 as sha2::Digest>::digest(lines.join("\n").as_bytes()));
    assert_eq!(consents[0].text_sha256, sha, "the consent's hash is of the text with the provider's name");
    assert_eq!(ath_host::connector::pages::verified_app("chat-app"), "chat-app");
}

/// The demo's workout. Erasing it removes 9 records: the workout and the
/// records that depend on it.
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";

/// Add a heart rate recording of the workout, as a wearable sync would.
/// Erasing the workout then removes it too.
fn add_workout_recording(record: &Path) {
    use athleticstandard::model::{Reading, ReadingValue, RecordActor, RecordData};
    use athleticstandard::store::recording::RecordingReadings;
    use athleticstandard::store::{Changes, NewRecord, Store};
    let id = "01890f3e-e7d3-7cc0-88c8-0000000000a1";
    let at = "2026-08-10T17:25:00.000Z";
    let data = json!({ "source_id": "01890f3e-e7d3-7cc0-88c8-000000000003", "received_at": "2026-08-10T18:00:00.000Z",
        "received_at_basis": "import_time", "quantity": "heart_rate", "unit": "bpm", "reading_kind": "instant",
        "start_at": at, "end_at": at, "input_start_timestamp": { "timestamp_text": at, "utc_offset_text": "Z",
        "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" },
        "window_ms": 1, "reading_count": 0, "workout_session_id": WORKOUT, "blocks": [] });
    let data = athleticstandard::json::parse(&data.to_string()).unwrap();
    let data = RecordData::decode(RecordType::DeviceRecording, &data).unwrap();
    let mut store = Store::open(record, Default::default()).unwrap();
    let mut recording = NewRecord::new(data, RecordActor::Athlete);
    recording.record_id = Some(id.into());
    let reading = Reading { offset_ms: 0, value: ReadingValue::Number(121.0), duration_ms: None };
    let recording_readings = vec![RecordingReadings { record_id: id.into(), readings: vec![reading] }];
    store.apply(Changes { creates: vec![recording], recording_readings, ..Changes::default() }).unwrap();
    store.close().unwrap();
}

/// The message that sends the erase itself, not a preview, to the computer.
fn erase_sent(text: &str) -> Option<Value> {
    let message: Value = serde_json::from_str(text).ok()?;
    (message["call"]["tool"] == "erase" && message["call"]["mode"] == "save").then_some(message)
}

/// The athlete confirms, in the hosted form, the list of what an erase
/// removes. The list's code goes with the erase to the linked computer, and
/// the command there erases only that list. So a recording of the workout
/// that arrives after the host last looked is not erased with it, on either
/// protocol (D403).
#[test]
fn a_hosted_erase_reaches_the_computer_with_the_list_the_athlete_confirmed() {
    for modern in [false, true] {
        let (connected, record, computer, _chat) = linked_and_approved(Timing::default());
        let (url, token) = (connected.host.url.clone(), connected.chat_token("athlete-1", "chat-app"));
        let forms = json!({ "elicitation": { "form": {} } });
        let mut chat = if modern { Chat::modern(&url, token, forms) } else { Chat::legacy(&url, token, forms) };
        chat.answer = json!({ "action": "accept", "content": { "id": WORKOUT } });
        let inputs = json!({ "record_id": WORKOUT, "revision": 1 });
        let erase = |chat: &mut Chat| -> (Value, String) {
            if !modern {
                let result = chat.call("erase", inputs.clone());
                let form = chat.asked.last().map(|asked| asked["message"].to_string()).unwrap_or_default();
                return (result, form);
            }
            let first = chat.call("erase", inputs.clone());
            assert_eq!(first["resultType"], "input_required", "{first}");
            let form = first["inputRequests"]["confirm"]["params"]["message"].to_string();
            let second = json!({ "name": "erase", "arguments": inputs.clone(),
                "inputResponses": { "confirm": chat.answer.clone() }, "requestState": first["requestState"].clone() });
            (chat.request("tools/call", second)["result"].clone(), form)
        };

        // The computer waits before it runs each call. The recording arrives
        // while the erase itself waits there.
        computer.slow_down(Duration::from_millis(1000));
        let (seen, path) = (computer.seen.clone(), record.clone());
        let meanwhile = std::thread::spawn(move || {
            wait_until("the erase reached the computer", || {
                seen.lock().unwrap().iter().any(|text| erase_sent(text).is_some())
            });
            add_workout_recording(&path);
        });
        let (refused, form) = erase(&mut chat);
        meanwhile.join().unwrap();
        assert!(form.contains("9 records and no files"), "modern {modern}: {form}");
        assert_eq!(refused["isError"], true, "modern {modern}: {refused}");
        assert!(text(&refused).contains("changed after the preview, so nothing was erased"), "{refused}");
        assert!(text(&refused).contains("10 records and no files"), "{refused}");
        assert_eq!(local_records(&record, RecordType::WorkoutSession), 1, "modern {modern}: nothing was erased");
        let sent = computer.seen.lock().unwrap().iter().find_map(|text| erase_sent(text)).unwrap();
        assert_eq!(sent["call"]["confirmation"], WORKOUT, "{sent}");
        assert_eq!(sent["call"]["confirmed_list"].as_str().map(str::len), Some(64), "{sent}");

        // A new form names the new list, and the erase removes it.
        computer.slow_down(Duration::ZERO);
        let (erased, form) = erase(&mut chat);
        assert!(form.contains("10 records and no files"), "modern {modern}: {form}");
        assert_eq!(erased["isError"], false, "modern {modern}: {erased}");
        assert_eq!(erased["structuredContent"]["erased_record_ids"].as_array().unwrap().len(), 10, "{erased}");
        assert_eq!(local_records(&record, RecordType::WorkoutSession), 0);
        computer.stop();
    }
}

// ---- Asking to open the approval link ----------------------------------------------------------

#[test]
fn an_app_that_opens_links_is_asked_to_open_the_approval_page() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let links = json!({ "elicitation": { "url": {} } });

    // MCP 2025-11-25: the host asks the app to open the link, and the result
    // carries it too.
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), links.clone());
    chat.answer = json!({ "action": "accept" });
    let first = chat.call("stats", json!({}));
    assert_eq!(chat.asked.len(), 1, "{first}");
    assert_eq!(chat.asked[0]["mode"], "url");
    let asked = chat.asked[0]["url"].as_str().unwrap().to_string();
    assert_eq!(asked, approval_link(&first));

    // MCP 2026-07-28: the result asks for input, and the call after the
    // athlete approved runs.
    let mut modern = Chat::modern(&connected.host.url, connected.chat_token("athlete-1", "modern-app"), links);
    let discover = modern.request("server/discover", json!({}));
    assert!(discover["result"]["supportedVersions"].as_array().unwrap().contains(&json!("2025-11-25")), "{discover}");
    let first = modern.request("tools/call", json!({ "name": "stats", "arguments": {} }))["result"].clone();
    assert_eq!(first["resultType"], "input_required", "{first}");
    let url = first["inputRequests"]["approve"]["params"]["url"].as_str().unwrap().to_string();
    approve(&url, "athlete-1", &[("level", "read-only")]);
    let answer = json!({ "approve": { "action": "accept" } });
    let done = modern.request("tools/call", json!({ "name": "stats", "arguments": {}, "inputResponses": answer }))
        ["result"]
        .clone();
    assert_eq!(done["isError"], false, "{done}");
    assert!(text(&done).ends_with("The copy on this host answered."), "{done}");
}

// ---- Views ---------------------------------------------------------------------------------

/// `/mcp` serves the same two pages as `ath mcp serve`, and the same tools
/// point to them (spec section 12.9).
#[test]
fn the_hosted_connector_serves_the_views_ath_mcp_serve_serves() {
    use athleticstandard::mcp::views::{View, MEDIA_TYPE};
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let views = json!({ "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": [MEDIA_TYPE] } } });

    // The pages hold no data, so an app the athlete has not approved yet may
    // read them. A page draws only a result the app was given.
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), views.clone());
    let listed = chat.request("resources/list", json!({}));
    let resources = listed["result"]["resources"].as_array().unwrap();
    let addresses: Vec<&str> = resources.iter().map(|resource| resource["uri"].as_str().unwrap()).collect();
    assert_eq!(addresses, View::ALL.map(View::uri), "{listed}");
    for view in View::ALL {
        let read = chat.request("resources/read", json!({ "uri": view.uri() }));
        let contents = &read["result"]["contents"][0];
        assert_eq!(contents["mimeType"], MEDIA_TYPE, "{read}");
        assert_eq!(contents["text"], view.html(), "the page is the one built into ath");
        assert!(contents["_meta"]["ui"].get("csp").is_none(), "the page asks for no outside origin");
    }
    let missing = chat.request("resources/read", json!({ "uri": "ui://ath/elsewhere.html" }));
    assert_eq!(missing["error"]["code"], -32002, "{missing}");
    let tools = chat.request("tools/list", json!({}));
    for tool in tools["result"]["tools"].as_array().unwrap() {
        let expected = match tool["name"].as_str().unwrap() {
            "records_list" => Some(View::Workouts.uri()),
            "series" | "recordings" => Some(View::Readings.uri()),
            _ => None,
        };
        assert_eq!(tool["_meta"]["ui"]["resourceUri"].as_str(), expected, "{tool}");
    }

    // An app on MCP 2026-07-28 learns of the views from server/discover, and
    // names the page in its request's header.
    let mut modern = Chat::modern(&connected.host.url, connected.chat_token("athlete-1", "modern-app"), views);
    let discover = modern.request("server/discover", json!({}));
    let capabilities = &discover["result"]["capabilities"];
    assert!(capabilities["resources"].is_object(), "{discover}");
    assert!(capabilities["extensions"]["io.modelcontextprotocol/ui"].is_object(), "{discover}");
    let read = modern.request("resources/read", json!({ "uri": View::Workouts.uri() }));
    assert_eq!(read["result"]["contents"][0]["text"], View::Workouts.html(), "{read}");
}

// ---- Stopping ---------------------------------------------------------------------------

/// When the host is told to stop, it takes no new connections and finishes the
/// requests it has (spec section 15.6). A chat call that waits on a linked
/// computer returns the computer's real result. Then chat event streams end,
/// the computer hears that the host is stopping, and the host writes down when
/// it last saw the computer, all before the host has stopped.
#[test]
fn a_stop_lets_running_chat_calls_finish() {
    let (connected, record, computer, chat) = linked_and_approved(Timing::default());
    computer.slow_down(Duration::from_millis(1500));
    // An app on MCP 2025-11-25 keeps an event stream open.
    let session = chat.session.clone().unwrap();
    let (address, token) = (format!("{}/mcp", connected.host.url), chat.token.clone());
    let stream = std::thread::spawn(move || {
        let response = ureq::get(&address)
            .set("Authorization", &format!("Bearer {token}"))
            .set("Accept", "text/event-stream")
            .set("Mcp-Session-Id", &session)
            .set("MCP-Protocol-Version", "2025-11-25")
            .call()
            .expect("the event stream opened");
        let mut body = String::new();
        let _ = std::io::Read::read_to_string(&mut response.into_reader(), &mut body);
    });
    let running = call_beside(&connected, &chat, "stats", json!({}));
    wait_until("the call reached the computer", || computer.calls.load(Ordering::SeqCst) == 1);

    connected.stop_host();
    let answered = running.join().unwrap();
    assert_eq!(answered["isError"], false, "{answered}");
    assert!(text(&answered).ends_with("The athlete's computer answered."), "{answered}");
    connected.wait_stopped(Duration::from_secs(30));
    stream.join().unwrap();
    let principal = connected.principal("athlete-1");
    let links = runtime().block_on(connected.host.state.directory.computer_links(&principal)).unwrap();
    let link = links.iter().find(|link| link.database_id == database_id(&record)).unwrap();
    assert!(link.last_seen_at > link.linked_at, "the host wrote down when it last saw the computer before it stopped");
    assert_eq!(computer.closed().map(|closed| closed.0), Some(1001), "the computer heard that the host is stopping");
}

// ---- Photos sent in a chat -----------------------------------------------------------------

/// A file server on this machine, as a chat app's file store, and a connector
/// host that may download from it over plain HTTP (a test-only setting).
fn photo_server() -> (Connected, String) {
    use axum::response::{IntoResponse, Redirect};
    use axum::routing::get;
    let photo = demo_photo();
    let mut big = demo_photo();
    big.resize(athleticstandard::mcp::files::MOST_BYTES as usize + 1, 0);
    // Just under the limit: about 34 MB on the link once in base64.
    let mut large = demo_photo();
    large.resize(athleticstandard::mcp::files::MOST_BYTES as usize - 4096, 0);
    let router = axum::Router::new()
        .route("/knee.png", get(move || async move { photo.clone() }))
        .route("/note.txt", get(|| async { "this is text" }))
        .route("/big.png", get(move || async move { big.clone() }))
        .route("/large.png", get(move || async move { large.clone() }))
        .route("/to-private", get(|| async { Redirect::to("https://10.0.0.1/photo.png").into_response() }))
        .route(
            "/hop/{step}",
            get(|axum::extract::Path(step): axum::extract::Path<u32>| async move {
                Redirect::to(&format!("/hop/{}", step + 1)).into_response()
            }),
        );
    let address = serve_router(router).to_string();
    let allowed = address.clone();
    let connected =
        connector_host_with(move |config| config.connector.as_mut().unwrap().test_photo_server = Some(allowed));
    (connected, format!("https://{address}"))
}

fn photo(url: &str, name: Option<&str>) -> Value {
    json!({ "download_url": url, "file_id": "file_123", "file_name": name })
}

/// A photo the athlete sent in a chat is saved with its own name, in the copy
/// on this host and on a linked computer. One from an address that is not
/// public, a redirect to one, too many redirects, too many bytes, or a type the
/// record does not take is refused, and nothing is saved (spec section 12.7).
#[test]
fn a_photo_sent_in_a_chat_is_attached_in_both_homes() {
    let (connected, files) = photo_server();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let before = connected.copy_records(&id, RecordType::Attachment).len();

    let refusals = [
        (photo("https://10.0.0.1/knee.png", None), "not a public address"),
        (photo(&format!("{files}/to-private"), None), "not a public address"),
        (photo(&format!("{files}/hop/0"), None), "redirected more than 3"),
        (photo(&format!("{files}/big.png"), None), "more than 25 MiB"),
        (photo(&format!("{files}/note.txt"), Some("note.txt")), "not a PNG, JPEG, WebP, or PDF"),
        (photo(&files.replace("https://", "http://"), None), "https://"),
    ];
    for (offered, expected) in refusals {
        let refused = chat.call("log", json!({ "entry": "knee is sore 3/5", "photos": [offered] }));
        assert_eq!(refused["isError"], true, "{refused}");
        assert!(text(&refused).contains(expected), "{expected}: {refused}");
        assert!(!text(&refused).contains("10.0.0.1"), "the message names no address: {refused}");
    }
    assert_eq!(connected.copy_records(&id, RecordType::Attachment).len(), before, "nothing was saved");

    let saved = chat.call(
        "log",
        json!({ "entry": "knee is sore 3/5", "photos": [photo(&format!("{files}/knee.png"), Some("knee.png"))] }),
    );
    assert_eq!(saved["isError"], false, "{saved}");
    let attachments = connected.copy_records(&id, RecordType::Attachment);
    assert_eq!(attachments.len(), before + 1);
    let added = attachments.iter().find(|record| record.data.to_value()["file_name"] == "knee.png");
    assert!(added.is_some(), "the file keeps its own name");
    let named_by_id =
        chat.call("log", json!({ "entry": "knee is sore 2/5", "photos": [photo(&format!("{files}/knee.png"), None)] }));
    assert_eq!(named_by_id["isError"], false, "{named_by_id}");
    let attachments = connected.copy_records(&id, RecordType::Attachment);
    assert!(attachments
        .iter()
        .any(|record| record.data.to_value()["file_name"].as_str().unwrap_or_default().starts_with("file_123")));

    // On a linked computer, the files reach the record there.
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let before = local_records(&record, RecordType::Attachment);
    let sent = chat.call(
        "log",
        json!({ "entry": "elbow is sore 2/5", "photos": [photo(&format!("{files}/knee.png"), Some("elbow.png"))] }),
    );
    assert_eq!(sent["isError"], false, "{sent}");
    assert!(text(&sent).ends_with("The athlete's computer answered."), "{sent}");
    assert_eq!(local_records(&record, RecordType::Attachment), before + 1, "the computer's record holds it");
    let large = chat.call(
        "log",
        json!({ "entry": "shin is sore 2/5", "photos": [photo(&format!("{files}/large.png"), Some("shin.png"))] }),
    );
    assert_eq!(large["isError"], false, "a file near the limit fits one message on the link: {large}");
    assert_eq!(local_records(&record, RecordType::Attachment), before + 2);
    let seen = computer.seen.lock().unwrap().join("\n");
    assert!(!seen.contains(&files), "the computer gets the bytes, not the chat app's address");
    computer.stop();
}

/// On the copy on the host, `correct` with photos adds them to the record, as
/// `ath correct --attachment` does. With chosen data, the app must be able to
/// add to `attachments_and_files` (D374).
#[test]
fn a_correction_on_the_copy_attaches_photos_only_with_the_attachments_category() {
    let (connected, files) = photo_server();
    let id = connected.host_copy("athlete-1");
    let mut full = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "full-app"), json!({}));
    let link = approval_link(&full.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "full")]);
    let logged = full.call("log", json!({ "entry": "knee is sore 3/5" }));
    let report = logged["structuredContent"]["records"][0].clone();
    let report_id = report["record_id"].as_str().unwrap().to_string();
    // Every category but the one for files.
    let shared: Vec<String> = athleticstandard::mcp::settings::shareable()
        .iter()
        .map(|category| category.as_str().to_string())
        .filter(|category| category != "attachments_and_files")
        .collect();

    let mut chosen = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chosen-app"), json!({}));
    let link = approval_link(&chosen.call("stats", json!({})));
    let mut choices: Vec<(&str, &str)> = vec![("level", "choose"), ("changes", "yes")];
    choices.extend(shared.iter().map(|category| ("share", category.as_str())));
    approve(&link, "athlete-1", &choices);
    let before = connected.copy_records(&id, RecordType::Attachment).len();
    let correction = |revision: u64| {
        json!({ "record_id": report_id, "revision": revision, "data": report["data"],
            "photos": [photo(&format!("{files}/knee.png"), Some("knee.png"))] })
    };
    // The chosen app cannot read the note, so it leaves it out, and the host
    // keeps it (D374).
    let mut without_note = correction(1);
    without_note["data"].as_object_mut().unwrap().remove("note");
    let refused = chosen.call("correct", without_note);
    assert_eq!(refused["isError"], true, "{refused}");
    assert!(text(&refused).contains("attachments_and_files"), "{refused}");
    assert_eq!(connected.copy_records(&id, RecordType::Attachment).len(), before, "nothing was saved");

    let saved = full.call("correct", correction(1));
    assert_eq!(saved["isError"], false, "{saved}");
    let attachments = connected.copy_records(&id, RecordType::Attachment);
    assert_eq!(attachments.len(), before + 1);
    let attachment = attachments.iter().find(|record| record.data.to_value()["file_name"] == "knee.png").unwrap();
    let corrected = connected.copy_records(&id, RecordType::AthleteReport);
    let corrected = corrected.iter().find(|record| record.record_id == report_id).unwrap();
    assert!(corrected.data.to_value()["attachment_ids"].to_string().contains(&attachment.record_id));
}

// ---- The athlete's own data --------------------------------------------------------------

fn unzipped(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut content).unwrap();
        files.insert(file.name().unwrap().to_string(), content);
    }
    files
}

/// The athlete downloads everything the host holds about them from the account
/// page: each record on the host as a package, and the host's own rows about
/// them (spec section 15.4).
#[test]
fn the_athlete_downloads_everything_the_host_holds_about_them() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, "athlete-1", &[("level", "read-only")]);
    chat.call("stats", json!({}));

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("/account/export"), "{}", account.body);
    let (status, media, bytes) = browser.download(&format!("{}/account/export", connected.host.url));
    assert_eq!((status, media.as_str()), (200, "application/zip"));
    let files = unzipped(&bytes);
    let record = files.get(&format!("records/{id}.zip")).expect("the record's package");
    assert!(unzipped(record).keys().any(|name| name.ends_with("manifest.json")), "a whole package");
    let data: Value = serde_json::from_slice(&files["directory.json"]).unwrap();
    assert_eq!(data["person"]["principal_id"], connected.principal("athlete-1"));
    assert_eq!(data["records"][0]["athlete_id"], id);
    assert_eq!(data["chat_app_approvals"].as_array().unwrap().len(), 1);
    assert_eq!(data["consents"].as_array().unwrap().len(), 1);
    assert!(data["audit_log"].as_array().unwrap().iter().any(|event| event["tool"] == "stats"), "{data}");
    // Someone else's download holds none of it.
    let mut stranger = Browser::new("athlete-2");
    stranger.open(&format!("{}/account", connected.host.url));
    let (_, _, theirs) = stranger.download(&format!("{}/account/export", connected.host.url));
    let theirs = unzipped(&theirs);
    assert_eq!(theirs.keys().collect::<Vec<_>>(), ["directory.json"]);
}

/// The athlete deletes one record, then the whole account, from the account
/// page. The host keeps a deletion record without health data, and nothing
/// else (spec section 15.4).
#[test]
fn the_athlete_deletes_a_record_and_then_the_account() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let data = connected.host.state.config.data_directory.clone();
    // A copy a restore kept.
    let replaced = data.join("athletes").join(format!("{id}.replaced-20261201T000000.000Z"));
    std::fs::create_dir_all(&replaced).unwrap();
    let folder = temporary("ath-host-own-computer-");
    let own = folder.join("athlete.ath.sqlite");
    drop(athleticstandard::store::Store::create(&own, Default::default()).unwrap());
    let computer = link_computer(&connected, "athlete-1", &own, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    let copy_database = runtime()
        .block_on(connected.host.state.storage.read(&id, |store| Ok(store.metadata().database_id.clone())))
        .unwrap();
    approve(&link, "athlete-1", &[("level", "full"), ("record", copy_database.as_str())]);
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("Delete this record") && account.body.contains("Delete my account"));
    let csrf = field(&account.body, "csrf");
    let unconfirmed = browser.post(
        &format!("{}/account/records/delete", connected.host.url),
        &[("csrf", &csrf), ("record", &copy_database)],
    );
    assert_eq!(unconfirmed.status, 400, "{}", unconfirmed.body);
    assert!(data.join("athletes").join(&id).exists(), "nothing was deleted");

    let deleted = browser.post(
        &format!("{}/account/records/delete", connected.host.url),
        &[("csrf", &csrf), ("record", &copy_database), ("confirm", "yes")],
    );
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(!data.join("athletes").join(&id).exists() && !replaced.exists(), "the record and its copies are gone");
    assert!(runtime().block_on(directory.athlete(&id)).unwrap().is_none());
    assert!(runtime().block_on(directory.chat_app_approvals(&principal)).unwrap().is_empty());
    assert!(runtime().block_on(directory.consents(&principal)).unwrap().is_empty());
    let deletions = runtime().block_on(directory.deletions()).unwrap();
    assert_eq!(deletions.len(), 1);
    assert_eq!((deletions[0].kind.as_str(), deletions[0].athlete_id.as_deref()), ("record", Some(id.as_str())));
    assert_eq!(deletions[0].database_id.as_deref(), Some(copy_database.as_str()));
    let expected = (chrono::Utc::now() + chrono::Duration::days(30)).to_rfc3339();
    assert_eq!(&deletions[0].backups_expire_at[..10], &expected[..10], "backups go after the retention setting");
    assert_eq!(runtime().block_on(directory.computer_links(&principal)).unwrap().len(), 1, "the other record stays");
    let state = connected.host.state.clone();
    let restored = runtime().block_on(ath_host::backup::restore_athlete(&state, &id, &demo_package_zip()));
    assert!(restored.is_err(), "a backup does not bring a deleted record back");

    let account = browser.open(&format!("{}/account", connected.host.url));
    let gone = browser.post(
        &format!("{}/account/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("confirm", "yes")],
    );
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert_eq!(computer.closed().map(|closed| closed.0), Some(4001), "the computer link was closed");
    assert!(runtime().block_on(directory.principal_by_id(&principal)).unwrap().is_none(), "the person is gone");
    assert!(runtime().block_on(directory.computer_links(&principal)).unwrap().is_empty());
    let deletions = runtime().block_on(directory.deletions()).unwrap();
    let kinds: Vec<&str> = deletions.iter().map(|deletion| deletion.kind.as_str()).collect();
    assert_eq!(kinds, ["record", "record", "account"]);
    let kept = serde_json::to_string(&deletions).unwrap();
    assert!(
        !kept.contains("Demo Athlete") && !kept.contains("athlete-1"),
        "a deletion record holds no personal data: {kept}"
    );
    let after = browser.get(&format!("{}/account", connected.host.url));
    assert_eq!(after.status, 303, "the page session ended with the account");
}

/// A connector host whose records are on a stand-in libSQL server folder, with
/// their photos in a stand-in bucket.
fn remote_connector_host() -> (Connected, Bucket, PathBuf) {
    let (bucket_url, bucket) = bucket_server();
    let server = temporary("ath-host-connector-server-");
    let connected = connector_host_with(|settings| {
        let data = settings.data_directory.clone();
        settings.storage =
            support::config(&data, Mode::LocalServer { server: &server, bucket: &bucket_url }, "-").storage;
    });
    (connected, bucket, server)
}

/// Make the directory refuse to delete this athlete's row, as a fault between
/// deleting a record's files and its rows does.
fn refuse_row_deletion(connected: &Connected, athlete_id: &str) {
    let sql = format!(
        "CREATE TRIGGER injected_failure BEFORE DELETE ON athletes WHEN OLD.resource_id = '{athlete_id}' BEGIN SELECT RAISE(ABORT, 'injected failure'); END"
    );
    runtime().block_on(connected.host.state.directory.db().execute(&sql, Vec::new())).unwrap();
}

fn allow_row_deletion(connected: &Connected) {
    let directory = connected.host.state.directory.db();
    runtime().block_on(directory.execute("DROP TRIGGER injected_failure", Vec::new())).unwrap();
}

/// The database ID of a copy on the host.
fn copy_database_id(connected: &Connected, id: &str) -> String {
    let storage = &connected.host.state.storage;
    runtime().block_on(storage.read(id, |store| Ok(store.metadata().database_id.clone()))).unwrap()
}

/// The fields of the account page's form whose button says `button` and that
/// names `value`, as a browser sends them.
fn form_fields(page: &str, button: &str, value: &str) -> Vec<(String, String)> {
    let form = page
        .split("<form ")
        .find(|form| form.contains(&format!(">{button}</button>")) && form.contains(&format!("value=\"{value}\"")))
        .unwrap_or_else(|| panic!("no form with {button} for {value} in {page}"));
    let mut fields = Vec::new();
    for input in form.split("<input ").skip(1) {
        let input = &input[..input.find('>').unwrap()];
        let hidden = input.contains("type=\"hidden\"") || input.contains("type=\"checkbox\"");
        let attribute = |name: &str| {
            let marker = format!("{name}=\"");
            input.find(&marker).map(|start| {
                let rest = &input[start + marker.len()..];
                rest[..rest.find('"').unwrap()].to_string()
            })
        };
        if let (true, Some(name), Some(value)) = (hidden, attribute("name"), attribute("value")) {
            fields.push((name, value));
        }
    }
    fields
}

fn post_fields(browser: &mut Browser, url: &str, fields: &[(String, String)]) -> PageReply {
    let pairs: Vec<(&str, &str)> = fields.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
    browser.post(url, &pairs)
}

/// A fault while the account is deleted: the page says which records are gone
/// and which are left, and never that nothing was changed. Deleting again
/// finishes it, with one deletion record for each record and one for the
/// account (spec section 15.4).
#[test]
fn a_fault_on_one_record_says_what_was_deleted_and_deleting_again_finishes() {
    let connected = connector_host();
    let first = connected.host_copy("athlete-1");
    let second = connected.host_copy("athlete-1");
    let directory = &connected.host.state.directory;
    let data = connected.host.state.config.data_directory.clone();
    refuse_row_deletion(&connected, &second);

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let csrf = field(&account.body, "csrf");
    let url = format!("{}/account/delete", connected.host.url);
    let failed = browser.post(&url, &[("csrf", &csrf), ("confirm", "yes")]);
    assert_eq!(failed.status, 500, "{}", failed.body);
    assert!(!failed.body.contains("Nothing was changed"), "{}", failed.body);
    let (done, left) = failed.body.split_once("Not finished").expect("the page names what is left");
    assert!(done.contains(&first) && !done.contains(&second), "{}", failed.body);
    assert!(left.contains(&second) && !left.contains(&first), "{}", failed.body);
    assert!(!data.join("athletes").join(&first).exists(), "the first record is gone");
    assert!(runtime().block_on(directory.athlete(&first)).unwrap().is_none());
    let kept = runtime().block_on(directory.deletions()).unwrap();
    assert_eq!(kept.len(), 1, "a deletion record only for what was deleted");
    assert_eq!(kept[0].athlete_id.as_deref(), Some(first.as_str()));

    // The account page offers to finish it, and finishing writes each
    // deletion record once.
    allow_row_deletion(&connected);
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert_eq!(account.status, 200, "{}", account.body);
    assert!(account.body.contains("Finish deleting"), "{}", account.body);
    let fields = form_fields(&account.body, "Finish deleting", "yes");
    let finished = post_fields(&mut browser, &url, &fields);
    assert_eq!(finished.status, 200, "{}", finished.body);
    let deletions = runtime().block_on(directory.deletions()).unwrap();
    let kinds: Vec<(&str, Option<&str>)> =
        deletions.iter().map(|deletion| (deletion.kind.as_str(), deletion.athlete_id.as_deref())).collect();
    assert_eq!(kinds, [("record", Some(first.as_str())), ("record", Some(second.as_str())), ("account", None)]);
    assert!(runtime().block_on(directory.all_athletes_of(&connected.principal("athlete-1"))).unwrap().is_empty());
}

/// A fault between deleting a record's files and its rows: the record stays
/// on the account page as a deletion to finish, a backup cannot bring it back,
/// and the athlete or a restart of the host finishes it.
#[test]
fn a_deletion_stopped_between_files_and_rows_is_finished_on_the_page_or_by_a_restart() {
    let connected = connector_host();
    let on_page = connected.host_copy("athlete-1");
    let by_restart = connected.host_copy("athlete-1");
    let state = connected.host.state.clone();
    let directory = &state.directory;
    let mut browser = Browser::new("athlete-1");
    let url = format!("{}/account/records/delete", connected.host.url);
    for id in [&on_page, &by_restart] {
        refuse_row_deletion(&connected, id);
        let account = browser.open(&format!("{}/account", connected.host.url));
        let fields = form_fields(&account.body, "Delete this copy", id);
        let mut fields = fields;
        fields.push(("confirm".into(), "yes".into()));
        let failed = post_fields(&mut browser, &url, &fields);
        assert_eq!(failed.status, 500, "{}", failed.body);
        assert!(!failed.body.contains("Nothing was changed"), "{}", failed.body);
        assert!(failed.body.contains("Not finished") && failed.body.contains(id.as_str()), "{}", failed.body);
        allow_row_deletion(&connected);
        let restored = runtime().block_on(ath_host::backup::restore_athlete(&state, id, &demo_package_zip()));
        let refused = restored.expect_err("a backup does not bring back a record that is being deleted");
        assert!(refused.message.contains("being deleted"), "{}", refused.message);
    }

    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("Finish deleting"), "{}", account.body);
    let fields = form_fields(&account.body, "Finish deleting", &on_page);
    let finished = post_fields(&mut browser, &url, &fields);
    assert_eq!(finished.status, 200, "{}", finished.body);
    assert!(runtime().block_on(directory.athlete(&on_page)).unwrap().is_none());

    // A restart finishes the other one, after the host starts to serve.
    let restarted = runtime().block_on(ath_host::start(state.config.clone())).unwrap();
    wait_until("the restart finishes the deletion", || {
        runtime().block_on(restarted.directory.open_deletions(None)).unwrap().is_empty()
    });
    let deletions = runtime().block_on(restarted.directory.deletions()).unwrap();
    let deleted: Vec<Option<&str>> = deletions.iter().map(|deletion| deletion.athlete_id.as_deref()).collect();
    assert_eq!(deleted, [Some(on_page.as_str()), Some(by_restart.as_str())]);
    assert!(runtime()
        .block_on(restarted.directory.all_athletes_of(&connected.principal("athlete-1")))
        .unwrap()
        .is_empty());
}

/// Deleting the account keeps a deletion record for each copy, a record that
/// is arriving from another host too.
#[test]
fn deleting_the_account_keeps_a_deletion_record_for_every_copy() {
    let connected = connector_host();
    let active = connected.host_copy("athlete-1");
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let created =
        call("POST", &format!("{}/v1/athletes", connected.host.url), &owner, Some(json!({ "incoming": true })), None);
    assert_eq!(created.status, 201, "{}", created.json);
    let arriving = created.json["athlete_id"].as_str().unwrap().to_string();
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let gone = browser.post(
        &format!("{}/account/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("confirm", "yes")],
    );
    assert_eq!(gone.status, 200, "{}", gone.body);
    let deletions = runtime().block_on(connected.host.state.directory.deletions()).unwrap();
    let mut records: Vec<&str> = deletions
        .iter()
        .filter(|deletion| deletion.kind == "record")
        .filter_map(|deletion| deletion.athlete_id.as_deref())
        .collect();
    records.sort();
    let mut expected = vec![active.as_str(), arriving.as_str()];
    expected.sort();
    assert_eq!(records, expected);
    assert_eq!(deletions.last().map(|deletion| deletion.kind.as_str()), Some("account"));
}

/// `ath-host report-access` for one day, as the operator runs it.
fn breach_report(state: &ath_host::api::Shared, day: &str) -> Vec<ath_host::report::Reached> {
    let from = ath_host::report::window_time(day, false).unwrap();
    let to = ath_host::report::window_time(day, true).unwrap();
    runtime().block_on(ath_host::report::report_access(state, &from, &to)).unwrap()
}

/// A host where coach-1 reads athlete-1's completed workouts through the
/// coach app: the host, the record's athlete ID, and the coach's principal ID.
fn a_coach_reads_a_record() -> (Connected, String, String) {
    let connected = connector_host_with(|config| config.sign_in.allowed_clients.push(COACH_APP.into()));
    let id = connected.host_copy("athlete-1");
    let url = |path: &str| format!("{}/v1/athletes/{id}{path}", connected.host.url);
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let access = json!([{ "category": "completed_workouts", "detail": "summary", "operations": ["read"],
        "window_start": "2000-01-01" }]);
    let offer =
        call("POST", &url("/grant-offers"), &owner, Some(json!({ "client_id": COACH_APP, "access": access })), None);
    assert_eq!(offer.status, 201, "{}", offer.json);
    let coach = connected.api_token("coach-1", COACH_APP);
    let accept = format!("{}/v1/grant-offers/accept", connected.host.url);
    let accepted = call("POST", &accept, &coach, Some(json!({ "code": offer.json["code"] })), None);
    assert_eq!(accepted.status, 200, "{}", accepted.json);
    let read = call("GET", &url("/shared/records"), &coach, None, None);
    assert_eq!(read.status, 200, "{}", read.json);
    assert!(!read.json["records"].as_array().unwrap().is_empty(), "the coach read something: {}", read.json);
    let coach_id = connected.principal("coach-1");
    (connected, id, coach_id)
}

/// A coach's reads stay in the breach report after the coach deletes their
/// account: the same reader for the same day, under the coach's ID, marked as
/// deleted. The host keeps no name or account row for the coach. The athlete
/// still sees the reads in the record's access log. When the athlete then
/// deletes the record, its read counts stay for the report too.
#[test]
fn reads_stay_in_the_breach_report_after_the_reader_or_the_record_is_deleted() {
    let (connected, id, coach_id) = a_coach_reads_a_record();
    let url = |path: &str| format!("{}/v1/athletes/{id}{path}", connected.host.url);
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let reader = format!("person:{coach_id}");
    let state = connected.host.state.clone();
    let directory = &connected.host.state.directory;
    let today = ath_host::directory::now()[..10].to_string();
    let before = breach_report(&state, &today);
    let row = before.iter().find(|row| row.athlete == id).unwrap_or_else(|| panic!("{before:?}"));
    assert!(row.readers.contains(&reader), "{row:?}");
    assert!(row.categories.contains("completed_workouts"), "{row:?}");

    let mut browser = Browser::new("coach-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let gone = browser.post(
        &format!("{}/account/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("confirm", "yes")],
    );
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(
        runtime().block_on(directory.principal_by_id(&coach_id)).unwrap().is_none(),
        "the coach's name and account row are gone"
    );
    let deleted_reader = format!("{reader} (account deleted)");
    let after = breach_report(&state, &today);
    let row = after.iter().find(|row| row.athlete == id).unwrap_or_else(|| panic!("{after:?}"));
    assert!(row.readers.contains(&deleted_reader), "the same reader, marked as deleted: {row:?}");
    assert!(row.categories.contains("completed_workouts"), "{row:?}");
    assert!(!ath_host::report::render(&after).contains("coach-1"), "the report names nobody");
    let log = call("GET", &url("/access-log"), &owner, None, None);
    assert_eq!(log.status, 200, "{}", log.json);
    assert!(log.json.to_string().contains(&coach_id), "the athlete still sees the coach's reads: {}", log.json);

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let deleted = browser.post(
        &format!("{}/account/records/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("athlete", &id), ("confirm", "yes")],
    );
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(runtime().block_on(directory.athlete(&id)).unwrap().is_none(), "the record is deleted");
    let last = breach_report(&state, &today);
    let row = last.iter().find(|row| row.athlete == id).unwrap_or_else(|| panic!("{last:?}"));
    assert_eq!(row.owner, "deleted", "{row:?}");
    assert!(row.readers.contains(&deleted_reader) && row.categories.contains("completed_workouts"), "{row:?}");
}

/// The account download lists the read counts of a record the athlete
/// deleted, because the host keeps them (spec section 15.4): a coach reads,
/// the athlete deletes the record, and the download still has the coach's
/// reads, marked as reads of a deleted record.
#[test]
fn the_download_keeps_the_reads_of_a_deleted_record() {
    let (connected, id, coach_id) = a_coach_reads_a_record();
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let deleted = browser.post(
        &format!("{}/account/records/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("athlete", &id), ("confirm", "yes")],
    );
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    let directory = &connected.host.state.directory;
    let kept = runtime().block_on(directory.reads_of_deleted_records(&connected.principal("athlete-1"))).unwrap();
    assert!(kept.iter().any(|(athlete, entry)| *athlete == id && entry.recipient_id == coach_id), "{kept:?}");
    let (status, _, bytes) = browser.download(&format!("{}/account/export", connected.host.url));
    assert_eq!(status, 200);
    let files = unzipped(&bytes);
    let data: Value = serde_json::from_slice(&files["directory.json"]).unwrap();
    let reads = data["reads"].as_array().unwrap();
    let coach_read = reads.iter().find(|entry| entry["athlete_id"] == id && entry["read"]["recipient_id"] == coach_id);
    let coach_read = coach_read.unwrap_or_else(|| panic!("the coach's reads of the deleted record: {data}"));
    assert_eq!(coach_read["read"]["category"], "completed_workouts", "{coach_read}");
    assert_eq!(coach_read["record_deleted"], true, "{coach_read}");
    assert!(data["records"].as_array().unwrap().iter().all(|record| record["athlete_id"] != id), "{data}");
}

/// With libSQL storage, a photo list that cannot be read stops the deletion
/// before the database goes, so no photo is left without its record. The
/// deletion finishes once the list can be read. The list is read from the
/// server database, so a record at an older SQL step can be deleted too
/// (D410).
#[test]
fn a_photo_list_that_cannot_be_read_stops_the_deletion_before_the_database() {
    let (connected, bucket, server) = remote_connector_host();
    let id = connected.host_copy("athlete-1");
    let data = connected.host.state.config.data_directory.clone();
    let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
    assert_eq!(bucket.objects.lock().unwrap().len(), 1, "the demo record's photo is in the bucket");
    // The server database's photo entry cannot be read.
    let working = data.join("working").join(&id);
    let photo_entries: Vec<(String, i64, String)> = {
        let server_database = rusqlite::Connection::open(&database).unwrap();
        let mut statement = server_database
            .prepare("SELECT record_id, revision, record_json FROM record_revisions WHERE record_type = 'attachment'")
            .unwrap();
        let entries =
            statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(Result::unwrap);
        entries.collect()
    };
    assert_eq!(photo_entries.len(), 1, "the demo record has one photo entry");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("UPDATE record_revisions SET record_json = '{}' WHERE record_type = 'attachment'")
        .unwrap();

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let csrf = field(&account.body, "csrf");
    let url = format!("{}/account/records/delete", connected.host.url);
    let record = copy_database_id(&connected, &id);
    let failed = browser.post(&url, &[("csrf", &csrf), ("record", &record), ("confirm", "yes")]);
    assert_eq!(failed.status, 500, "{}", failed.body);
    assert!(!failed.body.contains("Nothing was changed"), "{}", failed.body);
    assert!(database.exists(), "the database stays while its photos cannot be listed");
    assert_eq!(bucket.objects.lock().unwrap().len(), 1, "the photo stays");

    // Once the list can be read, finishing removes everything.
    let server_database = rusqlite::Connection::open(&database).unwrap();
    for (record_id, revision, record_json) in &photo_entries {
        server_database
            .execute(
                "UPDATE record_revisions SET record_json = ?3 WHERE record_id = ?1 AND revision = ?2",
                rusqlite::params![record_id, revision, record_json],
            )
            .unwrap();
    }
    drop(server_database);
    let account = browser.open(&format!("{}/account", connected.host.url));
    let fields = form_fields(&account.body, "Finish deleting", &id);
    let finished = post_fields(&mut browser, &url, &fields);
    assert_eq!(finished.status, 200, "{}", finished.body);
    assert!(!database.exists(), "the server's database is gone");
    assert!(bucket.objects.lock().unwrap().is_empty(), "every photo is gone");
    assert!(!working.exists());
}

/// A deletion withdraws the record's chat app approvals and unlinks its
/// computer before it deletes any part of the record. So when it stops
/// partway, a chat app reaches nothing, even while the computer is on, and the
/// computer cannot link the record again (spec section 15.4).
#[test]
fn a_deletion_that_stops_partway_has_withdrawn_the_approvals_and_unlinked_the_computer() {
    let (connected, _bucket, server) = remote_connector_host();
    let id = connected.host_copy("athlete-1");
    let record = demo_record();
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let read = text(&chat.call("stats", json!({})));
    assert!(!read.contains("nothing was read"), "the app reads the record: {read}");
    // The photo list cannot be read, so the deletion stops before the database.
    let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
    let server_database = rusqlite::Connection::open(&database).unwrap();
    let photo_json: String = server_database
        .query_row("SELECT record_json FROM record_revisions WHERE record_type = 'attachment'", [], |row| row.get(0))
        .unwrap();
    server_database
        .execute_batch("UPDATE record_revisions SET record_json = '{}' WHERE record_type = 'attachment'")
        .unwrap();

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let mut fields = form_fields(&account.body, "Delete this copy", &id);
    fields.push(("confirm".into(), "yes".into()));
    let url = format!("{}/account/records/delete", connected.host.url);
    let failed = post_fields(&mut browser, &url, &fields);
    assert_eq!(failed.status, 500, "{}", failed.body);
    assert!(database.exists(), "the deletion stopped before the database");

    let stopped = text(&chat.call("stats", json!({})));
    assert!(stopped.contains("nothing was read or saved"), "the chat app reaches nothing: {stopped}");
    assert_eq!(computer.closed().map(|closed| closed.0), Some(4001), "the computer link was closed");
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    let in_force = runtime().block_on(directory.chat_app_approvals_for(&principal, "chat-app")).unwrap();
    assert!(in_force.is_empty(), "no approval is in force: {in_force:?}");
    let links = runtime().block_on(directory.computer_links(&principal)).unwrap();
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].unlinked_by.as_deref(), Some("deletion"), "{links:?}");
    let again = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL);
    assert_eq!(again.err().map(|refused| refused.0), Some(4001), "the computer cannot link the record again");

    // Finishing deletes the withdrawn approvals and consents, and the link
    // stays unlinked.
    server_database
        .execute("UPDATE record_revisions SET record_json = ?1 WHERE record_type = 'attachment'", [&photo_json])
        .unwrap();
    drop(server_database);
    let finished = post_fields(&mut browser, &url, &fields);
    assert_eq!(finished.status, 200, "{}", finished.body);
    assert!(!database.exists(), "the server's database is gone");
    assert!(runtime().block_on(directory.chat_app_approvals(&principal)).unwrap().is_empty());
    assert!(runtime().block_on(directory.consents(&principal)).unwrap().is_empty());
    let links = runtime().block_on(directory.computer_links(&principal)).unwrap();
    assert!(links.len() == 1 && links[0].unlinked_by.as_deref() == Some("deletion"), "{links:?}");
}

/// Make the directory refuse to delete any athlete row.
fn refuse_every_row_deletion(connected: &Connected) {
    let sql =
        "CREATE TRIGGER injected_failure BEFORE DELETE ON athletes BEGIN SELECT RAISE(ABORT, 'injected failure'); END";
    runtime().block_on(connected.host.state.directory.db().execute(sql, Vec::new())).unwrap();
}

/// Sending the delete form again with only the record's database ID finishes
/// a copy's deletion that stopped partway, as Finish deleting does. When two
/// unfinished deletions have that database ID, it finishes neither and points
/// to Finish deleting.
#[test]
fn the_form_with_only_the_record_finishes_a_copy_deletion_that_stopped() {
    let connected = connector_host();
    let directory = &connected.host.state.directory;
    let id = connected.host_copy("athlete-1");
    let record = copy_database_id(&connected, &id);
    refuse_row_deletion(&connected, &id);
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let csrf = field(&account.body, "csrf");
    let url = format!("{}/account/records/delete", connected.host.url);
    let form = [("csrf", csrf.as_str()), ("record", record.as_str()), ("confirm", "yes")];
    let failed = browser.post(&url, &form);
    assert_eq!(failed.status, 500, "{}", failed.body);
    allow_row_deletion(&connected);
    let finished = browser.post(&url, &form);
    assert_eq!(finished.status, 200, "{}", finished.body);
    assert!(runtime().block_on(directory.open_deletions(None)).unwrap().is_empty());
    let deletions = runtime().block_on(directory.deletions()).unwrap();
    let deleted: Vec<Option<&str>> = deletions.iter().map(|deletion| deletion.athlete_id.as_deref()).collect();
    assert_eq!(deleted, [Some(id.as_str())]);

    // Two copies of one record, whose deletions both stopped.
    let first = connected.host_copy("athlete-1");
    let second = connected.host_copy("athlete-1");
    let data = connected.host.state.config.data_directory.clone();
    std::fs::remove_dir_all(data.join("athletes").join(&second)).unwrap();
    copy_folder(&data.join("athletes").join(&first), &data.join("athletes").join(&second));
    let shared = copy_database_id(&connected, &first);
    refuse_every_row_deletion(&connected);
    for copy in [&first, &second] {
        let account = browser.open(&format!("{}/account", connected.host.url));
        let mut fields = form_fields(&account.body, "Delete this copy", copy);
        fields.push(("confirm".into(), "yes".into()));
        let failed = post_fields(&mut browser, &url, &fields);
        assert_eq!(failed.status, 500, "{}", failed.body);
    }
    allow_row_deletion(&connected);
    let unclear = browser.post(&url, &[("csrf", &csrf), ("record", &shared), ("confirm", "yes")]);
    assert_eq!(unclear.status, 400, "{}", unclear.body);
    assert!(unclear.body.contains("Finish deleting"), "{}", unclear.body);
    assert_eq!(runtime().block_on(directory.open_deletions(None)).unwrap().len(), 2, "both are left to finish");
}

/// `count` copies of one record on the host, each with its own athlete ID, as
/// a restore or a move can leave them, oldest first, and their database ID.
fn copies_of_one_record(connected: &Connected, count: usize) -> (Vec<String>, String) {
    let data = connected.host.state.config.data_directory.clone();
    let first = connected.host_copy("athlete-1");
    let mut copies = vec![first.clone()];
    for _ in 1..count {
        let other = connected.host_copy("athlete-1");
        let folder = data.join("athletes").join(&other);
        std::fs::remove_dir_all(&folder).unwrap();
        copy_folder(&data.join("athletes").join(&first), &folder);
        copies.push(other);
    }
    let shared = copy_database_id(connected, &first);
    for copy in &copies {
        assert_eq!(copy_database_id(connected, copy), shared);
    }
    (copies, shared)
}

/// Send the account page's delete form for one copy, ticked.
fn delete_copy(connected: &Connected, browser: &mut Browser, copy: &str) -> PageReply {
    let account = browser.open(&format!("{}/account", connected.host.url));
    let mut fields = form_fields(&account.body, "Delete this copy", copy);
    fields.push(("confirm".into(), "yes".into()));
    post_fields(browser, &format!("{}/account/records/delete", connected.host.url), &fields)
}

/// A copy whose deletion stopped while another copy of the same record stayed
/// keeps that record's approvals and computer link. Once the other copy is
/// deleted and a computer links the record, the account page lists the record
/// on the computer. Its form names only the record, and it deletes what the
/// page lists: the record's approvals and the computer's link. The stopped
/// copy deletion stays to finish, and the answer does not say that another
/// copy keeps the approvals.
#[test]
fn the_form_with_only_the_record_deletes_the_record_the_page_lists_before_a_stopped_copy() {
    let connected = connector_host();
    let directory = &connected.host.state.directory;
    let (copies, shared) = copies_of_one_record(&connected, 2);
    let (stopped, other) = (&copies[0], &copies[1]);
    let principal = connected.principal("athlete-1");
    let mut browser = Browser::new("athlete-1");
    refuse_row_deletion(&connected, stopped);
    let failed = delete_copy(&connected, &mut browser, stopped);
    assert_eq!(failed.status, 500, "{}", failed.body);
    allow_row_deletion(&connected);
    let deleted = delete_copy(&connected, &mut browser, other);
    assert_eq!(deleted.status, 200, "{}", deleted.body);

    // A computer links the record, and a chat app is approved for it.
    let record = demo_record();
    assert_eq!(database_id(&record), shared);
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let read = text(&chat.call("stats", json!({})));
    assert!(!read.contains("nothing was read"), "the app reads the record on the computer: {read}");

    let account = browser.open(&format!("{}/account", connected.host.url));
    let mut fields = form_fields(&account.body, "Delete this record", &shared);
    assert!(!fields.iter().any(|(name, _)| name == "athlete"), "the form names only the record: {fields:?}");
    fields.push(("confirm".into(), "yes".into()));
    let gone = post_fields(&mut browser, &format!("{}/account/records/delete", connected.host.url), &fields);
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(gone.body.contains("The record is deleted"), "{}", gone.body);
    assert!(!gone.body.contains("another copy"), "{}", gone.body);
    let links = runtime().block_on(directory.computer_links(&principal)).unwrap();
    assert!(links.len() == 1 && links[0].unlinked_by.as_deref() == Some("deletion"), "{links:?}");
    assert!(runtime().block_on(directory.chat_app_approvals(&principal)).unwrap().is_empty());
    assert_eq!(computer.closed().map(|closed| closed.0), Some(4001), "the computer link was closed");
    let open = runtime().block_on(directory.open_deletions(Some(&principal))).unwrap();
    let left: Vec<Option<&str>> = open.iter().map(|request| request.athlete_id.as_deref()).collect();
    assert_eq!(left, [Some(stopped.as_str())], "the stopped copy deletion is still to finish");
}

/// Finishing a copy deletion that began while another copy of the same record
/// stayed says that the approvals and links stay for another copy only while
/// such a copy is still on the host.
#[test]
fn a_finished_copy_deletion_says_the_approvals_stay_only_while_another_copy_stays() {
    let connected = connector_host();
    let (copies, _) = copies_of_one_record(&connected, 3);
    let (early, late, other) = (&copies[0], &copies[1], &copies[2]);
    let mut browser = Browser::new("athlete-1");
    refuse_every_row_deletion(&connected);
    for copy in [early, late] {
        let failed = delete_copy(&connected, &mut browser, copy);
        assert_eq!(failed.status, 500, "{}", failed.body);
    }
    allow_row_deletion(&connected);
    let url = format!("{}/account/records/delete", connected.host.url);
    let kept = "Its approvals and links stay, because another copy of the same record is still on this host.";

    let account = browser.open(&format!("{}/account", connected.host.url));
    let finished = post_fields(&mut browser, &url, &form_fields(&account.body, "Finish deleting", early));
    assert_eq!(finished.status, 200, "{}", finished.body);
    assert!(finished.body.contains(kept), "another copy stays: {}", finished.body);

    let deleted = delete_copy(&connected, &mut browser, other);
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(deleted.body.contains("The record is deleted"), "{}", deleted.body);

    let account = browser.open(&format!("{}/account", connected.host.url));
    let finished = post_fields(&mut browser, &url, &form_fields(&account.body, "Finish deleting", late));
    assert_eq!(finished.status, 200, "{}", finished.body);
    assert!(finished.body.contains("This host no longer holds this copy."), "{}", finished.body);
    assert!(!finished.body.contains("is still on this host"), "no other copy stays: {}", finished.body);
}

/// A stand-in bucket whose deletes wait while `hold` is set, so a test can
/// look at the host while a deletion waits for the bucket.
#[derive(Clone, Default)]
struct HeldBucket {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    hold: Arc<AtomicBool>,
    /// How many deletes have waited.
    waited: Arc<AtomicUsize>,
}

fn held_bucket_server() -> (String, HeldBucket) {
    use axum::extract::{Path as UrlPath, State};
    use axum::http::StatusCode;
    async fn put(
        State(bucket): State<HeldBucket>,
        UrlPath(key): UrlPath<String>,
        body: axum::body::Bytes,
    ) -> StatusCode {
        bucket.objects.lock().unwrap().insert(key, body.to_vec());
        StatusCode::OK
    }
    async fn get_object(
        State(bucket): State<HeldBucket>,
        UrlPath(key): UrlPath<String>,
    ) -> Result<Vec<u8>, StatusCode> {
        bucket.objects.lock().unwrap().get(&key).cloned().ok_or(StatusCode::NOT_FOUND)
    }
    async fn remove(State(bucket): State<HeldBucket>, UrlPath(key): UrlPath<String>) -> StatusCode {
        if bucket.hold.load(Ordering::SeqCst) {
            bucket.waited.fetch_add(1, Ordering::SeqCst);
            while bucket.hold.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        bucket.objects.lock().unwrap().remove(&key);
        StatusCode::NO_CONTENT
    }
    let bucket = HeldBucket::default();
    let router = axum::Router::new()
        .route("/test-bucket/{*key}", axum::routing::get(get_object).put(put).delete(remove))
        .with_state(bucket.clone());
    (format!("http://{}", serve_router(router)), bucket)
}

/// A connector host whose records are on a stand-in libSQL server folder, with
/// their photos in a bucket whose deletes can be held.
fn held_connector_host() -> (Connected, HeldBucket) {
    let (bucket_url, bucket) = held_bucket_server();
    let server = temporary("ath-host-connector-server-");
    let connected = connector_host_with(|settings| {
        let data = settings.data_directory.clone();
        settings.storage =
            support::config(&data, Mode::LocalServer { server: &server, bucket: &bucket_url }, "-").storage;
    });
    (connected, bucket)
}

/// A record only on a linked computer, with a chat app approved for it.
fn linked_and_approved_record(connected: &Connected, subject: &str) -> (PathBuf, Computer, Chat) {
    let record = empty_record();
    let computer = link_computer(connected, subject, &record, Access::Full, PROTOCOL).unwrap();
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token(subject, "chat-app"), json!({}));
    let link = approval_link(&chat.call("stats", json!({})));
    approve(&link, subject, &[("level", "full"), ("record", database_id(&record).as_str())]);
    let read = text(&chat.call("stats", json!({})));
    assert!(!read.contains("nothing was read"), "the app reads the record on the computer: {read}");
    (record, computer, chat)
}

/// Deleting the account ends the approvals and the computer link of every
/// record before it deletes any part of any record. So while the bucket holds
/// up the photo of the first record, the record on a linked computer, whose
/// turn comes later, is unlinked already, and its chat app reaches nothing.
#[test]
fn deleting_the_account_ends_every_record_s_approvals_and_link_before_any_photo() {
    let (connected, bucket) = held_connector_host();
    connected.host_copy("athlete-1");
    assert_eq!(bucket.objects.lock().unwrap().len(), 1, "the copy's photo is in the bucket");
    let (record, computer, mut chat) = linked_and_approved_record(&connected, "athlete-1");
    let on_computer = database_id(&record);
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let csrf = field(&account.body, "csrf");
    let url = format!("{}/account/delete", connected.host.url);
    bucket.hold.store(true, Ordering::SeqCst);
    let deleting = std::thread::spawn(move || browser.post(&url, &[("csrf", &csrf), ("confirm", "yes")]));
    wait_until("the copy's photo waits for the bucket", || bucket.waited.load(Ordering::SeqCst) > 0);
    let open = runtime().block_on(directory.open_deletions(Some(&principal))).unwrap();
    let links = runtime().block_on(directory.computer_links(&principal)).unwrap();
    let in_force = runtime().block_on(directory.chat_app_approvals_for(&principal, "chat-app")).unwrap();
    let photos = bucket.objects.lock().unwrap().len();
    let reached = text(&chat.call("stats", json!({})));
    let closed = computer.closed();
    bucket.hold.store(false, Ordering::SeqCst);
    let gone = deleting.join().unwrap();

    let waiting = |request: &ath_host::directory::DeletionRequest| {
        request.athlete_id.is_none() && request.database_id.as_deref() == Some(on_computer.as_str())
    };
    assert!(open.iter().any(waiting), "the record on the computer waits for its turn: {open:?}");
    assert_eq!(photos, 1, "the copy's photo is not deleted yet");
    assert!(links.len() == 1 && links[0].unlinked_by.as_deref() == Some("deletion"), "{links:?}");
    assert!(in_force.is_empty(), "no approval is in force: {in_force:?}");
    assert!(reached.contains("nothing was read or saved"), "the chat app reaches nothing: {reached}");
    assert_eq!(closed.map(|closed| closed.0), Some(4001), "the computer link was closed");
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(bucket.objects.lock().unwrap().is_empty(), "every photo is gone");
}

/// A host that starts with unfinished deletions ends the approvals and the
/// computer link of each of them before it deletes any record's photos. So an
/// account deletion that stopped after its requests were saved does not leave
/// its record reachable while the host waits on another person's photos.
///
/// It does not run on Windows. It starts a second host in this test program
/// while the first one still holds the copy's server database open, and
/// Windows does not delete a file that is open. A real host starts only after
/// the last one stopped, because `ath-host` refuses a data folder in use.
#[test]
#[cfg_attr(windows, ignore = "the first host holds a file open that the restarted host deletes")]
fn a_host_start_ends_every_deletion_s_approvals_and_link_before_any_photo() {
    let (connected, bucket) = held_connector_host();
    let copy = connected.host_copy("athlete-2");
    let (record, computer, _chat) = linked_and_approved_record(&connected, "athlete-1");
    computer.stop();
    let state = connected.host.state.clone();
    let directory = &state.directory;
    let (principal, other) = (connected.principal("athlete-1"), connected.principal("athlete-2"));
    // Both deletions were saved, and the host stopped before either began.
    let copy_target = ath_host::directory::DeletionTarget {
        athlete_id: Some(copy.clone()),
        database_id: Some(copy_database_id(&connected, &copy)),
        shared_rows: true,
    };
    runtime().block_on(directory.request_deletions(&other, &[copy_target], false)).unwrap();
    let link_target = ath_host::directory::DeletionTarget {
        athlete_id: None,
        database_id: Some(database_id(&record)),
        shared_rows: true,
    };
    runtime().block_on(directory.request_deletions(&principal, &[link_target], true)).unwrap();

    bucket.hold.store(true, Ordering::SeqCst);
    let restarted = runtime().block_on(ath_host::start(state.config.clone())).unwrap();
    wait_until("the other person's photo waits for the bucket", || bucket.waited.load(Ordering::SeqCst) > 0);
    let links = runtime().block_on(restarted.directory.computer_links(&principal)).unwrap();
    let in_force = runtime().block_on(restarted.directory.chat_app_approvals_for(&principal, "chat-app")).unwrap();
    let photos = bucket.objects.lock().unwrap().len();
    bucket.hold.store(false, Ordering::SeqCst);
    wait_until("the restart finishes both deletions", || {
        runtime().block_on(restarted.directory.open_deletions(None)).unwrap().is_empty()
    });

    assert_eq!(photos, 1, "the other person's photo is not deleted yet");
    assert!(links.len() == 1 && links[0].unlinked_by.as_deref() == Some("deletion"), "{links:?}");
    assert!(in_force.is_empty(), "no approval is in force: {in_force:?}");
    assert!(runtime().block_on(restarted.directory.principal_by_id(&principal)).unwrap().is_none());
}

/// Deleting a copy also removes its photo uploads and staged writes that no
/// record used yet.
#[test]
fn deleting_a_copy_removes_its_uploads_and_staged_writes() {
    let (connected, bucket, server) = remote_connector_host();
    let id = connected.host_copy("athlete-1");
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let data = connected.host.state.config.data_directory.clone();
    let uploaded =
        send_bytes("POST", &format!("{}/v1/athletes/{id}/uploads", connected.host.url), &owner, &demo_photo());
    assert!(uploaded.json["upload_id"].is_string(), "{}", uploaded.json);
    let request = json!({ "record_type": "athlete_report", "data": report("With a photo."), "attachments": [uploaded.json["upload_id"]] });
    let saved =
        call("POST", &format!("{}/v1/athletes/{id}/records", connected.host.url), &owner, Some(request), Some("p-1"));
    assert_eq!(saved.status, 201, "{}", saved.json);
    let waiting =
        send_bytes("POST", &format!("{}/v1/athletes/{id}/uploads", connected.host.url), &owner, &demo_photo());
    assert!(waiting.json["upload_id"].is_string(), "{}", waiting.json);
    let staged = data.join("staging").join("writes").join(&id).join("0123456789abcdef0123456789abcdef");
    std::fs::create_dir_all(&staged).unwrap();
    std::fs::write(staged.join("request.json"), b"{}").unwrap();
    assert_eq!(bucket.objects.lock().unwrap().len(), 2);

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let record = copy_database_id(&connected, &id);
    let deleted = browser.post(
        &format!("{}/account/records/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("record", &record), ("confirm", "yes")],
    );
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(bucket.objects.lock().unwrap().is_empty(), "every photo is gone");
    assert!(!server.join(format!("{}.sqlite", id.replace('_', "-"))).exists());
    assert!(!data.join("working").join(&id).exists());
    assert!(!data.join("staging").join("uploads").join(&id).exists(), "the waiting upload is gone");
    assert!(!data.join("staging").join("writes").join(&id).exists(), "the staged write is gone");
}

/// Two copies of one record on the host, which have grown apart, are both in
/// the download. Each is deleted by its athlete ID. Deleting the first keeps
/// the chat app approval and the computer link the other still uses. Deleting
/// the last one deletes the approvals and consents, and marks the computer
/// link unlinked.
#[test]
fn two_copies_of_one_record_are_both_downloaded_and_deleted_one_at_a_time() {
    let connected = connector_host();
    let first = connected.host_copy("athlete-1");
    let second = connected.host_copy("athlete-1");
    let data = connected.host.state.config.data_directory.clone();
    // The second copy becomes a copy of the first record.
    let second_folder = data.join("athletes").join(&second);
    std::fs::remove_dir_all(&second_folder).unwrap();
    copy_folder(&data.join("athletes").join(&first), &second_folder);
    let shared = copy_database_id(&connected, &first);
    assert_eq!(copy_database_id(&connected, &second), shared);
    // A computer links the same record.
    let record = demo_record();
    assert_eq!(database_id(&record), shared);
    let computer = link_computer(&connected, "athlete-1", &record, Access::Full, PROTOCOL).unwrap();
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    for (id, note) in [(&first, "Only in the first copy."), (&second, "Only in the second copy.")] {
        let url = format!("{}/v1/athletes/{id}/records", connected.host.url);
        let saved = call(
            "POST",
            &url,
            &owner,
            Some(json!({ "record_type": "athlete_report", "data": report(note) })),
            Some(note),
        );
        assert_eq!(saved.status, 201, "{}", saved.json);
    }
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "read-only")]);

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let (status, _, bytes) = browser.download(&format!("{}/account/export", connected.host.url));
    assert_eq!(status, 200);
    let files = unzipped(&bytes);
    let holds = |id: &str, note: &str| {
        let package = unzipped(files.get(&format!("records/{id}.zip")).unwrap_or_else(|| panic!("no package of {id}")));
        package.values().any(|file| String::from_utf8_lossy(file).contains(note))
    };
    assert!(holds(&first, "Only in the first copy.") && !holds(&first, "Only in the second copy."));
    assert!(holds(&second, "Only in the second copy.") && !holds(&second, "Only in the first copy."));
    let listed: Value = serde_json::from_slice(&files["directory.json"]).unwrap();
    let listed: Vec<&str> =
        listed["records"].as_array().unwrap().iter().filter_map(|record| record["athlete_id"].as_str()).collect();
    assert!(listed.contains(&first.as_str()) && listed.contains(&second.as_str()), "{listed:?}");

    // The database ID alone does not say which copy to delete.
    let csrf = field(&account.body, "csrf");
    let url = format!("{}/account/records/delete", connected.host.url);
    let unclear = browser.post(&url, &[("csrf", &csrf), ("record", &shared), ("confirm", "yes")]);
    assert_eq!(unclear.status, 400, "{}", unclear.body);
    assert!(data.join("athletes").join(&first).exists() && second_folder.exists(), "nothing was deleted");
    let mut fields = form_fields(&account.body, "Delete this copy", &first);
    fields.push(("confirm".into(), "yes".into()));
    let deleted = post_fields(&mut browser, &url, &fields);
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    let directory = &connected.host.state.directory;
    assert!(runtime().block_on(directory.athlete(&first)).unwrap().is_none());
    assert!(runtime().block_on(directory.athlete(&second)).unwrap().is_some(), "the other copy stays");
    let principal = connected.principal("athlete-1");
    let approvals = runtime().block_on(directory.chat_app_approvals(&principal)).unwrap();
    assert_eq!(approvals.len(), 1, "the other copy keeps its approval");
    assert!(chat.call("stats", json!({}))["isError"] != json!(true), "the app still reads the record");
    let links = runtime().block_on(directory.computer_links(&principal)).unwrap();
    assert!(links.len() == 1 && links[0].unlinked_at.is_none(), "the computer stays linked: {links:?}");

    // The last copy takes the approvals, the consents, and the link with it.
    let account = browser.open(&format!("{}/account", connected.host.url));
    let mut fields = form_fields(&account.body, "Delete this copy", &second);
    fields.push(("confirm".into(), "yes".into()));
    let deleted = post_fields(&mut browser, &url, &fields);
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(runtime().block_on(directory.athlete(&second)).unwrap().is_none());
    assert!(runtime().block_on(directory.chat_app_approvals(&principal)).unwrap().is_empty());
    assert!(runtime().block_on(directory.consents(&principal)).unwrap().is_empty());
    let links = runtime().block_on(directory.computer_links(&principal)).unwrap();
    assert_eq!(links.len(), 1, "the link stays, unlinked, until the account is deleted: {links:?}");
    assert!(links[0].unlinked_at.is_some(), "{links:?}");
    assert_eq!(links[0].unlinked_by.as_deref(), Some("deletion"), "{links:?}");
    assert_eq!(computer.closed().map(|closed| closed.0), Some(4001), "the computer link was closed");
}

/// A copy that cannot be read or packed is named in the download, with a plain
/// reason and a notice at the top of the zip, and the rest is still there. A
/// copy arriving from another host is in it too, and so are the host's other
/// rows about the person, such as the apps of each copy.
#[test]
fn a_copy_that_cannot_be_read_is_named_in_the_download_beside_the_rest() {
    let connected = connector_host();
    let readable = connected.host_copy("athlete-1");
    let unreadable = connected.host_copy("athlete-1");
    let unpackable = connected.host_copy("athlete-1");
    let owner = connected.api_token("athlete-1", ATHLETE_APP);
    let created =
        call("POST", &format!("{}/v1/athletes", connected.host.url), &owner, Some(json!({ "incoming": true })), None);
    let arriving = created.json["athlete_id"].as_str().unwrap().to_string();
    let data = connected.host.state.config.data_directory.clone();
    std::fs::remove_file(data.join("athletes").join(&unreadable).join("athlete.ath.sqlite")).unwrap();
    let photos = data.join("athletes").join(&unpackable).join("attachments");
    for photo in std::fs::read_dir(&photos).unwrap() {
        std::fs::remove_file(photo.unwrap().path()).unwrap();
    }

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert_eq!(account.status, 200, "{}", account.body);
    assert!(account.body.contains("could not read") && account.body.contains(&unreadable), "{}", account.body);
    let (status, media, bytes) = browser.download(&format!("{}/account/export", connected.host.url));
    assert_eq!((status, media.as_str()), (200, "application/zip"));
    let files = unzipped(&bytes);
    assert!(files.contains_key(&format!("records/{readable}.zip")), "{:?}", files.keys());
    assert!(files.contains_key(&format!("records/{arriving}.zip")), "{:?}", files.keys());
    let notice =
        String::from_utf8(files.get("INCOMPLETE.txt").expect("a notice that the download is incomplete").clone())
            .unwrap();
    assert!(notice.contains(&unreadable) && notice.contains(&unpackable), "{notice}");
    let listed: Value = serde_json::from_slice(&files["directory.json"]).unwrap();
    assert_eq!(listed["complete"], false);
    let data_text = data.display().to_string();
    for id in [&unreadable, &unpackable] {
        let entry =
            listed["records"].as_array().unwrap().iter().find(|record| record["athlete_id"] == json!(id)).unwrap();
        let reason = entry["not_included"].as_str().expect("a reason");
        assert!(!reason.contains(&data_text) && !reason.contains('/'), "a reason names no path: {reason}");
        assert!(!notice.contains(&data_text), "{notice}");
    }
    let arriving_entry =
        listed["records"].as_array().unwrap().iter().find(|record| record["athlete_id"] == json!(arriving)).unwrap();
    assert_eq!(arriving_entry["state"], "staged");
    let apps = listed["rows"]["app_connections"].as_array().expect("the apps of each copy");
    assert!(
        apps.iter().any(|app| app["client_id"] == ATHLETE_APP && app["resource_id"] == json!(readable)),
        "{apps:?}"
    );
    assert!(listed["rows"]["page_sessions"].is_null(), "page sessions are not about the person's data");

    // The copy that cannot be read can still be deleted. The host did not
    // know which record it was, so the page does not say that its approvals
    // and links are gone.
    let mut fields = form_fields(&account.body, "Delete this copy", &unreadable);
    fields.push(("confirm".into(), "yes".into()));
    let deleted = post_fields(&mut browser, &format!("{}/account/records/delete", connected.host.url), &fields);
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(deleted.body.contains("could not read which record it was"), "{}", deleted.body);
    assert!(!deleted.body.contains("its approvals, or its links"), "{}", deleted.body);
}

/// With libSQL storage, a copy whose creation stopped after its athlete row
/// and its database were made has no record on the server. The host cannot
/// read it, and deleting it, and then the account, still finishes.
#[test]
fn a_copy_whose_creation_stopped_is_deleted_with_libsql_storage() {
    let (connected, _bucket, server) = remote_connector_host();
    connected.host_copy("athlete-1");
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    // The host saves the athlete row first, then makes the database, then
    // the record's tables, which failed here.
    let stopped = runtime().block_on(directory.create_athlete_in(&principal, None, "active")).unwrap().resource_id;
    let database = server.join(format!("{}.sqlite", stopped.replace('_', "-")));
    std::fs::write(&database, b"").unwrap();

    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("could not read") && account.body.contains(&stopped), "{}", account.body);
    let mut fields = form_fields(&account.body, "Delete this copy", &stopped);
    fields.push(("confirm".into(), "yes".into()));
    let deleted = post_fields(&mut browser, &format!("{}/account/records/delete", connected.host.url), &fields);
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert!(!database.exists(), "the empty database is gone");
    let left = runtime().block_on(directory.all_athletes_of(&principal)).unwrap();
    assert!(left.iter().all(|athlete| athlete.resource_id != stopped), "the athlete row is gone");

    let account = browser.open(&format!("{}/account", connected.host.url));
    let gone = browser.post(
        &format!("{}/account/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("confirm", "yes")],
    );
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(runtime().block_on(directory.principal_by_id(&principal)).unwrap().is_none(), "the account is gone");
}

/// `ath-host backup` leaves out a copy whose deletion stopped partway, and
/// backs up the rest. It makes no new copy of a record the athlete asked to
/// delete.
#[test]
fn a_backup_leaves_out_a_copy_whose_deletion_is_unfinished() {
    let connected = connector_host();
    let staying = connected.host_copy("athlete-1");
    let deleting = connected.host_copy("athlete-1");
    refuse_row_deletion(&connected, &deleting);
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let mut fields = form_fields(&account.body, "Delete this copy", &deleting);
    fields.push(("confirm".into(), "yes".into()));
    let failed = post_fields(&mut browser, &format!("{}/account/records/delete", connected.host.url), &fields);
    assert_eq!(failed.status, 500, "{}", failed.body);

    let output = temporary("ath-host-backups-");
    let backed_up = runtime().block_on(ath_host::backup::backup_all(&connected.host.state, &output)).unwrap();
    let ids: Vec<&str> = backed_up.iter().map(|backup| backup.athlete_id.as_str()).collect();
    assert_eq!(ids, [staying.as_str()]);
    assert!(!output.join(&deleting).exists(), "no backup of the copy being deleted");
}

/// Deleting the account of a person with a host copy and a linked computer of
/// the same record keeps one deletion record for the record and one for the
/// account. While the copy's deletion is unfinished, the account page offers
/// to finish it, and does not offer the record on the computer as another
/// one to delete.
#[test]
fn a_copy_and_its_linked_computer_leave_one_deletion_record() {
    let (connected, _record, _computer, _chat) = linked_and_approved(Timing::default());
    let principal = connected.principal("athlete-1");
    let directory = &connected.host.state.directory;
    let copies = runtime().block_on(directory.all_athletes_of(&principal)).unwrap();
    let copy = copies[0].resource_id.clone();
    let database_id = copy_database_id(&connected, &copy);
    refuse_row_deletion(&connected, &copy);
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let mut fields = form_fields(&account.body, "Delete this copy", &copy);
    fields.push(("confirm".into(), "yes".into()));
    let failed = post_fields(&mut browser, &format!("{}/account/records/delete", connected.host.url), &fields);
    assert_eq!(failed.status, 500, "{}", failed.body);
    let account = browser.open(&format!("{}/account", connected.host.url));
    assert!(account.body.contains("Finish deleting"), "{}", account.body);
    assert!(!account.body.contains(&format!("Record <code>{database_id}</code> on your computer")), "{}", account.body);

    allow_row_deletion(&connected);
    let gone = browser.post(
        &format!("{}/account/delete", connected.host.url),
        &[("csrf", &field(&account.body, "csrf")), ("confirm", "yes")],
    );
    assert_eq!(gone.status, 200, "{}", gone.body);
    let deletions = runtime().block_on(directory.deletions()).unwrap();
    let kept: Vec<(&str, Option<&str>, Option<&str>)> = deletions
        .iter()
        .map(|deletion| (deletion.kind.as_str(), deletion.athlete_id.as_deref(), deletion.database_id.as_deref()))
        .collect();
    assert_eq!(kept, [("record", Some(copy.as_str()), Some(database_id.as_str())), ("account", None, None)]);
}

/// When the host cannot list the person's records, the account page says so
/// instead of showing none.
#[test]
fn the_account_page_says_when_it_cannot_list_the_records() {
    let connected = connector_host();
    connected.host_copy("athlete-1");
    let mut browser = Browser::new("athlete-1");
    browser.open(&format!("{}/account", connected.host.url));
    let directory = connected.host.state.directory.db();
    runtime().block_on(directory.execute("ALTER TABLE athletes RENAME TO athletes_hidden", Vec::new())).unwrap();
    let account = browser.open(&format!("{}/account", connected.host.url));
    runtime().block_on(directory.execute("ALTER TABLE athletes_hidden RENAME TO athletes", Vec::new())).unwrap();
    assert!(account.body.contains("could not list your records"), "{}", account.body);
}

/// When the host withdraws an app's approval but then cannot stop a save that
/// waits on the copy, the page says the approval is withdrawn. It never says
/// that nothing was changed.
#[test]
fn a_withdrawal_that_cannot_reach_the_copy_says_the_approval_is_withdrawn() {
    let connected = connector_host();
    let id = connected.host_copy("athlete-1");
    let mut chat = Chat::legacy(&connected.host.url, connected.chat_token("athlete-1", "chat-app"), json!({}));
    approve(&approval_link(&chat.call("stats", json!({}))), "athlete-1", &[("level", "full")]);
    let database = connected.host.state.config.data_directory.join("athletes").join(&id).join("athlete.ath.sqlite");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TRIGGER injected_failure BEFORE UPDATE ON internal_access_state BEGIN SELECT RAISE(ABORT, 'injected failure'); END;")
        .unwrap();
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{}/account", connected.host.url));
    let fields = form_fields(&account.body, "Withdraw", "chat-app");
    let withdrawn = post_fields(&mut browser, &format!("{}/account/apps/withdraw", connected.host.url), &fields);
    assert!(!withdrawn.body.contains("Nothing was changed"), "{}", withdrawn.body);
    assert!(withdrawn.body.contains("withdrawn"), "{}", withdrawn.body);
    let approvals = runtime()
        .block_on(connected.host.state.directory.chat_app_approvals(&connected.principal("athlete-1")))
        .unwrap();
    assert!(approvals.iter().all(|approval| approval.withdrawn_at.is_some()), "the approval is withdrawn");
}

// ---- The page forms ----------------------------------------------------------------------

/// A browser sends the page's own origin with its forms, or `null` under some
/// privacy settings. Both are taken, with the session's form token. A form from
/// another site is refused (spec section 15.5).
#[test]
fn the_pages_take_their_forms_as_browsers_send_them() {
    let connected = connector_host();
    let base = connected.host.url.clone();
    let mut browser = Browser::new("athlete-1");
    let account = browser.open(&format!("{base}/account"));
    assert_eq!(account.status, 200, "{}", account.body);
    let policy = account.headers.get("referrer-policy").cloned().unwrap_or_default();
    assert_ne!(policy, "no-referrer", "with no-referrer, a browser sends every form with `Origin: null`");
    let csrf = field(&account.body, "csrf");
    let elsewhere =
        browser.post_from(&format!("{base}/account/sign-out"), &[("csrf", &csrf)], "https://elsewhere.example");
    assert_eq!(elsewhere.status, 403, "{}", elsewhere.body);
    let null = browser.post_from(&format!("{base}/account/sign-out"), &[("csrf", &csrf)], "null");
    assert_eq!(null.status, 200, "{}", null.body);
    assert!(null.body.contains("Signed out"), "{}", null.body);
    // Without the session, the same form does nothing.
    let again = browser.post_from(&format!("{base}/account/sign-out"), &[("csrf", &csrf)], "null");
    assert_eq!(again.status, 401, "{}", again.body);
}

// ---- The directory ----------------------------------------------------------------------------

/// A directory written by 3.2.0, at step 2, gains the connector's tables and
/// keeps everything it held (spec section 16).
#[test]
fn directory_step_2_becomes_step_3() {
    let folder = temporary("ath-host-directory-");
    let path = folder.join("directory.sqlite");
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute_batch(include_str!("fixtures/directory-3-2-0.sql")).unwrap();
    }
    let db = ath_host::db::Db::open_local(&path).unwrap();
    let directory = runtime().block_on(ath_host::directory::Directory::open(db)).unwrap();
    assert_eq!(runtime().block_on(directory.step()).unwrap(), 3);
    let resource = "ath_0123456789abcdef0123456789abcdef";
    let grants = runtime().block_on(directory.grants_for_athlete(resource)).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].permissions.len(), 4, "the grant is as step 2 left it");
    let log = runtime().block_on(directory.access_log(resource, "2026-10-01", "2026-10-31")).unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].reads, 3);
    for table in [
        "computer_links",
        "chat_app_requests",
        "chat_app_approvals",
        "consents",
        "page_sign_ins",
        "page_sessions",
        "audit_log",
        "deletions",
        "deletion_requests",
    ] {
        assert_eq!(runtime().block_on(directory.count(table)).unwrap(), 0, "{table}");
    }
    // The new tables work, and opening again changes nothing.
    runtime()
        .block_on(directory.link_computer("p_owner", "01890f3e-e7d3-7cc0-88c8-000000000001", "3.3.0", None, false))
        .unwrap()
        .expect("a computer with no identity makes its row");
    drop(directory);
    let db = ath_host::db::Db::open_local(&path).unwrap();
    let directory = runtime().block_on(ath_host::directory::Directory::open(db)).unwrap();
    assert_eq!(runtime().block_on(directory.count("computer_links")).unwrap(), 1);
    assert_eq!(runtime().block_on(directory.step()).unwrap(), 3);
}
