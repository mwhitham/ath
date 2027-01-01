//! `ath mcp link`, `ath mcp link --run`, and `ath mcp unlink` (spec section
//! 15.2). A host and its sign-in provider are played on 127.0.0.1 by this file:
//! `/v1/capabilities`, the sign-in metadata, a provider that hands out invented
//! tokens, and the `/v1/links` WebSocket, which follows a script for each link.
//! A goodbye from `ath mcp unlink` with no script is answered as a host that
//! forgot the link answers it.
//! Calls run on a copy of the demo record. No test touches the real password
//! store, the real scheduler, or the real home folder.

mod common;

use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use athleticstandard::mcp::handler::ToolCall;
use athleticstandard::mcp::link::{ComputerMessage, HostMessage};
use athleticstandard::mcp::relay::{self, Pause, Phase, Runner};
use athleticstandard::mcp::run::Mode;
use athleticstandard::mcp::settings::{self, Access, LinkSettings};
use athleticstandard::runtime::keyring::{MemorySecretStore, SecretStore};
use serde_json::{json, Value};
use tungstenite::protocol::CloseFrame;
use tungstenite::Message;

/// The host's public client for computers.
const COMPUTER_APP: &str = "ath-computer-test";

/// The link identity `Computer::linked` saves, as `ath mcp link` would make one.
const COMPUTER_ID: &str = "0123456789abcdef0123456789abcdef";

/// How a host that forgot the link answers a goodbye.
const FORGOT: &str = "The host forgot this computer's link, so its account page lists it no more.";

// ---- The host on this computer --------------------------------------------------------

/// One step the host takes on a link, after the computer's hello.
#[derive(Clone)]
enum Step {
    Welcome,
    /// Send this host message, then keep the computer's answer.
    Ask(String),
    /// Send this host message without waiting for an answer.
    Send(String),
    /// Send a WebSocket ping frame.
    PingFrame,
    /// Keep the computer's next answer.
    Read,
    /// Close the link with this code and reason.
    Close(u16, &'static str),
    /// Stop accepting the token this link signed in with.
    Forget,
    /// Read nothing, and answer nothing, for this long.
    Mute(Duration),
    /// Read until the computer closes the link.
    Hold,
    /// Read until the computer closes the link, or close it with 4001 after
    /// this long.
    HoldFor(Duration),
    /// Put the record file at the second path in place of the first, as an
    /// athlete who restores another record would.
    Replace(PathBuf, PathBuf),
}

/// What the host saw.
#[derive(Default)]
struct Seen {
    /// The token and the first message of each link: a hello, or the goodbye
    /// of `ath mcp unlink`.
    hellos: Vec<(String, Value)>,
    /// What the computer answered.
    answers: Vec<Value>,
    /// The close code the computer sent at the end of a held link.
    closed_by_computer: Vec<Option<u16>>,
    /// The grant type of each token request.
    token_requests: Vec<String>,
    /// How many WebSocket pong frames the computer sent.
    pongs: usize,
}

struct Script {
    /// The steps of each link, in order. A link with none left is welcomed and held.
    links: VecDeque<Vec<Step>>,
    /// Access tokens the link route accepts.
    accepted: Vec<String>,
    /// Refresh tokens the provider refuses.
    refused: Vec<String>,
    /// The link route refuses every token.
    refuse_all: bool,
    /// Answers the provider gives the next token requests when it is busy:
    /// the status line, and maybe a Retry-After in seconds.
    busy: VecDeque<(&'static str, Option<u64>)>,
    /// Each refresh token works once, as with a provider that replaces it on
    /// each use.
    rotate: bool,
    /// The `resource` the host's sign-in metadata names, when it is not the
    /// host itself.
    resource: Option<String>,
    issued: u32,
    connector: bool,
    computer_client: Option<String>,
}

struct Host {
    base: String,
    script: Arc<Mutex<Script>>,
    seen: Arc<Mutex<Seen>>,
}

impl Host {
    fn start() -> Host {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let script = Arc::new(Mutex::new(Script {
            links: VecDeque::new(),
            accepted: Vec::new(),
            refused: Vec::new(),
            refuse_all: false,
            busy: VecDeque::new(),
            rotate: false,
            resource: None,
            issued: 0,
            connector: true,
            computer_client: Some(COMPUTER_APP.to_string()),
        }));
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (shared_base, shared_script, shared_seen) = (base.clone(), script.clone(), seen.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (base, script, seen) = (shared_base.clone(), shared_script.clone(), shared_seen.clone());
                std::thread::spawn(move || answer(stream, &base, &script, &seen));
            }
        });
        Host { base, script, seen }
    }

    fn links(&self) -> String {
        format!("{}/v1/links", self.base.replace("http://", "ws://"))
    }

    fn then(&self, steps: Vec<Step>) {
        self.script.lock().unwrap().links.push_back(steps);
    }

    fn hellos(&self) -> usize {
        self.seen.lock().unwrap().hellos.len()
    }
}

fn answer(stream: TcpStream, base: &str, script: &Mutex<Script>, seen: &Mutex<Seen>) {
    let head = peek_head(&stream);
    let target = head.split_whitespace().nth(1).unwrap_or_default().to_string();
    if target.starts_with("/v1/links") {
        link(stream, script, seen);
    } else if !head.is_empty() {
        http(stream, base, script, seen);
    }
}

/// The request's head, read without taking it from the stream.
fn peek_head(stream: &TcpStream) -> String {
    let mut buffer = [0u8; 8192];
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let read = stream.peek(&mut buffer).unwrap_or(0);
        let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
        if text.contains("\r\n\r\n") || read == buffer.len() || Instant::now() > deadline {
            return text;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn link(stream: TcpStream, script: &Mutex<Script>, seen: &Mutex<Seen>) {
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let (accepted, refuse_all) = {
        let script = script.lock().unwrap();
        (script.accepted.clone(), script.refuse_all)
    };
    let token = std::cell::RefCell::new(String::new());
    // tungstenite chooses the refusal's type.
    #[allow(clippy::result_large_err)]
    let checked = |request: &tungstenite::handshake::server::Request,
                   response: tungstenite::handshake::server::Response| {
        let header = request.headers().get("authorization").and_then(|value| value.to_str().ok()).unwrap_or("");
        let given = header.trim_start_matches("Bearer ").to_string();
        let good = !refuse_all && accepted.contains(&given);
        *token.borrow_mut() = given;
        if good {
            Ok(response)
        } else {
            let body = r#"{"error":{"code":"sign_in_required","message":"The access token was refused"}}"#;
            Err(tungstenite::http::Response::builder().status(401).body(Some(body.to_string())).unwrap())
        }
    };
    let Ok(mut socket) = tungstenite::accept_hdr(stream, checked) else { return };
    let token = token.borrow().clone();
    let Some(hello) = read_text(&mut socket, seen) else { return };
    let hello: Value = serde_json::from_str(&hello).unwrap();
    let goodbye = hello["type"] == "goodbye";
    seen.lock().unwrap().hellos.push((token.clone(), hello));
    let steps = script.lock().unwrap().links.pop_front().unwrap_or_else(|| {
        if goodbye {
            vec![Step::Close(athleticstandard::mcp::link::CLOSE_GOODBYE, FORGOT)]
        } else {
            vec![Step::Welcome, Step::Hold]
        }
    });
    for step in steps {
        match step {
            Step::Welcome => {
                let welcome = json!({ "type": "welcome", "protocol": 1, "host_version": "test" });
                if socket.send(Message::text(welcome.to_string())).is_err() {
                    return;
                }
            }
            Step::Ask(message) => {
                if socket.send(Message::text(message)).is_err() {
                    return;
                }
                let Some(text) = read_text(&mut socket, seen) else { return };
                seen.lock().unwrap().answers.push(serde_json::from_str(&text).unwrap());
            }
            Step::Close(code, reason) => {
                let _ = socket.close(Some(CloseFrame { code: code.into(), reason: reason.into() }));
                while socket.read().is_ok() {}
                return;
            }
            Step::Send(message) => {
                if socket.send(Message::text(message)).is_err() {
                    return;
                }
            }
            Step::PingFrame => {
                if socket.send(Message::Ping(b"host".to_vec().into())).is_err() {
                    return;
                }
            }
            Step::Read => {
                let Some(text) = read_text(&mut socket, seen) else { return };
                seen.lock().unwrap().answers.push(serde_json::from_str(&text).unwrap());
            }
            Step::Forget => script.lock().unwrap().accepted.retain(|accepted| *accepted != token),
            Step::HoldFor(limit) => {
                let deadline = Instant::now() + limit;
                socket.get_mut().set_read_timeout(Some(Duration::from_millis(50))).unwrap();
                while Instant::now() < deadline {
                    match socket.read() {
                        Ok(Message::Close(frame)) => {
                            seen.lock().unwrap().closed_by_computer.push(frame.map(|frame| u16::from(frame.code)));
                            let _ = socket.flush();
                            return;
                        }
                        Ok(_) => {}
                        Err(tungstenite::Error::Io(error))
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) => {}
                        Err(_) => return,
                    }
                }
                let _ = socket.close(Some(CloseFrame { code: 4001.into(), reason: "".into() }));
                while socket.read().is_ok() {}
                return;
            }
            Step::Replace(record, other) => {
                for suffix in ["-wal", "-shm"] {
                    let _ = std::fs::remove_file(format!("{}{suffix}", record.display()));
                }
                std::fs::copy(&other, &record).unwrap();
            }
            Step::Mute(duration) => std::thread::sleep(duration),
            Step::Hold => loop {
                match socket.read() {
                    Ok(Message::Close(frame)) => {
                        seen.lock().unwrap().closed_by_computer.push(frame.map(|frame| u16::from(frame.code)));
                        let _ = socket.flush();
                        return;
                    }
                    // An answer to a call sent earlier with `Send`.
                    Ok(Message::Text(text)) => {
                        seen.lock().unwrap().answers.push(serde_json::from_str(&text).unwrap());
                    }
                    Ok(_) => {}
                    Err(_) => {
                        seen.lock().unwrap().closed_by_computer.push(None);
                        return;
                    }
                }
            },
        }
    }
}

fn read_text(socket: &mut tungstenite::WebSocket<TcpStream>, seen: &Mutex<Seen>) -> Option<String> {
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => return Some(text.to_string()),
            Ok(Message::Pong(_)) => seen.lock().unwrap().pongs += 1,
            Ok(Message::Close(frame)) => {
                seen.lock().unwrap().closed_by_computer.push(frame.map(|frame| u16::from(frame.code)));
                return None;
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                out.push(u8::from_str_radix(&text[index + 1..index + 3], 16).unwrap());
                index += 2;
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8(out).unwrap()
}

fn pairs(text: &str) -> BTreeMap<String, String> {
    text.split('&').filter_map(|pair| pair.split_once('=')).map(|(name, value)| (decode(name), decode(value))).collect()
}

fn http(stream: TcpStream, base: &str, script: &Mutex<Script>, seen: &Mutex<Seen>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let mut words = line.split_whitespace();
    let (method, target) = (words.next().unwrap_or_default().to_string(), words.next().unwrap_or_default().to_string());
    let mut length = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).unwrap();
        if header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap();
            }
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body = String::from_utf8(body).unwrap();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let links = format!("{}/v1/links", base.replace("http://", "ws://"));
    let (status, extra, reply) = match (method.as_str(), path) {
        ("GET", "/v1/capabilities") => {
            let script = script.lock().unwrap();
            let connector = script.connector.then(|| {
                json!({
                    "mcp": format!("{base}/mcp"),
                    "protected_resource": format!("{base}/.well-known/oauth-protected-resource/mcp"),
                    "links": links,
                    "link_protocol": 1,
                    "account": format!("{base}/account"),
                    "computer_client_id": script.computer_client,
                })
            });
            ("200 OK", String::new(), json!({ "api_version": 1, "connector": connector }).to_string())
        }
        ("GET", "/.well-known/oauth-protected-resource") => {
            let resource = script.lock().unwrap().resource.clone().unwrap_or_else(|| base.to_string());
            ("200 OK", String::new(), json!({ "resource": resource, "authorization_servers": [base] }).to_string())
        }
        ("GET", "/.well-known/openid-configuration") => (
            "200 OK",
            String::new(),
            json!({ "issuer": base, "authorization_endpoint": format!("{base}/authorize"), "token_endpoint": format!("{base}/token") })
                .to_string(),
        ),
        ("GET", "/authorize") => {
            let query = pairs(query);
            assert_eq!(query["client_id"], COMPUTER_APP, "the computer signs in with the host's client for computers");
            assert_eq!(query["resource"], base, "the token is asked for the host");
            assert_eq!(query["code_challenge_method"], "S256");
            let location = format!("{}?code=invented-code&state={}", query["redirect_uri"], query["state"]);
            ("302 Found", format!("Location: {location}\r\n"), String::new())
        }
        ("POST", "/token") => {
            let form = pairs(&body);
            let grant = form["grant_type"].clone();
            seen.lock().unwrap().token_requests.push(grant.clone());
            let mut script = script.lock().unwrap();
            let refused = grant == "refresh_token" && script.refused.contains(&form["refresh_token"]);
            if let Some((busy, retry_after)) = script.busy.pop_front() {
                let wait = retry_after.map(|seconds| format!("Retry-After: {seconds}\r\n")).unwrap_or_default();
                (busy, wait, json!({ "error": "temporarily_unavailable" }).to_string())
            } else if refused {
                ("400 Bad Request", String::new(), json!({ "error": "invalid_grant", "error_description": "The sign-in has ended" }).to_string())
            } else {
                if script.rotate && grant == "refresh_token" {
                    script.refused.push(form["refresh_token"].clone());
                }
                script.issued += 1;
                let access = format!("invented-access-{}", script.issued);
                script.accepted.push(access.clone());
                let tokens = json!({
                    "access_token": access,
                    "refresh_token": format!("invented-refresh-{}", script.issued),
                    "expires_in": 3600,
                    "token_type": "Bearer",
                });
                ("200 OK", String::new(), tokens.to_string())
            }
        }
        _ => ("404 Not Found", String::new(), json!({ "error": { "code": "not_found", "message": "Not found" } }).to_string()),
    };
    let mut stream = stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n{reply}",
        reply.len()
    );
}

/// "Open" a sign-in page as a browser would: follow its redirects back to the
/// command's loopback listener.
fn follow(address: &str) -> Result<(), String> {
    ureq::get(address).call().map(|_| ()).map_err(|error| error.to_string())
}

/// The environment of a test where another command saves an app's settings
/// while the browser sign-in is open.
static SAVED_MEANWHILE: Mutex<Option<(BTreeMap<String, String>, &'static str)>> = Mutex::new(None);

/// The login item file a test looks at during the browser sign-in, and what it
/// held then.
static ITEM_DURING_SIGN_IN: Mutex<Option<(PathBuf, Option<Value>)>> = Mutex::new(None);

/// Follow the sign-in as a browser would, after noting the login item as it is
/// while the athlete signs in.
fn follow_noting_the_login_item(address: &str) -> Result<(), String> {
    if let Some((path, seen)) = ITEM_DURING_SIGN_IN.lock().unwrap().as_mut() {
        *seen = std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok());
    }
    follow(address)
}

/// Follow the sign-in as a browser would, after another `ath` command, such as
/// `ath mcp install cursor --yes`, saved the settings of the app it names.
fn follow_while_another_command_saves(address: &str) -> Result<(), String> {
    if let Some((env, app)) = SAVED_MEANWHILE.lock().unwrap().clone() {
        settings::update(&env, |saved| {
            let record = PathBuf::from("/athlete/athlete.ath.sqlite");
            saved.apps.insert(app.to_string(), settings::AppSettings { record, access: Access::ReadOnly });
            Ok(())
        })?;
    }
    follow(address)
}

// ---- The athlete's computer -----------------------------------------------------------------

/// A home folder and a copy of the demo record.
struct Computer {
    _home: common::Folder,
    _training: common::Folder,
    home: PathBuf,
    record: PathBuf,
}

impl Computer {
    fn new() -> Computer {
        let home = common::private_folder();
        let training = common::private_folder();
        let record = training.path().join("athlete.ath.sqlite");
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
        std::fs::copy(demo, &record).unwrap();
        Computer { home: home.path().to_path_buf(), record, _home: home, _training: training }
    }

    fn env(&self) -> BTreeMap<String, String> {
        let home = self.home.display().to_string();
        let mut env = BTreeMap::new();
        env.insert("HOME".to_string(), home.clone());
        env.insert("USERPROFILE".to_string(), home);
        env.insert("APPDATA".to_string(), self.home.join("AppData").display().to_string());
        env.insert("XDG_CONFIG_HOME".to_string(), self.home.join("config").display().to_string());
        env.insert("ATH_SCHEDULER_FOLDER".to_string(), self.scheduler().display().to_string());
        env
    }

    fn scheduler(&self) -> PathBuf {
        self.home.join("scheduler")
    }

    fn login_item(&self) -> PathBuf {
        self.scheduler().join("org.athleticstandard.mcp-link.json")
    }

    fn database_id(&self) -> String {
        relay::database_id(&self.record).unwrap()
    }

    /// Save a link to `host` with the sign-in `refresh`, as `ath mcp link` would.
    fn linked(&self, host: &Host, links: &str, store: &MemorySecretStore, refresh: Option<&str>) {
        let mut saved = settings::load(&self.env()).unwrap();
        saved.link = Some(LinkSettings {
            host: host.base.clone(),
            links: links.to_string(),
            record: self.record.clone(),
            issuer: host.base.clone(),
            client_id: COMPUTER_APP.to_string(),
            resource: host.base.clone(),
            program: PathBuf::from(env!("CARGO_BIN_EXE_ath")),
            linked_at: "2026-12-26T09:00:00Z".to_string(),
            computer_id: COMPUTER_ID.to_string(),
        });
        settings::save(&self.env(), &saved).unwrap();
        if let Some(refresh) = refresh {
            store.set(&relay::account(&host.base), refresh).unwrap();
        }
    }
}

/// A password store that reads, and refuses to save, as when one
/// `secret-tool store` call times out. Its refusal ends with a period, as the
/// system stores' refusals do.
struct NoSaves(MemorySecretStore);

impl SecretStore for NoSaves {
    fn get(&self, account: &str) -> Option<String> {
        self.0.get(account)
    }

    fn set(&self, _: &str, _: &str) -> Result<(), athleticstandard::runtime::keyring::KeyRefusal> {
        Err(athleticstandard::runtime::keyring::KeyRefusal::new(
            "the secret service refused to save the key: the password store did not answer in time.",
        ))
    }

    fn delete(&self, account: &str) {
        self.0.delete(account)
    }
}

/// A password store whose delete does nothing, as when the login keychain is
/// locked during a session over SSH.
struct KeepsEverything(MemorySecretStore);

impl SecretStore for KeepsEverything {
    fn get(&self, account: &str) -> Option<String> {
        self.0.get(account)
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), athleticstandard::runtime::keyring::KeyRefusal> {
        self.0.set(account, secret)
    }

    fn delete(&self, _: &str) {}
}

/// Waits a test lets pass at once, and when to end the run.
struct Waits {
    waits: Vec<Duration>,
    allowed: usize,
    /// How long each wait really takes.
    takes: Duration,
}

impl Waits {
    fn allowing(allowed: usize) -> Waits {
        Waits { waits: Vec::new(), allowed, takes: Duration::ZERO }
    }
}

impl Pause for Waits {
    fn wait(&mut self, duration: Duration) -> bool {
        self.waits.push(duration);
        std::thread::sleep(self.takes);
        self.waits.len() < self.allowed
    }
}

/// Run `ath mcp link --run` in this process until it stops or the waits end.
fn run_link(computer: &Computer, store: &Rc<MemorySecretStore>, waits: &mut Waits) -> (i32, String) {
    let mut log = Vec::new();
    let status = runner(computer, store, waits, &mut log, relay_answer).run();
    (status, String::from_utf8(log).unwrap())
}

/// The runner a test uses: a tick of 100 ms, and `answer` for each host message.
fn runner<'a>(
    computer: &Computer,
    store: &Rc<MemorySecretStore>,
    waits: &'a mut Waits,
    log: &'a mut Vec<u8>,
    answer: relay::Answer,
) -> Runner<'a> {
    let mut runner = Runner::new(computer.env(), store.clone(), waits, log);
    runner.tick = Duration::from_millis(100);
    runner.answer = answer;
    runner
}

/// The real answer, the same tool code as `ath mcp serve`.
fn relay_answer(
    message: HostMessage,
    record: &Path,
    env: &BTreeMap<String, String>,
    access: &Access,
) -> Option<ComputerMessage> {
    athleticstandard::mcp::link::answer(message, record, env, access)
}

/// An answer to a call that is larger than a link carries, as a `records list`
/// with a huge limit could be: 49 MiB of output.
fn huge_answer(
    message: HostMessage,
    record: &Path,
    env: &BTreeMap<String, String>,
    access: &Access,
) -> Option<ComputerMessage> {
    let HostMessage::Call { id, .. } = &message else {
        return athleticstandard::mcp::link::answer(message, record, env, access);
    };
    let done = json!({
        "type": "done",
        "id": id,
        "executed": {
            "ran": { "shown": "ath records list --json", "status": 0, "stdout": "x".repeat(49 << 20), "stderr": "", "outcome": null },
            "value": null,
        },
        "refused": null,
    });
    Some(serde_json::from_value(done).unwrap())
}

/// The real answer to a call, half a second late, as a long call would be.
fn slow_answer(
    message: HostMessage,
    record: &Path,
    env: &BTreeMap<String, String>,
    access: &Access,
) -> Option<ComputerMessage> {
    if matches!(message, HostMessage::Call { .. }) {
        std::thread::sleep(Duration::from_millis(500));
    }
    athleticstandard::mcp::link::answer(message, record, env, access)
}

fn call(id: &str, tool: &str, inputs: Value) -> String {
    call_in(id, tool, inputs, Mode::Run)
}

fn call_in(id: &str, tool: &str, inputs: Value, mode: Mode) -> String {
    call_approved(id, tool, inputs, mode, Access::Full)
}

/// A call the chat app was approved for with `access` on the host.
fn call_approved(id: &str, tool: &str, inputs: Value, mode: Mode, access: Access) -> String {
    let message = HostMessage::Call {
        id: id.to_string(),
        call: Box::new(ToolCall {
            tool: tool.to_string(),
            inputs: inputs.as_object().cloned().unwrap_or_default(),
            mode,
            confirmation: None,
            confirmed_list: None,
            agent: Some("claude".to_string()),
            agent_version: None,
            files: Vec::new(),
        }),
        access,
    };
    serde_json::to_string(&message).unwrap()
}

fn ping() -> String {
    json!({ "type": "ping" }).to_string()
}

fn link_state(computer: &Computer) -> relay::LinkState {
    relay::read_state(&computer.env()).expect("the link wrote its state")
}

// ---- ath mcp link ---------------------------------------------------------------------------

fn session(computer: &Computer, store: &Rc<MemorySecretStore>) -> common::Session {
    let mut session = common::Session::piped(computer.record.parent().unwrap());
    session.env = computer.env();
    session.services.secret_store = Some(store.clone() as Rc<dyn SecretStore>);
    session.services.open_browser = follow;
    session
}

#[test]
fn link_signs_in_with_the_computer_client_checks_the_link_and_adds_a_login_item() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let session = session(&computer, &store);
    let record = computer.record.display().to_string();

    let linked = session.run(&["mcp", "link", &format!("{}/mcp", host.base), "--file", &record, "--json"]);
    assert_eq!(linked.status, 0, "{linked:?}");
    let value: Value = serde_json::from_str(&linked.stdout).unwrap();
    assert_eq!(value["host"], host.base);
    assert_eq!(value["record"], record);
    assert_eq!(value["database_id"], computer.database_id());
    assert_eq!(value["signed_in"], true);
    assert!(value.get("access").is_none(), "the computer sets no access of its own: {value}");
    assert_eq!(value["login_item"]["kind"], "the test scheduler folder");

    // The host saw one hello, from the check, with the record's database ID.
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.hellos.len(), 1);
    assert_eq!(seen.hellos[0].0, "invented-access-1");
    assert_eq!(seen.hellos[0].1["type"], "hello");
    assert_eq!(seen.hellos[0].1["protocol"], 1);
    assert_eq!(seen.hellos[0].1["database_id"], computer.database_id());
    // The check takes the record's link for this computer, under a new link
    // identity that the settings keep.
    assert_eq!(seen.hellos[0].1["new_link"], true);
    let first_id = seen.hellos[0].1["computer_id"].as_str().unwrap().to_string();
    assert!(first_id.len() == 32 && first_id.chars().all(|c| c.is_ascii_hexdigit()), "{first_id}");
    assert_eq!(seen.token_requests, ["authorization_code"]);
    drop(seen);
    assert_eq!(settings::load(&computer.env()).unwrap().link.unwrap().computer_id, first_id);

    // The sign-in is in the password store, the link in mcp.json, and the login
    // item starts the hidden run mode.
    assert_eq!(store.get(&relay::account(&host.base)).as_deref(), Some("invented-refresh-1"));
    let saved = settings::load(&computer.env()).unwrap().link.unwrap();
    assert_eq!(saved.links, host.links());
    assert_eq!(saved.client_id, COMPUTER_APP);
    assert_eq!(saved.record, computer.record);
    let text = std::fs::read_to_string(settings::folder(&computer.env()).unwrap().join("mcp.json")).unwrap();
    assert!(!text.contains("invented-refresh") && !text.contains("invented-access"), "no token in a file: {text}");
    let item: Value = serde_json::from_str(&std::fs::read_to_string(computer.login_item()).unwrap()).unwrap();
    assert_eq!(item["login_item"]["arguments"], json!(["mcp", "link", "--run"]));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = settings::folder(&computer.env()).unwrap();
        assert_eq!(std::fs::metadata(folder.join("mcp.json")).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // Linking again to the same host uses the saved sign-in: no browser.
    let again = session.run(&["mcp", "link", &host.base, "--file", &record]);
    assert_eq!(again.status, 0, "{again:?}");
    assert!(again.stdout.contains("used the sign-in this computer already had"), "{again:?}");
    assert_eq!(host.seen.lock().unwrap().token_requests, ["authorization_code", "refresh_token"]);
    assert_eq!(store.get(&relay::account(&host.base)).as_deref(), Some("invented-refresh-2"), "the new one is kept");
    // Each `ath mcp link` makes a new identity, so a computer that got a copy
    // of this one's settings folder no longer counts as this computer.
    let second_id = host.seen.lock().unwrap().hellos[1].1["computer_id"].as_str().unwrap().to_string();
    assert_ne!(second_id, first_id);
    assert_eq!(settings::load(&computer.env()).unwrap().link.unwrap().computer_id, second_id);

    // The status shows the link.
    let status = session.run(&["mcp", "status", "--json"]);
    assert_eq!(status.status, 0, "{status:?}");
    let status: Value = serde_json::from_str(&status.stdout).unwrap();
    assert_eq!(status["link"]["host"], host.base);
    assert_eq!(status["link"]["login_item"], true);
    let text = session.run(&["mcp", "status"]);
    assert!(text.stdout.contains(&format!("Hosted link: {}, with {record}.", host.base)), "{text:?}");

    // A link again that the host refuses puts the earlier link back, with the
    // newest sign-in the provider gave.
    let before = settings::load(&computer.env()).unwrap();
    host.then(vec![Step::Close(4001, "")]);
    let refused = session.run(&["mcp", "link", &host.base, "--file", &record]);
    assert_eq!(refused.status, 1, "{refused:?}");
    assert!(refused.stderr.contains("Allow again"), "{refused:?}");
    assert!(computer.login_item().exists(), "the earlier link's login item is back");
    assert_eq!(settings::load(&computer.env()).unwrap(), before);
    assert_eq!(store.get(&relay::account(&host.base)).as_deref(), Some("invented-refresh-3"));
}

#[test]
fn unlink_tells_the_host_to_forget_the_computer_and_removes_everything() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let session = session(&computer, &store);
    let record = computer.record.display().to_string();
    assert_eq!(session.run(&["mcp", "link", &host.base, "--file", &record]).status, 0);
    let unlinked = session.run(&["mcp", "unlink", "--json"]);
    assert_eq!(unlinked.status, 0, "{unlinked:?}");
    let value: Value = serde_json::from_str(&unlinked.stdout).unwrap();
    assert_eq!((value["sign_in_removed"].clone(), value["host_told"].clone()), (true.into(), true.into()), "{value}");
    assert_eq!(value["host_said"], FORGOT, "{value}");
    // The check when linking said hello; unlink said goodbye in place of a
    // hello, whether a link process was running or not, with this computer's
    // link identity, so the host forgets only this computer's link.
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.hellos.len(), 2, "{:?}", seen.hellos);
    let goodbye = &seen.hellos[1].1;
    assert_eq!(goodbye["type"], "goodbye", "{goodbye}");
    assert_eq!(goodbye["database_id"], computer.database_id());
    assert_eq!(goodbye["computer_id"], seen.hellos[0].1["computer_id"], "{goodbye}");
    assert!(goodbye.get("new_link").is_none(), "a goodbye links nothing: {goodbye}");
    drop(seen);
    assert_eq!(store.get(&relay::account(&host.base)), None);
    assert!(!computer.login_item().exists());
}

/// A computer whose link another computer took has no link on the host to
/// forget, so `ath mcp unlink` does not reach the host, and says why.
#[test]
fn unlink_makes_no_connection_after_another_computer_took_the_link() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    write_state(&computer, "stopped", athleticstandard::cli::runtime::VERSION, true, Some(4003));
    let mut session = common::Session::piped(computer.record.parent().unwrap());
    session.env = computer.env();
    session.services.secret_store = Some(store.clone() as Rc<dyn SecretStore>);
    let unlinked = session.run(&["mcp", "unlink", "--json"]);
    assert_eq!(unlinked.status, 0, "{unlinked:?}");
    let value: Value = serde_json::from_str(&unlinked.stdout).unwrap();
    assert_eq!(value["host_told"], Value::Null, "there was nothing to tell: {value}");
    assert_eq!(host.hellos(), 0, "no connection to the host");
    assert!(host.seen.lock().unwrap().token_requests.is_empty(), "no sign-in either");
    let text = session.run(&["mcp", "unlink"]);
    assert_eq!(text.status, 1, "now nothing is linked: {text:?}");
    assert_eq!(store.get(&relay::account(&host.base)), None);
}

/// A host that answers the goodbye with 4001 has this computer unlinked on its
/// account page already. `ath mcp unlink` says so, not that the host could
/// not be told.
#[test]
fn unlink_of_a_computer_the_host_unlinked_already_says_so() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    host.then(vec![Step::Close(4001, "This computer was unlinked on the host's account page.")]);
    let mut session = common::Session::piped(computer.record.parent().unwrap());
    session.env = computer.env();
    session.services.secret_store = Some(store.clone() as Rc<dyn SecretStore>);
    let unlinked = session.run(&["mcp", "unlink"]);
    assert_eq!(unlinked.status, 0, "{unlinked:?}");
    assert_eq!(host.hellos(), 1, "{unlinked:?}");
    assert!(!unlinked.stdout.contains("could not be told"), "{unlinked:?}");
    assert!(unlinked.stdout.contains("already unlinked"), "{unlinked:?}");
}

#[test]
fn unlink_says_so_when_the_password_store_keeps_the_sign_in() {
    let host = Host::start();
    let computer = Computer::new();
    let memory = MemorySecretStore::new();
    computer.linked(&host, &host.links(), &memory, Some("invented-refresh-0"));
    let store: Rc<dyn SecretStore> = Rc::new(KeepsEverything(memory));
    let mut session = common::Session::piped(computer.record.parent().unwrap());
    session.env = computer.env();
    session.services.secret_store = Some(store.clone());
    let unlinked = session.run(&["mcp", "unlink", "--json"]);
    assert_eq!(unlinked.status, 1, "the athlete must not think it is gone: {unlinked:?}");
    let value: Value = serde_json::from_str(&unlinked.stdout).unwrap();
    assert_eq!(value["sign_in_removed"], false, "{value}");
    let account = relay::account(&host.base);
    assert!(unlinked.stderr.contains(&account), "it names the item to remove: {unlinked:?}");
    assert!(store.get(&account).is_some());
    // The rest is removed all the same.
    assert_eq!(settings::load(&computer.env()).unwrap().link, None);
}

/// A session for `ath` started from npm's cache, with a stand-in `npm` that
/// keeps a log of its installs and makes the installed program. Returns the
/// session, the log, and the installed program's path.
#[cfg(unix)]
fn from_npx(computer: &Computer, store: &Rc<MemorySecretStore>, terminal: bool) -> (common::Session, PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let bin = computer.home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let root = computer.home.join("global/lib/node_modules");
    let native = root.join("athleticstandard/native").join(athleticstandard::mcp::install::native_target());
    let calls = computer.home.join("npm-calls.log");
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n  install) printf '%s\\n' \"$*\" >> '{2}'; /bin/mkdir -p '{0}'; printf '#!/bin/sh\\n' > '{0}/ath'; /bin/chmod +x '{0}/ath';;\n  root) printf '%s\\n' '{1}';;\nesac\n",
        native.display(),
        root.display(),
        calls.display()
    );
    std::fs::write(bin.join("npm"), script).unwrap();
    std::fs::set_permissions(bin.join("npm"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut session = if terminal {
        common::Session::terminal(computer.record.parent().unwrap(), "y\n")
    } else {
        common::Session::piped(computer.record.parent().unwrap())
    };
    session.env = computer.env();
    session.env.insert("PATH".to_string(), bin.display().to_string());
    let npx = computer.home.join(".npm/_npx/0123456789abcdef/node_modules/athleticstandard");
    session.env.insert("ATH_INSTALL_PATHS".to_string(), npx.display().to_string());
    session.services.secret_store = Some(store.clone() as Rc<dyn SecretStore>);
    session.services.open_browser = follow;
    (session, calls, native.join("ath"))
}

#[cfg(unix)]
#[test]
fn from_npx_ath_is_installed_only_after_the_athlete_agrees_and_the_link_works() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let record = computer.record.display().to_string();

    // With no terminal to ask on, nothing is installed, and nothing starts.
    let (session, calls, _) = from_npx(&computer, &store, false);
    let refused = session.run(&["mcp", "link", &host.base, "--file", &record]);
    assert_eq!(refused.status, 1, "{refused:?}");
    assert!(refused.stderr.contains("npm install -g athleticstandard@"), "it says what to run: {refused:?}");
    assert!(!calls.exists(), "npm installed nothing");
    assert!(host.seen.lock().unwrap().token_requests.is_empty(), "no sign-in started");

    // At a terminal the athlete agrees, but the host refuses the link, so
    // nothing is installed.
    let (session, calls, installed) = from_npx(&computer, &store, true);
    host.then(vec![Step::Close(4005, "")]);
    let refused = session.run(&["mcp", "link", &host.base, "--file", &record]);
    assert_eq!(refused.status, 1, "{refused:?}");
    assert!(!calls.exists(), "npm installed nothing for a link that did not work: {refused:?}");

    // When the link works, ath is installed, and the login item starts it.
    let linked = session.run(&["mcp", "link", &host.base, "--file", &record]);
    assert_eq!(linked.status, 0, "{linked:?}");
    let version = athleticstandard::cli::runtime::VERSION;
    assert_eq!(std::fs::read_to_string(&calls).unwrap(), format!("install -g athleticstandard@{version}\n"));
    assert_eq!(settings::load(&computer.env()).unwrap().link.unwrap().program, installed);
}

#[test]
fn linking_to_another_host_keeps_the_earlier_login_item_until_the_new_link_works() {
    let first = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let session = session(&computer, &store);
    let record = computer.record.display().to_string();
    assert_eq!(session.run(&["mcp", "link", &first.base, "--file", &record]).status, 0);

    // While the athlete signs in to the second host, the first link's login
    // item is stopped, not removed: an interrupted command leaves it in place,
    // and it starts at the next login.
    let second = Host::start();
    second.then(vec![Step::Close(4001, "This computer was unlinked on the host's account page.")]);
    let mut noting = session.clone();
    noting.services.open_browser = follow_noting_the_login_item;
    *ITEM_DURING_SIGN_IN.lock().unwrap() = Some((computer.login_item(), None));
    let refused = noting.run(&["mcp", "link", &second.base, "--file", &record]);
    let (_, during) = ITEM_DURING_SIGN_IN.lock().unwrap().take().unwrap();
    assert_eq!(refused.status, 1, "{refused:?}");
    let during = during.expect("the earlier login item was there during the sign-in");
    assert_eq!(during["running"], false, "{during}");

    // The new link failed, so the earlier one runs again, unchanged.
    let item: Value = serde_json::from_str(&std::fs::read_to_string(computer.login_item()).unwrap()).unwrap();
    assert_eq!(item["running"], true, "{item}");
    assert_eq!(settings::load(&computer.env()).unwrap().link.unwrap().host, first.base);
}

/// `ath mcp link` runs again for the same host and record, and a step after the
/// host's welcome fails, here saving the sign-in. The host saved the check's
/// new link identity when it welcomed it, so the earlier link starts again with
/// that identity. With its old one, the host would refuse it as another
/// computer. The earlier link of another record keeps its own identity.
#[test]
fn a_link_again_that_fails_after_the_check_keeps_the_identity_the_host_saved() {
    let host = Host::start();
    let computer = Computer::new();
    let memory = MemorySecretStore::new();
    computer.linked(&host, &host.links(), &memory, Some("invented-refresh-0"));
    let before = settings::load(&computer.env()).unwrap().link.unwrap();
    let store: Rc<dyn SecretStore> = Rc::new(NoSaves(memory));
    let mut session = common::Session::piped(computer.record.parent().unwrap());
    session.env = computer.env();
    session.services.secret_store = Some(store.clone());
    session.services.open_browser = follow;
    let failed = session.run(&["mcp", "link", &host.base, "--file", &computer.record.display().to_string()]);
    assert_eq!(failed.status, 1, "{failed:?}");
    assert!(failed.stderr.contains("the sign-in could not be saved"), "{failed:?}");
    // The host holds the record's link for this computer now, so the message
    // says so, and does not say that nothing was changed.
    assert_said_after_the_check(&failed.stderr);
    assert!(!failed.stderr.contains(EARLIER_LINK_MAY_BE_REFUSED), "the earlier link took the new identity: {failed:?}");
    let checked = {
        let seen = host.seen.lock().unwrap();
        assert_eq!(seen.hellos.len(), 1, "{:?}", seen.hellos);
        assert_eq!(seen.hellos[0].1["new_link"], true);
        seen.hellos[0].1["computer_id"].as_str().unwrap().to_string()
    };
    assert_ne!(checked, COMPUTER_ID);
    let after = settings::load(&computer.env()).unwrap().link.unwrap();
    assert_eq!(after.computer_id, checked, "the earlier link says hello with the identity the host holds");
    assert_eq!(LinkSettings { computer_id: COMPUTER_ID.to_string(), ..after }, before, "nothing else changed");

    // The host's row for another record does not name the new identity, so
    // the earlier link keeps its own.
    let elsewhere = common::private_folder();
    let other = elsewhere.path().join("athlete.ath.sqlite");
    let made = common::Session::piped(elsewhere.path()).run(&["init", "--yes", "--no-skill"]);
    assert_eq!(made.status, 0, "{made:?}");
    let failed = session.run(&["mcp", "link", &host.base, "--file", &other.display().to_string()]);
    assert_eq!(failed.status, 1, "{failed:?}");
    assert_said_after_the_check(&failed.stderr);
    assert_eq!(settings::load(&computer.env()).unwrap().link.unwrap().computer_id, checked);
}

/// What `ath mcp link` says after the host welcomed its check: the host has
/// given the record's link to this computer, and closed any other computer's
/// link of it, so the athlete runs `ath mcp link` again (D407).
const AFTER_THE_CHECK: &str = "The host already counts this computer as the one linked to this record, and disconnected any other computer that held the link. Fix the problem, then run ath mcp link again";

/// What it adds when the earlier link of the same record kept its old
/// identity, after a new browser sign-in.
const EARLIER_LINK_MAY_BE_REFUSED: &str =
    "again. Until then, the earlier link on this computer may be refused, because the host may count it as another computer";

fn assert_said_after_the_check(stderr: &str) {
    assert!(!stderr.contains("nothing was changed"), "the host's link changed: {stderr}");
    assert!(stderr.contains(AFTER_THE_CHECK), "{stderr}");
    assert!(!stderr.contains(".."), "one period ends each sentence: {stderr}");
}

/// A computer with no password store ath can use cannot keep the link's
/// sign-in. `ath mcp link` says so, and how to fix it, before the sign-in and
/// before the host's check, so it never takes the link from another computer.
/// It gives no advice about gateway keys, which cannot fix a link.
#[test]
fn a_computer_with_no_password_store_is_refused_before_the_host_check() {
    use athleticstandard::runtime::keyring::OsSecretStore;
    let host = Host::start();
    let computer = Computer::new();
    let missing = [
        (OsSecretStore::secret_service("athleticstandard-test", None), "Install the secret service (secret-tool)"),
        (OsSecretStore::credential_manager("athleticstandard-test", None), "PowerShell"),
    ];
    for (store, fix) in missing {
        let mut session = common::Session::piped(computer.record.parent().unwrap());
        session.env = computer.env();
        session.services.secret_store = Some(Rc::new(store) as Rc<dyn SecretStore>);
        session.services.open_browser = follow;
        let refused = session.run(&["mcp", "link", &host.base, "--file", &computer.record.display().to_string()]);
        assert_eq!(refused.status, 1, "{refused:?}");
        assert!(refused.stderr.contains("no password store ath can use"), "{refused:?}");
        assert!(refused.stderr.contains(fix), "{refused:?}");
        assert!(refused.stderr.contains("then run ath mcp link again"), "{refused:?}");
        assert!(refused.stderr.contains("Nothing was changed"), "{refused:?}");
        for advice in ["AI_GATEWAY_API_KEY", "OPENROUTER_API_KEY", ".."] {
            assert!(!refused.stderr.contains(advice), "{advice}: {refused:?}");
        }
    }
    let seen = host.seen.lock().unwrap();
    assert!(seen.token_requests.is_empty(), "no sign-in: {:?}", seen.token_requests);
    assert!(seen.hellos.is_empty(), "no check reached the host: {:?}", seen.hellos);
    assert_eq!(settings::load(&computer.env()).unwrap().link, None);
}

/// The host refuses the link's sign-in before the computer sends its hello, so
/// the host changed nothing, and `ath mcp link` says so.
#[test]
fn a_link_check_that_fails_before_the_hello_says_nothing_was_changed() {
    let host = Host::start();
    host.script.lock().unwrap().refuse_all = true;
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let session = session(&computer, &store);
    let failed = session.run(&["mcp", "link", &host.base, "--file", &computer.record.display().to_string()]);
    assert_eq!(failed.status, 1, "{failed:?}");
    assert_eq!(host.hellos(), 0, "{failed:?}");
    assert!(
        failed.stderr.contains("refused the sign-in") && failed.stderr.contains("nothing was changed"),
        "{failed:?}"
    );
    assert!(!failed.stderr.contains("may already count"), "{failed:?}");
}

/// The connection ends after the computer sent its hello and before the
/// host's welcome. The host may have saved the new identity and closed
/// another computer's link already (D407), so `ath mcp link` does not say that
/// nothing was changed. It says what the host may have done, that the earlier
/// link of this record may be refused, and to run `ath mcp link` again.
#[test]
fn a_link_check_that_fails_after_the_hello_says_what_the_host_may_have_changed() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    // The host reads the hello, then drops the connection with no answer.
    host.then(Vec::new());
    let session = session(&computer, &store);
    let failed = session.run(&["mcp", "link", &host.base, "--file", &computer.record.display().to_string()]);
    assert_eq!(failed.status, 1, "{failed:?}");
    assert_eq!(host.hellos(), 1, "{failed:?}");
    assert!(!failed.stderr.to_lowercase().contains("nothing was changed"), "{failed:?}");
    assert!(failed.stderr.contains(MAY_HAVE_CHANGED), "{failed:?}");
    assert!(failed.stderr.contains(EARLIER_LINK_MAY_BE_REFUSED), "{failed:?}");
    assert!(!failed.stderr.contains(".."), "{failed:?}");
    assert_eq!(settings::load(&computer.env()).unwrap().link.unwrap().computer_id, COMPUTER_ID);
}

/// What `ath mcp link` says when the check fails after its hello was sent.
const MAY_HAVE_CHANGED: &str = "The host may already count this computer as the one linked to this record, and may have disconnected another computer that held the link. Run ath mcp link again";

/// After a new browser sign-in, a step after the check fails. The earlier link
/// of the same record kept its old identity, so the message says that the
/// host may refuse it until `ath mcp link` runs again.
#[test]
fn a_link_again_that_fails_after_a_new_sign_in_says_the_earlier_link_may_be_refused() {
    let host = Host::start();
    let computer = Computer::new();
    let memory = MemorySecretStore::new();
    computer.linked(&host, &host.links(), &memory, Some("invented-refresh-0"));
    // The saved sign-in has ended, so the athlete signs in again in the browser.
    host.script.lock().unwrap().refused.push("invented-refresh-0".to_string());
    let store: Rc<dyn SecretStore> = Rc::new(NoSaves(memory));
    let mut session = common::Session::piped(computer.record.parent().unwrap());
    session.env = computer.env();
    session.services.secret_store = Some(store.clone());
    session.services.open_browser = follow;
    let failed = session.run(&["mcp", "link", &host.base, "--file", &computer.record.display().to_string()]);
    assert_eq!(failed.status, 1, "{failed:?}");
    assert!(failed.stderr.contains("the sign-in could not be saved"), "{failed:?}");
    assert_eq!(host.seen.lock().unwrap().token_requests, ["refresh_token", "authorization_code"]);
    assert_said_after_the_check(&failed.stderr);
    assert!(failed.stderr.contains(EARLIER_LINK_MAY_BE_REFUSED), "{failed:?}");
    assert_eq!(settings::load(&computer.env()).unwrap().link.unwrap().computer_id, COMPUTER_ID);
}

/// From npx, the host welcomes the check, and then installing `ath` fails.
/// The message says what the host changed.
#[cfg(unix)]
#[test]
fn an_install_that_fails_after_the_check_says_what_the_host_changed() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let (session, _, _) = from_npx(&computer, &store, true);
    let npm = computer.home.join("bin/npm");
    std::fs::write(&npm, "#!/bin/sh\necho 'invented install failure' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
    let failed = session.run(&["mcp", "link", &host.base, "--file", &computer.record.display().to_string()]);
    assert_eq!(failed.status, 1, "{failed:?}");
    assert!(failed.stderr.contains("invented install failure"), "{failed:?}");
    assert_eq!(host.seen.lock().unwrap().hellos.len(), 1, "the host welcomed the check");
    assert_said_after_the_check(&failed.stderr);
    assert!(!failed.stderr.contains(EARLIER_LINK_MAY_BE_REFUSED), "there was no earlier link: {failed:?}");
    assert_eq!(settings::load(&computer.env()).unwrap().link, None, "nothing is linked on this computer");
}

/// The host welcomes the check, and then the link's settings cannot be saved.
/// The message says what the host changed, and that nothing is linked on this
/// computer.
#[test]
fn link_settings_that_cannot_be_saved_after_the_check_say_what_the_host_changed() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let session = session(&computer, &store);
    // A folder where the settings' lock file should be makes every change of
    // the settings fail. Reading them still works, so the command gets as far
    // as saving the link.
    let lock = settings::folder(&computer.env()).unwrap().join(format!("{}.lock", settings::FILE_NAME));
    std::fs::create_dir_all(&lock).unwrap();
    let failed = session.run(&["mcp", "link", &host.base, "--file", &computer.record.display().to_string()]);
    assert_eq!(failed.status, 1, "{failed:?}");
    assert!(failed.stderr.contains(&format!("cannot open {}", lock.display())), "{failed:?}");
    assert_eq!(host.seen.lock().unwrap().hellos.len(), 1, "the host welcomed the check");
    assert!(failed.stderr.contains("nothing is linked on this computer now"), "{failed:?}");
    assert_said_after_the_check(&failed.stderr);
    assert!(!failed.stderr.contains(EARLIER_LINK_MAY_BE_REFUSED), "{failed:?}");
    assert_eq!(store.get(&relay::account(&host.base)), None, "the sign-in was deleted");
    assert_eq!(settings::load(&computer.env()).unwrap().link, None);
    assert!(!computer.login_item().exists());
}

#[test]
fn link_keeps_what_another_command_saved_while_the_browser_was_open() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let mut session = session(&computer, &store);
    session.services.open_browser = follow_while_another_command_saves;
    *SAVED_MEANWHILE.lock().unwrap() = Some((computer.env(), "cursor"));
    let record = computer.record.display().to_string();
    let linked = session.run(&["mcp", "link", &host.base, "--file", &record]);
    *SAVED_MEANWHILE.lock().unwrap() = None;
    assert_eq!(linked.status, 0, "{linked:?}");
    let saved = settings::load(&computer.env()).unwrap();
    assert!(saved.link.is_some());
    // An app with an entry and no settings would have full access (D388).
    assert_eq!(saved.apps["cursor"].access, Access::ReadOnly, "Cursor's settings are kept");

    // A failure after the sign-in clears only the link, and keeps what another
    // command saved while the browser was open.
    let mut saved = saved;
    saved.link = None;
    settings::save(&computer.env(), &saved).unwrap();
    // A folder where the login item's file should be makes adding it fail.
    std::fs::remove_file(computer.login_item()).unwrap();
    std::fs::create_dir_all(computer.login_item()).unwrap();
    *SAVED_MEANWHILE.lock().unwrap() = Some((computer.env(), "vscode"));
    let failed = session.run(&["mcp", "link", &host.base, "--file", &record]);
    *SAVED_MEANWHILE.lock().unwrap() = None;
    assert_eq!(failed.status, 1, "{failed:?}");
    assert!(failed.stderr.contains("login item could not be added"), "{failed:?}");
    // The host welcomed the check before the login item failed, so the
    // message says what the host changed. The sign-in is deleted and the
    // earlier link does not start again, so it does not say the earlier link
    // may be refused.
    assert!(failed.stderr.contains("nothing is linked on this computer now"), "{failed:?}");
    assert_said_after_the_check(&failed.stderr);
    assert!(!failed.stderr.contains(EARLIER_LINK_MAY_BE_REFUSED), "{failed:?}");
    let saved = settings::load(&computer.env()).unwrap();
    assert_eq!(saved.link, None);
    assert_eq!(saved.apps["cursor"].access, Access::ReadOnly);
    assert_eq!(saved.apps["vscode"].access, Access::ReadOnly, "VS Code's settings are kept");
}

#[test]
fn a_host_that_names_another_hosts_resource_gets_no_sign_in() {
    // RFC 9728 section 3.3: the metadata's resource must be the address it was
    // read from, or a host could get a token that works on another host.
    let evil = Host::start();
    evil.script.lock().unwrap().resource = Some("https://records.victim.example".to_string());
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let session = session(&computer, &store);
    let record = computer.record.display().to_string();
    let linked = session.run(&["mcp", "link", &evil.base, "--file", &record]);
    assert_eq!(linked.status, 1, "{linked:?}");
    assert!(linked.stderr.contains("https://records.victim.example"), "{linked:?}");
    let to = computer.home.join("copy.ath.sqlite").display().to_string();
    let connected = session.run(&["host", "connect", &evil.base, "--client-id", COMPUTER_APP, "--to", &to]);
    assert_eq!(connected.status, 1, "{connected:?}");
    assert!(connected.stderr.contains("https://records.victim.example"), "{connected:?}");
    assert!(evil.seen.lock().unwrap().token_requests.is_empty(), "the athlete was never sent to sign in");
    assert_eq!(evil.hellos(), 0);

    // Plain http:// is for a test host on this computer only, and these are
    // names on the internet.
    for address in ["http://localhost.evil.example", "http://127.0.0.1.evil.example", "http://localhost@evil.example"] {
        for words in [
            vec!["host", "connect", address, "--client-id", COMPUTER_APP, "--to", &to],
            vec!["host", "test-kit", address, "--client-id", COMPUTER_APP],
        ] {
            let refused = session.run(&words);
            assert_eq!(refused.status, 1, "{words:?}: {refused:?}");
            assert!(refused.stderr.contains("must start with https://"), "{words:?}: {refused:?}");
        }
    }

    // The host's own address, with or without a trailing slash, is accepted.
    let host = Host::start();
    host.script.lock().unwrap().resource = Some(format!("{}/", host.base));
    assert_eq!(session.run(&["mcp", "link", &host.base, "--file", &record]).status, 0);
}

#[test]
fn link_refuses_a_host_that_cannot_take_this_computer_and_changes_nothing() {
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let session = session(&computer, &store);
    let record = computer.record.display().to_string();

    let no_connector = Host::start();
    no_connector.script.lock().unwrap().connector = false;
    let refused = session.run(&["mcp", "link", &no_connector.base, "--file", &record]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("runs no hosted connector"), "{refused:?}");

    let no_client = Host::start();
    no_client.script.lock().unwrap().computer_client = None;
    let refused = session.run(&["mcp", "link", &no_client.base, "--file", &record]);
    assert!(refused.stderr.contains("names no app for computers"), "{refused:?}");

    // The host refuses a computer the athlete unlinked on its account page (D389).
    let unlinked = Host::start();
    unlinked.then(vec![Step::Close(4001, "This computer was unlinked on the host's account page.")]);
    let refused = session.run(&["mcp", "link", &unlinked.base, "--file", &record]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("Allow again") && refused.stderr.contains("Nothing was changed"), "{refused:?}");

    let plain = session.run(&["mcp", "link", "http://records.example.org", "--file", &record]);
    assert!(plain.stderr.contains("must start with https://"), "{plain:?}");

    for host in [&no_connector, &no_client, &unlinked] {
        assert_eq!(store.get(&relay::account(&host.base)), None, "no sign-in was kept");
    }
    assert_eq!(settings::load(&computer.env()).unwrap().link, None);
    assert!(!computer.login_item().exists());
}

// ---- ath mcp link --run ---------------------------------------------------------------------

#[test]
fn the_link_runs_calls_and_pings_and_stops_when_the_host_unlinks_it() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    host.then(vec![
        Step::Welcome,
        Step::Ask(call("1", "stats", json!({}))),
        Step::Ask(call_in("2", "import", json!({ "path": "/Users/athlete/private.zip" }), Mode::Preview)),
        Step::Ask(ping()),
        Step::Ask(call_approved("3", "log", json!({ "entry": ["sore quads 4/5"] }), Mode::Preview, Access::ReadOnly)),
        Step::Close(4001, "This computer was unlinked on the host's account page."),
    ]);
    let mut waits = Waits::allowing(5);
    let (status, log) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0, "{log}");
    assert!(waits.waits.is_empty(), "a stop does not wait: {log}");

    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.hellos.len(), 1);
    assert_eq!(seen.hellos[0].1["database_id"], computer.database_id());
    // The link process names this computer, and takes no link from another.
    assert_eq!(seen.hellos[0].1["computer_id"], COMPUTER_ID);
    assert!(seen.hellos[0].1.get("new_link").is_none(), "{}", seen.hellos[0].1);
    let stats = &seen.answers[0];
    assert_eq!(stats["type"], "done");
    assert_eq!(stats["id"], "1");
    assert_eq!(stats["executed"]["ran"]["status"], 0, "{stats}");
    assert!(stats["executed"]["value"].is_object(), "the command's real result: {stats}");
    let import = &seen.answers[1];
    assert!(import["refused"].as_str().unwrap().contains("hosted connector"), "no file on this computer: {import}");
    assert_eq!(seen.answers[2], json!({ "type": "pong" }));
    // The chat app's approval applies as the host sends it, and only the host
    // can change it.
    let log_call = seen.answers[3]["refused"].as_str().unwrap();
    assert!(
        log_call.contains("does not include log")
            && log_call.contains("withdraw this app on the host's account page, then ask in the chat again"),
        "the account page only withdraws an app: {log_call}"
    );
    assert!(!log_call.contains("linked computer"), "no setting on the computer changes it: {log_call}");
    drop(seen);

    let state = link_state(&computer);
    assert_eq!(state.phase, Phase::Stopped);
    assert!(state.detail.contains("Allow again"), "{state:?}");
    assert!(log.contains("Linked to"), "{log}");
    // The sign-in stays; the athlete may allow the computer again.
    assert!(store.get(&relay::account(&host.base)).is_some());
}

/// The demo's workout. Erasing it removes 9 records: the workout and the
/// records that depend on it.
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";

/// A call of `erase` that the athlete confirmed on the host, with the code of
/// the list the form named, or without one.
fn erase_confirmed(id: &str, list: Option<&str>) -> String {
    let inputs = json!({ "record_id": WORKOUT, "revision": 1 });
    let mut message: Value = serde_json::from_str(&call_in(id, "erase", inputs, Mode::Save)).unwrap();
    message["call"]["confirmation"] = json!(WORKOUT);
    if let Some(list) = list {
        message["call"]["confirmed_list"] = json!(list);
    }
    message.to_string()
}

/// The code of what erasing the workout removes now.
fn erasure_list(record: &Path) -> String {
    use athleticstandard::store::{OpenOptions, Store};
    let store = Store::open(record, OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap();
    let preview = athleticstandard::package::preview_erasure(&store, WORKOUT, 1).unwrap();
    athleticstandard::store::fingerprint::erasure(
        preview.records.iter().map(|record| (record.record_id.as_str(), record.current_revision)),
        preview.attachments.iter().map(|file| file.record_id.as_str()),
    )
}

#[test]
fn a_linked_computer_erases_only_the_list_the_athlete_confirmed() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    let shown = erasure_list(&computer.record);
    let other = athleticstandard::store::fingerprint::erasure([(WORKOUT, 1)], [] as [&str; 0]);
    host.then(vec![
        Step::Welcome,
        Step::Ask(erase_confirmed("1", None)),
        Step::Ask(erase_confirmed("2", Some(&other))),
        Step::Ask(erase_confirmed("3", Some(&shown))),
        Step::Close(4001, "This computer was unlinked on the host's account page."),
    ]);
    let mut waits = Waits::allowing(5);
    let (status, log) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0, "{log}");
    let seen = host.seen.lock().unwrap();
    // A host that sends no list gets a refusal, and nothing is erased.
    let missing = seen.answers[0]["refused"].as_str().unwrap_or_default();
    assert!(missing.contains("without the list"), "{}", seen.answers[0]);
    // A list that is not the one the record holds now erases nothing.
    let changed = &seen.answers[1]["executed"]["ran"];
    assert_ne!(changed["status"], 0, "{}", seen.answers[1]);
    assert!(changed["stderr"].as_str().unwrap().contains("changed after the preview"), "{changed}");
    // The list the athlete confirmed erases those 9 records, so nothing was
    // erased before.
    let done = &seen.answers[2]["executed"];
    assert_eq!(done["ran"]["status"], 0, "{}", seen.answers[2]);
    assert_eq!(done["value"]["erased_record_ids"].as_array().unwrap().len(), 9, "{done}");
}

#[test]
fn each_close_code_either_stops_the_link_or_links_again_after_a_wait() {
    let cases: [(u16, Option<&str>); 8] = [
        (4000, Some("ath --update")),
        (4002, Some("refused the link")),
        (4003, Some("second computer")),
        // The host ended the link for a goodbye from a computer with the same
        // link settings, such as a copy of this computer's settings folder.
        (4006, Some("same link settings")),
        (1001, None),
        (4004, None),
        (1011, None),
        (1000, None),
    ];
    for (code, stop) in cases {
        let host = Host::start();
        let computer = Computer::new();
        let store = Rc::new(MemorySecretStore::new());
        computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
        host.then(vec![Step::Welcome, Step::Close(code, "closing")]);
        host.then(vec![Step::Welcome, Step::Close(4001, "")]);
        let mut waits = Waits::allowing(5);
        let (status, log) = run_link(&computer, &store, &mut waits);
        assert_eq!(status, 0, "{code}: {log}");
        let hellos = host.hellos();
        match stop {
            Some(expected) => {
                assert_eq!(hellos, 1, "{code} stops the link");
                assert!(waits.waits.is_empty(), "{code}");
                let state = link_state(&computer);
                assert_eq!(state.phase, Phase::Stopped);
                assert!(state.detail.contains(expected), "{code}: {state:?}");
                assert!(state.detail.contains("The host said: closing"), "{code}: {state:?}");
            }
            None => {
                assert_eq!(hellos, 2, "{code} links again: {log}");
                assert_eq!(waits.waits.len(), 1, "{code} waits once: {log}");
                assert!(waits.waits[0] >= Duration::from_secs(2), "{code} never spins");
                if code == 1001 || code == 4004 {
                    assert!(waits.waits[0] < Duration::from_secs(3), "{code} is tried again soon");
                }
                assert!(link_state(&computer).detail.contains("Allow again"), "the second link was unlinked");
            }
        }
        // One sign-in served both links.
        assert_eq!(host.seen.lock().unwrap().token_requests, ["refresh_token"], "{code}");
    }
}

#[test]
fn an_answer_too_large_for_the_link_is_refused_and_the_link_stays() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    host.then(vec![
        Step::Welcome,
        Step::Ask(call("big", "records_list", json!({ "limit": 1000000 }))),
        Step::Ask(ping()),
        Step::Close(4001, ""),
    ]);
    // A link that broke would link again; this ends that one, so the test
    // fails rather than waits.
    host.then(vec![Step::Welcome, Step::Close(4001, "")]);
    let mut waits = Waits::allowing(5);
    let mut log = Vec::new();
    let status = runner(&computer, &store, &mut waits, &mut log, huge_answer).run();
    let log = String::from_utf8(log).unwrap();
    assert_eq!(status, 0, "{log}");
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.hellos.len(), 1, "the link stayed: {log}");
    assert_eq!(seen.answers[0]["id"], "big");
    let refused = seen.answers[0]["refused"].as_str().unwrap_or_default();
    assert!(refused.contains("48 MiB") && refused.contains("Ask for less"), "{}", seen.answers[0]);
    assert_eq!(seen.answers[1], json!({ "type": "pong" }), "the link still answers");
}

#[test]
fn the_computer_answers_pings_while_a_long_call_runs() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    host.then(vec![
        Step::Welcome,
        Step::Send(call("slow", "stats", json!({}))),
        Step::Send(ping()),
        Step::PingFrame,
        Step::Read,
        Step::Read,
        Step::Close(4001, ""),
    ]);
    let mut waits = Waits::allowing(5);
    let mut log = Vec::new();
    let status = runner(&computer, &store, &mut waits, &mut log, slow_answer).run();
    let log = String::from_utf8(log).unwrap();
    assert_eq!(status, 0, "{log}");
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.answers[0], json!({ "type": "pong" }), "the ping is answered before the call ends");
    assert_eq!(seen.answers[1]["id"], "slow");
    assert_eq!(seen.answers[1]["executed"]["ran"]["status"], 0, "{}", seen.answers[1]);
    assert!(seen.pongs >= 1, "the ping frame is answered too");
}

#[test]
fn a_replaced_record_is_linked_again_under_its_own_database_id() {
    // Another record, with another database ID.
    let elsewhere = common::private_folder();
    let other = elsewhere.path().join("athlete.ath.sqlite");
    let made = common::Session::piped(elsewhere.path()).run(&["init", "--yes", "--no-skill"]);
    assert_eq!(made.status, 0, "{made:?}");
    let other_id = relay::database_id(&other).unwrap();

    // A call that arrives after the file was replaced is not run on it.
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    let first_id = computer.database_id();
    assert_ne!(first_id, other_id);
    host.then(vec![
        Step::Welcome,
        Step::Replace(computer.record.clone(), other.clone()),
        Step::Ask(call("1", "stats", json!({}))),
        Step::HoldFor(Duration::from_secs(3)),
    ]);
    host.then(vec![Step::Welcome, Step::Close(4001, "")]);
    let (status, log) = run_link(&computer, &store, &mut Waits::allowing(5));
    assert_eq!(status, 0, "{log}");
    let seen = host.seen.lock().unwrap();
    let refused = seen.answers[0]["refused"].as_str().unwrap_or_default();
    assert!(refused.contains("replaced"), "the call ran on a record it was not approved for: {}", seen.answers[0]);
    assert_eq!(seen.hellos.len(), 2, "{log}");
    assert_eq!(seen.hellos[0].1["database_id"], first_id);
    assert_eq!(seen.hellos[1].1["database_id"], other_id, "the new record links under its own ID");
    drop(seen);

    // A link with no call notices it at its next check.
    let host = Host::start();
    let computer = Computer::new();
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    host.then(vec![
        Step::Welcome,
        Step::Replace(computer.record.clone(), other.clone()),
        Step::HoldFor(Duration::from_secs(3)),
    ]);
    host.then(vec![Step::Welcome, Step::Close(4001, "")]);
    let (status, log) = run_link(&computer, &store, &mut Waits::allowing(5));
    assert_eq!(status, 0, "{log}");
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.hellos.len(), 2, "{log}");
    assert_eq!(seen.hellos[1].1["database_id"], other_id);
}

#[test]
fn a_stop_lasts_past_the_next_login_until_the_athlete_links_again() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    // Another computer with a copy of the record linked it.
    host.then(vec![Step::Welcome, Step::Close(4003, "This computer linked again on another connection.")]);
    let (status, _) = run_link(&computer, &store, &mut Waits::allowing(5));
    assert_eq!(status, 0);
    let stopped = link_state(&computer);
    assert_eq!(stopped.phase, Phase::Stopped);

    // The next login starts the process again, and it ends at once, so the
    // link does not move back to this computer by itself. (A link it made
    // anyway would be closed, and the test would fail rather than wait.)
    host.then(vec![Step::Welcome, Step::Close(4001, "")]);
    let (status, log) = run_link(&computer, &store, &mut Waits::allowing(5));
    assert_eq!(status, 0);
    assert_eq!(host.hellos(), 1, "it did not link again: {log}");
    assert_eq!(link_state(&computer), stopped, "the reason is kept for ath mcp status");
    assert!(log.contains("stopped"), "{log}");

    // ath mcp link clears the stop, and the link starts again.
    relay::clear_state(&computer.env());
    let (status, _) = run_link(&computer, &store, &mut Waits::allowing(5));
    assert_eq!(status, 0);
    assert_eq!(host.hellos(), 2);
}

#[test]
fn a_host_that_closes_before_its_welcome_is_treated_the_same() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    host.then(vec![Step::Close(4000, "This host speaks link protocol 2.")]);
    let mut waits = Waits::allowing(5);
    let (status, _) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0);
    let state = link_state(&computer);
    assert_eq!(state.phase, Phase::Stopped);
    assert!(state.detail.contains("ath --update") && state.detail.contains("protocol 2"), "{state:?}");
}

#[test]
fn an_unreachable_host_is_tried_again_with_a_growing_wait() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    // A port nothing listens on.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("ws://{}/v1/links", closed.local_addr().unwrap());
    drop(closed);
    computer.linked(&host, &dead, &store, Some("invented-refresh-0"));
    let mut waits = Waits::allowing(7);
    let started = Instant::now();
    let (status, log) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0, "the test's waits ended it: {log}");
    assert_eq!(waits.waits.len(), 7);
    assert!(waits.waits[0] >= Duration::from_secs(2), "{:?}", waits.waits);
    for pair in waits.waits.windows(2) {
        assert!(pair[1] > pair[0], "each wait is longer: {:?}", waits.waits);
    }
    assert!(waits.waits.iter().all(|wait| *wait <= Duration::from_secs(375)), "{:?}", waits.waits);
    assert!(started.elapsed() < Duration::from_secs(20), "seven tries without the waits are quick");
    let state = link_state(&computer);
    assert_eq!(state.phase, Phase::Waiting);
    assert!(state.detail.contains("could not be reached") && state.detail.contains("Trying again in"), "{state:?}");
    // The provider was asked once: the token is kept between tries.
    assert_eq!(host.seen.lock().unwrap().token_requests, ["refresh_token"]);
}

#[test]
fn not_connected_since_is_when_the_link_went_down_not_the_last_try() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("ws://{}/v1/links", closed.local_addr().unwrap());
    drop(closed);
    computer.linked(&host, &dead, &store, Some("invented-refresh-0"));
    let mut waits = Waits::allowing(3);
    waits.takes = Duration::from_millis(1100);
    let started = chrono::Utc::now();
    let (_, log) = run_link(&computer, &store, &mut waits);
    let state = link_state(&computer);
    assert_eq!(state.phase, Phase::Waiting);
    let since = chrono::DateTime::parse_from_rfc3339(&state.since).unwrap();
    // Three tries took more than two seconds; the time shown is the first one.
    assert!(
        since.timestamp() <= started.timestamp() + 1,
        "since {} is the last try, not the first: {log}",
        state.since
    );
}

#[test]
fn a_busy_sign_in_provider_is_tried_again_after_the_wait_it_asks_for() {
    let busy_answers: [(&'static str, Option<u64>, Duration); 4] = [
        ("429 Too Many Requests", Some(7), Duration::from_secs(7)),
        ("429 Too Many Requests", None, Duration::from_secs(2)),
        ("408 Request Timeout", None, Duration::from_secs(2)),
        ("425 Too Early", Some(3), Duration::from_secs(3)),
    ];
    for (busy, retry_after, least) in busy_answers {
        let host = Host::start();
        let computer = Computer::new();
        let store = Rc::new(MemorySecretStore::new());
        computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
        host.script.lock().unwrap().busy.push_back((busy, retry_after));
        host.then(vec![Step::Welcome, Step::Close(4001, "")]);
        let mut waits = Waits::allowing(5);
        let (status, log) = run_link(&computer, &store, &mut waits);
        assert_eq!(status, 0, "{busy}: {log}");
        assert_eq!(waits.waits.len(), 1, "{busy} is a wait, not a stop: {log}");
        assert!(waits.waits[0] >= least, "{busy} waits at least {least:?}: {:?}", waits.waits);
        assert_eq!(host.hellos(), 1, "{busy}: the next try links: {log}");
        assert_eq!(host.seen.lock().unwrap().token_requests, ["refresh_token", "refresh_token"], "{busy}");
    }
}

#[test]
fn a_missing_sign_in_waits_and_a_refused_one_stops() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, None);
    let mut waits = Waits::allowing(3);
    let (status, _) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0);
    assert_eq!(waits.waits.len(), 3, "a password store that is not ready yet is tried again");
    assert!(waits.waits[1] > waits.waits[0]);
    let state = link_state(&computer);
    assert_eq!(state.phase, Phase::Waiting);
    assert!(state.detail.contains("holds no sign-in"), "{state:?}");
    assert_eq!(host.hellos(), 0, "nothing reached the host");
    assert!(host.seen.lock().unwrap().token_requests.is_empty());

    store.set(&relay::account(&host.base), "invented-refresh-ended").unwrap();
    host.script.lock().unwrap().refused.push("invented-refresh-ended".to_string());
    let mut waits = Waits::allowing(3);
    let (status, _) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0);
    assert!(waits.waits.is_empty(), "a refused sign-in stops at once");
    let state = link_state(&computer);
    assert_eq!(state.phase, Phase::Stopped);
    assert!(state.detail.contains("refused this computer's saved sign-in"), "{state:?}");
    assert!(state.detail.contains("ath mcp link"), "{state:?}");
    assert_eq!(host.hellos(), 0);
}

#[test]
fn a_new_sign_in_that_cannot_be_saved_is_kept_and_used_for_the_next_renewal() {
    let host = Host::start();
    host.script.lock().unwrap().rotate = true;
    let computer = Computer::new();
    let memory = MemorySecretStore::new();
    computer.linked(&host, &host.links(), &memory, Some("invented-refresh-0"));
    // The first link's token stops working, so the second link needs a renewal.
    host.then(vec![Step::Welcome, Step::Forget, Step::Close(1011, "")]);
    host.then(vec![Step::Welcome, Step::Close(4001, "")]);
    let store: Rc<dyn SecretStore> = Rc::new(NoSaves(memory));
    let mut waits = Waits::allowing(5);
    let mut log = Vec::new();
    let mut runner = Runner::new(computer.env(), store.clone(), &mut waits, &mut log);
    runner.tick = Duration::from_millis(100);
    let status = runner.run();
    let log = String::from_utf8(log).unwrap();
    assert_eq!(status, 0, "{log}");
    assert_eq!(host.hellos(), 2, "the second renewal used the new sign-in, not the ended one: {log}");
    assert!(link_state(&computer).detail.contains("Allow again"), "{log}");
    assert!(log.contains("could not be saved"), "the athlete is told: {log}");
    assert!(!log.contains(".."), "one period ends each sentence: {log}");
}

#[test]
fn a_refused_token_is_renewed_once_and_a_new_one_that_is_refused_stops() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    // The first link's token stops working while it is open.
    host.then(vec![Step::Welcome, Step::Forget, Step::Close(1011, "")]);
    host.then(vec![Step::Welcome, Step::Close(4001, "")]);
    let mut waits = Waits::allowing(5);
    let (status, log) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0, "{log}");
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.hellos.len(), 2, "{log}");
    assert_ne!(seen.hellos[0].0, seen.hellos[1].0, "the second link has a new token");
    assert_eq!(seen.token_requests, ["refresh_token", "refresh_token"]);
    drop(seen);
    assert_eq!(store.get(&relay::account(&host.base)).as_deref(), Some("invented-refresh-2"));

    // A host that refuses every token stops the link after one new token.
    let refusing = Host::start();
    refusing.script.lock().unwrap().refuse_all = true;
    let other = Computer::new();
    other.linked(&refusing, &refusing.links(), &store, Some("invented-refresh-0"));
    let mut waits = Waits::allowing(5);
    let (status, log) = run_link(&other, &store, &mut waits);
    assert_eq!(status, 0, "{log}");
    assert!(waits.waits.is_empty(), "{log}");
    assert_eq!(refusing.seen.lock().unwrap().token_requests, ["refresh_token"], "one new token, then a stop");
    let state = link_state(&other);
    assert_eq!(state.phase, Phase::Stopped);
    assert!(state.detail.contains("refused the sign-in (401)"), "{state:?}");
}

#[test]
fn unlinking_while_linked_ends_the_link_at_once() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    let env = computer.env();
    let seen = host.seen.clone();
    let remover = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        while seen.lock().unwrap().hellos.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut saved = settings::load(&env).unwrap();
        saved.link = None;
        settings::save(&env, &saved).unwrap();
    });
    let mut waits = Waits::allowing(5);
    let started = Instant::now();
    let (status, log) = run_link(&computer, &store, &mut waits);
    remover.join().unwrap();
    assert_eq!(status, 0, "{log}");
    assert!(started.elapsed() < Duration::from_secs(10), "{log}");
    assert!(log.contains("ath mcp unlink"), "{log}");
    // The computer said goodbye, so the host forgets the link.
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.seen.lock().unwrap().closed_by_computer.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(host.seen.lock().unwrap().closed_by_computer, [Some(athleticstandard::mcp::link::CLOSE_GOODBYE)]);
}

/// Run the link with `answer`, and ask it to stop, as SIGTERM does, once the
/// host saw its hello and the call it sent has started. `unlink` first removes
/// the link from the settings, as `ath mcp unlink` does before it stops the
/// login item.
fn stop_while_a_call_runs(unlink: bool) -> (Host, Computer, i32, Duration) {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    host.then(vec![Step::Welcome, Step::Send(call("slow", "stats", json!({}))), Step::Hold]);
    let stop: &'static std::sync::atomic::AtomicBool = Box::leak(Box::new(std::sync::atomic::AtomicBool::new(false)));
    let (seen, env) = (host.seen.clone(), computer.env());
    let asker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        while seen.lock().unwrap().hellos.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(200));
        if unlink {
            settings::update(&env, |saved| {
                saved.link = None;
                Ok(())
            })
            .unwrap();
        }
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let mut waits = Waits::allowing(5);
    let mut log = Vec::new();
    let mut runner = runner(&computer, &store, &mut waits, &mut log, slow_answer);
    runner.stop = stop;
    let started = Instant::now();
    let status = runner.run();
    let took = started.elapsed();
    asker.join().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.seen.lock().unwrap().closed_by_computer.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    (host, computer, status, took)
}

#[test]
fn a_stop_from_the_system_lets_the_running_call_finish_then_ends_the_link() {
    let (host, computer, status, took) = stop_while_a_call_runs(false);
    assert_eq!(status, 0);
    assert!(took < Duration::from_secs(10), "{took:?}");
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.answers.len(), 1, "the running call's answer was sent: {:?}", seen.answers);
    assert_eq!(seen.answers[0]["id"], "slow");
    assert_eq!(seen.answers[0]["executed"]["ran"]["status"], 0, "{}", seen.answers[0]);
    assert_eq!(seen.closed_by_computer, [Some(1001)], "going away for now");
    drop(seen);
    let state = link_state(&computer);
    assert_eq!((state.phase, state.lasting), (Phase::Stopped, false), "it starts again at the next login: {state:?}");
}

#[test]
fn a_stop_after_ath_mcp_unlink_says_goodbye() {
    let (host, computer, status, _) = stop_while_a_call_runs(true);
    assert_eq!(status, 0);
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.answers.len(), 1, "{:?}", seen.answers);
    assert_eq!(
        seen.closed_by_computer,
        [Some(athleticstandard::mcp::link::CLOSE_GOODBYE)],
        "the host forgets the link"
    );
    drop(seen);
    assert_ne!(link_state(&computer).phase, Phase::Stopped, "nothing is written for a link that is gone");
}

#[test]
fn a_host_that_goes_quiet_is_left_and_linked_again() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    // With a tick of 100 ms the computer pings after 300 ms and leaves after 1 s.
    host.then(vec![Step::Welcome, Step::Mute(Duration::from_secs(3))]);
    host.then(vec![Step::Welcome, Step::Close(4001, "")]);
    let mut waits = Waits::allowing(5);
    let (status, log) = run_link(&computer, &store, &mut waits);
    assert_eq!(status, 0, "{log}");
    assert_eq!(host.hellos(), 2, "{log}");
    assert_eq!(waits.waits.len(), 1, "{log}");
    assert!(log.contains("sent nothing for too long"), "{log}");
}

// ---- ath --update ---------------------------------------------------------------------------

fn current_version() -> Result<String, String> {
    Ok(athleticstandard::cli::runtime::VERSION.to_string())
}

#[test]
fn an_update_points_the_link_at_the_installed_program() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    computer.linked(&host, &host.links(), &store, Some("invented-refresh-0"));
    let env = computer.env();
    let mut saved = settings::load(&env).unwrap();
    saved.link.as_mut().unwrap().program = PathBuf::from("/gone/away/ath");
    settings::save(&env, &saved).unwrap();
    let mut session = session(&computer, &store);
    let program = installed_globally(&computer, &mut session);

    let out = session.run(&["--update"]);
    assert_eq!(out.status, 0, "{out:?}");
    assert!(out.stdout.contains(&format!("pointed the link to {} at", host.base)), "{out:?}");
    let item: Value = serde_json::from_str(&std::fs::read_to_string(computer.login_item()).unwrap()).unwrap();
    // The login item starts the installed program on every system (D396).
    assert_eq!(item["program"], program.display().to_string());
    assert_eq!(settings::load(&env).unwrap().link.unwrap().program, program);

    // A link whose program is there is left alone.
    let again = session.run(&["--update"]);
    assert!(!again.stdout.contains("pointed the link"), "{again:?}");
}

/// A global npm install of ath, as the npm launcher reports it, for `ath
/// --update` in `session`. Returns its program.
fn installed_globally(computer: &Computer, session: &mut common::Session) -> PathBuf {
    let package = computer.home.join("global/lib/node_modules/athleticstandard");
    let native = package.join("native").join(athleticstandard::mcp::install::native_target());
    std::fs::create_dir_all(&native).unwrap();
    std::fs::write(package.join("package.json"), "{\"name\":\"athleticstandard\"}").unwrap();
    let program = native.join(if cfg!(windows) { "ath.exe" } else { "ath" });
    std::fs::copy(env!("CARGO_BIN_EXE_ath"), &program).unwrap();
    session.env.insert("ATH_INSTALL_PATHS".to_string(), package.display().to_string());
    session.services.latest_version = current_version;
    program
}

/// Write the link's state as a link process of `version` would.
fn write_state(computer: &Computer, phase: &str, version: &str, lasting: bool, close_code: Option<u16>) {
    let state = json!({
        "phase": phase,
        "since": "2026-12-26T09:00:00Z",
        "detail": "Linked.",
        // This test's own process, so it counts as running.
        "process": std::process::id(),
        "lasting": lasting,
        "close_code": close_code,
        "version": version,
    });
    let folder = settings::folder(&computer.env()).unwrap();
    std::fs::write(folder.join(relay::STATE_FILE), state.to_string()).unwrap();
}

#[test]
fn an_update_starts_the_link_again_so_it_runs_the_new_program() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let mut session = session(&computer, &store);
    let record = computer.record.display().to_string();
    assert_eq!(session.run(&["mcp", "link", &host.base, "--file", &record]).status, 0);
    installed_globally(&computer, &mut session);
    let starts = || -> u64 {
        let item: Value = serde_json::from_str(&std::fs::read_to_string(computer.login_item()).unwrap()).unwrap();
        item["starts"].as_u64().unwrap()
    };
    let version = athleticstandard::cli::runtime::VERSION;

    // A link process of an older version is started again with this one.
    write_state(&computer, "connected", "3.2.9", false, None);
    let out = session.run(&["--update"]);
    assert_eq!(out.status, 0, "{out:?}");
    assert!(
        out.stdout.contains(&format!("started the link to {} again, so it runs ath {version}", host.base)),
        "{out:?}"
    );
    assert_eq!(starts(), 2);

    // A link process of this version is left running.
    write_state(&computer, "connected", version, false, None);
    let out = session.run(&["--update"]);
    assert!(!out.stdout.contains("started the link"), "{out:?}");
    assert_eq!(starts(), 2);

    // A stop the athlete must act on stays.
    write_state(&computer, "stopped", "3.2.9", true, Some(4003));
    let out = session.run(&["--update"]);
    assert!(!out.stdout.contains("started the link"), "{out:?}");
    assert_eq!(starts(), 2);

    // A stop that asked for an update is what the update answers.
    write_state(&computer, "stopped", "3.2.9", true, Some(4000));
    let out = session.run(&["--update"]);
    assert!(out.stdout.contains("started the link"), "{out:?}");
    assert_eq!(starts(), 3);
    assert!(relay::read_state(&computer.env()).is_none(), "the stop is cleared, so the link starts");
}

fn newer_version() -> Result<String, String> {
    Ok("99.0.0".to_string())
}

#[test]
fn the_update_before_its_install_keeps_a_stop_and_stops_the_link_only_on_windows() {
    let host = Host::start();
    let computer = Computer::new();
    let store = Rc::new(MemorySecretStore::new());
    let mut session = session(&computer, &store);
    let record = computer.record.display().to_string();
    assert_eq!(session.run(&["mcp", "link", &host.base, "--file", &record]).status, 0);
    installed_globally(&computer, &mut session);
    // A newer version is out, so this run writes the plan the launcher installs.
    session.services.latest_version = newer_version;
    let handoff = computer.home.join("update-plan.json");
    session.env.insert("ATH_UPDATE_HANDOFF".to_string(), handoff.display().to_string());

    // Another computer took the link, so this one keeps a lasting stop.
    write_state(&computer, "stopped", "3.2.9", true, Some(4003));
    let before = relay::read_state(&computer.env()).unwrap();
    let out = session.run(&["--update"]);
    assert!(handoff.is_file(), "the plan was written: {out:?}");
    assert_eq!(relay::read_state(&computer.env()).unwrap(), before, "the lasting stop is kept: {out:?}");
    let item: Value = serde_json::from_str(&std::fs::read_to_string(computer.login_item()).unwrap()).unwrap();
    assert_eq!((item["running"].clone(), item["starts"].clone()), (true.into(), 1.into()), "{item}");

    // On macOS and Linux a running link is not stopped before the install: a
    // running program can be replaced, so a cancelled or failed install leaves
    // it running. On Windows it runs the installed ath.exe in its window
    // (D396), which Windows cannot replace while it runs, so it stops now and
    // the run after the install starts it again.
    write_state(&computer, "connected", "3.2.9", false, None);
    let _ = std::fs::remove_file(&handoff);
    let out = session.run(&["--update"]);
    assert!(handoff.is_file(), "{out:?}");
    let item: Value = serde_json::from_str(&std::fs::read_to_string(computer.login_item()).unwrap()).unwrap();
    if cfg!(windows) {
        assert!(out.stderr.contains("stops while the update installs"), "{out:?}");
        assert_eq!(item["running"], false, "{item}");
    } else {
        assert!(!out.stderr.contains("stops while the update installs"), "{out:?}");
        assert_eq!(item["running"], true, "{item}");
    }
}

// ---- The real program --------------------------------------------------------------------

/// On Windows the login item starts the installed `ath.exe`, which runs in a
/// console window the athlete can see (D396). The window's first line says
/// what it is, and that closing it stops the link. With no link saved, the
/// process says so and ends.
#[cfg(windows)]
#[test]
fn the_link_window_says_that_closing_it_stops_the_link() {
    let folder = common::private_folder();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(["mcp", "link", relay::RUN])
        .current_dir(folder.path())
        .env("USERPROFILE", folder.path())
        .env("APPDATA", folder.path().join("Roaming"))
        .env("LOCALAPPDATA", folder.path().join("Local"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let ended = within(child, Duration::from_secs(20));
    let log = String::from_utf8_lossy(&ended.stderr);
    assert!(log.starts_with(&relay::window_note(None)), "{log}");
    assert!(log.contains("not linked to a hosted connector"), "{log}");
}

/// Stand-ins for the password store's own programs (`security` on macOS,
/// `secret-tool` on Linux) that keep each secret in a file in `folder`, so the
/// real store is never touched.
#[cfg(unix)]
fn stand_in_store(folder: &Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let bin = folder.join("bin");
    let secrets = folder.join("secrets");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&secrets).unwrap();
    let script = format!(
        r#"#!/bin/sh
dir='{}'
key() {{ printf '%s' "$1" | od -An -tx1 | tr -d ' \n'; }}
verb="$1"; shift
account=""; secret=""
while [ $# -gt 0 ]; do
  case "$1" in
    -a|account) account="$2"; shift; shift ;;
    -w) if [ $# -ge 2 ]; then secret="$2"; shift; fi; shift ;;
    *) shift ;;
  esac
done
file="$dir/$(key "$account")"
case "$verb" in
  add-generic-password) printf '%s' "$secret" > "$file" ;;
  store) IFS= read -r secret; printf '%s' "$secret" > "$file" ;;
  find-generic-password|lookup) [ -f "$file" ] || exit 44; cat "$file"; echo ;;
  delete-generic-password|clear) rm -f "$file" ;;
  *) exit 1 ;;
esac
exit 0
"#,
        secrets.display()
    );
    for name in ["security", "secret-tool"] {
        let path = bin.join(name);
        std::fs::write(&path, &script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (bin, secrets)
}

/// The program's output when it ends within `limit`; the test fails otherwise.
fn within(mut child: std::process::Child, limit: Duration) -> std::process::Output {
    let deadline = Instant::now() + limit;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let output = child.wait_with_output().unwrap();
            panic!("ath did not end in time: {}", String::from_utf8_lossy(&output.stderr));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[cfg(unix)]
fn ath(computer: &Computer, bin: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ath"));
    let path = std::env::var("PATH").unwrap_or_default();
    command
        .env_clear()
        .envs(computer.env())
        .env("PATH", format!("{}:{path}", bin.display()))
        .env("ATH_NO_BROWSER", "1")
        .current_dir(computer.record.parent().unwrap());
    command
}

#[cfg(unix)]
#[test]
fn the_real_program_links_runs_a_call_reports_its_status_and_unlinks() {
    use std::process::Stdio;
    let host = Host::start();
    let computer = Computer::new();
    let (bin, secrets) = stand_in_store(&computer.home);
    let record = computer.record.display().to_string();

    // `ath mcp link`: the sign-in address is printed, because no browser opens.
    let mut linking = ath(&computer, &bin)
        .args(["mcp", "link", &host.base, "--file", &record, "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(linking.stderr.take().unwrap());
    let mut said = String::new();
    let address = loop {
        let mut line = String::new();
        assert!(stderr.read_line(&mut line).unwrap() > 0, "no sign-in address: {said}");
        said.push_str(&line);
        if line.starts_with(&format!("{}/authorize?", host.base)) {
            break line.trim().to_string();
        }
    };
    follow(&address).unwrap();
    let mut output = String::new();
    linking.stdout.take().unwrap().read_to_string(&mut output).unwrap();
    assert!(linking.wait().unwrap().success(), "{said}{output}");
    let value: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(value["host"], host.base);
    assert!(computer.login_item().exists());
    assert_eq!(std::fs::read_dir(&secrets).unwrap().count(), 1, "the sign-in is in the stand-in store");

    // `ath mcp link --run`, as the login item starts it.
    host.then(vec![
        Step::Welcome,
        Step::Ask(call("7", "records_list", json!({ "type": "benchmark_result" }))),
        Step::Ask(ping()),
        Step::Close(4001, "This computer was unlinked on the host's account page."),
    ]);
    let child = ath(&computer, &bin)
        .args(["mcp", "link", "--run"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let running = within(child, Duration::from_secs(60));
    let log = String::from_utf8_lossy(&running.stderr);
    assert!(running.status.success(), "a stop exits 0, so the login item does not start it again: {log}");
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen.hellos.len(), 2, "the check, then the link");
    assert_eq!(seen.answers[0]["id"], "7");
    assert_eq!(seen.answers[0]["executed"]["ran"]["status"], 0, "{}", seen.answers[0]);
    assert_eq!(seen.answers[1], json!({ "type": "pong" }));
    drop(seen);

    let status = ath(&computer, &bin).args(["mcp", "status", "--json"]).output().unwrap();
    let status: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(status["link"]["phase"], "stopped");
    assert_eq!(status["link"]["running"], false);
    assert!(status["link"]["detail"].as_str().unwrap().contains("Allow again"), "{status}");

    // `ath mcp unlink` removes the login item, the sign-in, and the settings.
    let unlinked = ath(&computer, &bin).args(["mcp", "unlink", "--json"]).output().unwrap();
    assert!(unlinked.status.success(), "{}", String::from_utf8_lossy(&unlinked.stderr));
    let value: Value = serde_json::from_slice(&unlinked.stdout).unwrap();
    assert_eq!(value["host"], host.base);
    assert_eq!(value["login_item_removed"], true);
    assert!(!computer.login_item().exists());
    assert_eq!(std::fs::read_dir(&secrets).unwrap().count(), 0, "the sign-in is gone");
    assert_eq!(settings::load(&computer.env()).unwrap().link, None);
    assert!(relay::read_state(&computer.env()).is_none());
    let again = ath(&computer, &bin).args(["mcp", "unlink"]).output().unwrap();
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("not linked"));
    let run = ath(&computer, &bin).args(["mcp", "link", "--run"]).output().unwrap();
    assert!(run.status.success(), "with no link the process ends at once");
}

#[cfg(unix)]
#[test]
fn the_real_program_never_spins_when_the_host_is_unreachable() {
    use std::process::Stdio;
    let host = Host::start();
    let computer = Computer::new();
    let (bin, secrets) = stand_in_store(&computer.home);
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("ws://{}/v1/links", closed.local_addr().unwrap());
    drop(closed);
    computer.linked(&host, &dead, &MemorySecretStore::new(), None);
    // The stand-in store holds the sign-in, as `ath mcp link` leaves it.
    let account = relay::account(&host.base);
    let key: String = account.bytes().map(|byte| format!("{byte:02x}")).collect();
    std::fs::write(secrets.join(key), "invented-refresh-0").unwrap();

    let mut child = ath(&computer, &bin)
        .args(["mcp", "link", "--run"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(3500));
    let _ = child.kill();
    let output = child.wait_with_output().unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    let tries = log.matches("Trying again in").count();
    assert!((1..=2).contains(&tries), "a 2 second wait, then a 4 second one: {log}");
    assert!(log.contains("Trying again in 2 seconds"), "{log}");
    assert_eq!(host.seen.lock().unwrap().token_requests, ["refresh_token"], "{log}");
}

#[cfg(unix)]
#[test]
fn the_real_program_ends_cleanly_when_stopped_and_removes_photos_an_ended_call_left() {
    use std::process::Stdio;
    let host = Host::start();
    let computer = Computer::new();
    let (bin, secrets) = stand_in_store(&computer.home);
    computer.linked(&host, &host.links(), &MemorySecretStore::new(), None);
    let account = relay::account(&host.base);
    let key: String = account.bytes().map(|byte| format!("{byte:02x}")).collect();
    std::fs::write(secrets.join(key), "invented-refresh-0").unwrap();
    // A folder of received photos that a call ended by force left an hour ago,
    // and one that a call running in another process uses now.
    let temporary = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let name = |which: &str| {
        format!("{}test-{which}-{}", athleticstandard::mcp::files::FOLDER_PREFIX, uuid::Uuid::new_v4().simple())
    };
    let left = temporary.join(name("left"));
    std::fs::create_dir_all(left.join("0")).unwrap();
    std::fs::write(left.join("0/whiteboard.jpg"), b"\xff\xd8\xff").unwrap();
    let an_hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::open(&left).unwrap().set_modified(an_hour_ago).unwrap();
    let in_use = temporary.join(name("in-use"));
    std::fs::create_dir_all(&in_use).unwrap();

    host.then(vec![Step::Welcome, Step::Hold]);
    let child = ath(&computer, &bin)
        .env("TMPDIR", &temporary)
        .args(["mcp", "link", "--run"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while host.hellos() == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(host.hellos(), 1);
    // launchctl bootout and systemctl stop send SIGTERM.
    let sent = std::process::Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap();
    assert!(sent.success());
    let ended = within(child, Duration::from_secs(20));
    let log = String::from_utf8_lossy(&ended.stderr);
    assert!(ended.status.success(), "{log}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.seen.lock().unwrap().closed_by_computer.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(host.seen.lock().unwrap().closed_by_computer, [Some(1001)], "it said it is going away: {log}");
    assert!(!left.exists(), "the photo an ended call left is removed: {log}");
    assert!(in_use.is_dir(), "a folder a running call may use is kept");
    let _ = std::fs::remove_dir_all(&in_use);
    let state = relay::read_state(&computer.env()).unwrap();
    assert_eq!((state.phase, state.lasting), (Phase::Stopped, false), "{state:?}");
}
