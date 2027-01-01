//! `ath mcp link --run`: the process a login item starts, which keeps this
//! computer linked to a hosted connector (spec section 15.2).
//!
//! It keeps one WebSocket open to the link address the host named. Its first
//! message is `hello`, with the record's database ID and this computer's link
//! identity from its link settings, and the host answers `welcome`. The host
//! refuses the hello with code 4003 when another computer ran `ath mcp link`
//! for the record after this one (D407), so an old computer that wakes never
//! takes the link back. It refuses it with code 4002 when it holds no link of
//! the record for this computer, as after that other computer ran `ath mcp
//! unlink`. Each later host message is answered with [`link::answer`], the same
//! tool code as `ath mcp serve`, with the chat app's approval as the host sends
//! it. The host's token never reaches this computer; this computer's own token,
//! from its saved sign-in, is sent only to the host.
//!
//! Each call runs on its own thread, and the link keeps reading while it runs,
//! so the host's `ping` messages and WebSocket ping frames are answered at once.
//! The host closes a link that misses three pings (code 4004), even while a
//! call waits.
//!
//! When the link drops, the process tries again after a wait that doubles each
//! time, from 2 seconds up to 5 minutes, so it never spins. It stops for good,
//! with exit status 0, when the host ends the link on purpose (an update is
//! needed, the athlete unlinked the computer on the host, or the record was
//! linked again on another connection), when the sign-in provider refuses the
//! saved sign-in, and when `ath mcp unlink` removed the link. The login item
//! starts it again after a failure, and at the next login. A stop is saved as
//! lasting, so the process then ends at once, until `ath mcp link` runs again.
//!
//! What the process is doing is kept in [`STATE_FILE`] beside `mcp.json`, so
//! `ath mcp status` can say why chat cannot reach the computer.

use std::collections::BTreeMap;
use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::CloseFrame;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{HandshakeError, Message, WebSocket};

use crate::cli::runtime::VERSION;
use crate::runtime::keyring::SecretStore;
use crate::runtime::sign_in;

use super::link::{
    self, ComputerMessage, HostMessage, CLOSE_GOODBYE, CLOSE_REFUSED, CLOSE_REPLACED, CLOSE_SILENT, CLOSE_STOPPING,
    CLOSE_TOO_MANY, CLOSE_UNLINKED, CLOSE_UPDATE, PROTOCOL,
};
use super::settings::{self, Access, LinkSettings};

/// The word after `ath mcp link` that starts this process. It is not in the
/// command table, so help and the docs never show it.
pub const RUN: &str = "--run";

/// The file in the settings folder that says what the link is doing.
pub const STATE_FILE: &str = "mcp-link-state.json";

/// How long the computer waits to reach the host, and for its welcome.
pub const CONNECT_WAIT: Duration = Duration::from_secs(15);
/// How long one write to the host may take.
const WRITE_WAIT: Duration = Duration::from_secs(30);
/// The largest message the computer reads from the host: a call with up to
/// 25 MiB of files, as base64, and room for its inputs.
const LARGEST_MESSAGE: usize = 48 << 20;
/// The largest answer the computer sends. The host refuses a larger one for
/// its call, and one over its read limit, 64 MiB, would end the whole link.
const LARGEST_ANSWER: usize = 48 << 20;
/// The refusal for a call whose answer is larger than [`LARGEST_ANSWER`].
const TOO_LARGE: &str = "The result is larger than the 48 MiB a linked computer can send, so it was not sent. Ask for less, such as a shorter time range or a smaller limit.";
/// How often a quiet link checks the settings, the clock, and the host.
pub const TICK: Duration = Duration::from_secs(15);
/// The first wait before trying again.
pub const FIRST_WAIT: Duration = Duration::from_secs(2);
/// The longest wait before trying again.
pub const LONGEST_WAIT: Duration = Duration::from_secs(300);
/// The longest wait a sign-in provider's Retry-After is followed for.
const LONGEST_ASKED_WAIT: Duration = Duration::from_secs(1800);
/// A link that stayed up this long starts its waits from the first again.
const STEADY: Duration = Duration::from_secs(60);
/// How long an access token is used when the provider does not say.
const TOKEN_LIFETIME: Duration = Duration::from_secs(300);
/// How often a link with a call running looks for its answer.
const ANSWER_POLL: Duration = Duration::from_millis(50);
/// How long the process waits for running calls before it ends.
const FINISH_WAIT: Duration = Duration::from_secs(60);
/// How long a link the system asked to stop waits for its running calls. A
/// scheduler waits longer than this before it ends the process: launchd 20
/// seconds and systemd 90.
pub const STOP_WAIT: Duration = Duration::from_secs(15);
/// How often a quiet link looks whether the system asked it to stop.
const STOP_CHECK: Duration = Duration::from_secs(1);
/// The stop flag of a runner that nothing asks to stop.
static NEVER: AtomicBool = AtomicBool::new(false);

/// The password-store account of this computer's sign-in to one host.
pub fn account(host: &str) -> String {
    format!("mcp-link:{}", host.trim_end_matches('/'))
}

/// What the link is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Opening the link.
    Connecting,
    /// Linked: chat calls reach this computer.
    Connected,
    /// Not linked now; the process tries again after a wait.
    Waiting,
    /// Not linked, and the process ended. It waits for the athlete.
    Stopped,
}

/// The state the process keeps for `ath mcp status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkState {
    pub phase: Phase,
    /// When this phase began, in UTC.
    pub since: String,
    /// What happened, in a sentence the athlete can read.
    pub detail: String,
    /// The process that wrote it.
    pub process: u32,
    /// The stop lasts until the athlete acts: the process ends at once when the
    /// login item starts it again, until `ath mcp link` clears this state.
    #[serde(default)]
    pub lasting: bool,
    /// The host's close code that stopped the link, if a host stopped it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_code: Option<u16>,
    /// The `ath` version of the process that wrote it, so an update can tell
    /// a link that still runs the old program.
    #[serde(default)]
    pub version: String,
}

/// Read the state the process last wrote, if any.
pub fn read_state(env: &BTreeMap<String, String>) -> Option<LinkState> {
    let path = settings::folder(env).ok()?.join(STATE_FILE);
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Remove the state file.
pub fn clear_state(env: &BTreeMap<String, String>) {
    if let Ok(folder) = settings::folder(env) {
        let _ = std::fs::remove_file(folder.join(STATE_FILE));
    }
}

fn utc(time: SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Why a link could not be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// The host answered and closed the link, with its code and reason.
    Closed(u16, String),
    /// The host refused the token (401 or 403), with its message.
    SignIn(u16, String),
    /// The address cannot be used, so trying again cannot help.
    Address(String),
    /// The host could not be reached, or answered in a way that may pass.
    Unreachable(String),
    /// The hello was sent, and then the host did not answer in time, or the
    /// connection ended before its answer. The host may have acted on the
    /// hello already: for the check of `ath mcp link`, saved the new identity
    /// and closed another computer's link (D407).
    Unanswered(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Closed(code, reason) if reason.is_empty() => {
                write!(formatter, "the host closed the link ({code})")
            }
            OpenError::Closed(code, reason) => write!(formatter, "the host closed the link ({code}): {reason}"),
            OpenError::SignIn(status, message) => {
                write!(formatter, "the host refused the sign-in ({status}): {message}")
            }
            OpenError::Address(message) | OpenError::Unreachable(message) | OpenError::Unanswered(message) => {
                formatter.write_str(message)
            }
        }
    }
}

/// An open link: the WebSocket, and a second handle on its connection for its
/// timeouts.
pub struct Socket {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
}

impl Socket {
    /// How long one read waits. It is set on the stream the WebSocket reads
    /// itself: on Windows a copy of a socket keeps settings of its own, so a
    /// limit set on a copy never ends a read.
    fn set_read_timeout(&self, wait: Option<Duration>) -> std::io::Result<()> {
        match self.socket.get_ref() {
            MaybeTlsStream::Plain(stream) => stream.set_read_timeout(wait),
            MaybeTlsStream::Rustls(stream) => stream.sock.set_read_timeout(wait),
            _ => Ok(()),
        }
    }

    /// Send one message. An answer larger than [`LARGEST_ANSWER`] is not sent:
    /// the call gets a plain refusal instead, so the link stays for the others
    /// (spec section 15.2).
    fn send(&mut self, message: &ComputerMessage) -> tungstenite::Result<()> {
        let mut text = serde_json::to_string(message).expect("computer messages serialize");
        if text.len() > LARGEST_ANSWER {
            if let ComputerMessage::Done { id, .. } = message {
                let refused = ComputerMessage::Done { id: id.clone(), executed: None, refused: Some(TOO_LARGE.into()) };
                text = serde_json::to_string(&refused).expect("computer messages serialize");
            }
        }
        self.socket.send(Message::text(text))
    }

    /// Send a close, and end the link without waiting for the host's answer
    /// to it.
    fn close_now(&mut self, code: CloseCode, reason: &str) {
        let frame = CloseFrame { code, reason: reason.to_string().into() };
        let _ = self.socket.close(Some(frame));
        let _ = self.socket.flush();
    }

    /// Close the link with a normal close.
    pub fn close(self, reason: &str) {
        self.close_with(CloseCode::Normal, reason);
    }

    /// End the link because the athlete removed it with `ath mcp unlink`, so the
    /// host forgets it ([`link::CLOSE_GOODBYE`]).
    pub fn goodbye(self) {
        self.close_with(CloseCode::from(link::CLOSE_GOODBYE), "unlinked with ath mcp unlink");
    }

    fn close_with(mut self, code: CloseCode, reason: &str) {
        let frame = CloseFrame { code, reason: reason.to_string().into() };
        let _ = self.socket.close(Some(frame));
        // Read until the host answers the close, briefly.
        let _ = self.set_read_timeout(Some(Duration::from_secs(2)));
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if self.socket.read().is_err() {
                break;
            }
        }
    }
}

/// True for an address on this computer, which may be reached without TLS for
/// a test host.
pub fn is_loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

/// The host part and the port of a link address, after checking its scheme:
/// `wss://`, or `ws://` on this computer.
pub fn link_host(links: &str) -> Result<(String, u16), String> {
    let request = links.into_client_request().map_err(|_| format!("{links} is not a WebSocket address"))?;
    let uri = request.uri();
    let host = uri.host().ok_or_else(|| format!("{links} names no host"))?.to_string();
    let port = match uri.scheme_str() {
        Some("wss") => uri.port_u16().unwrap_or(443),
        Some("ws") if is_loopback(&host) => uri.port_u16().unwrap_or(80),
        Some("ws") => return Err(format!("{links} is not encrypted; a link address must start with wss://")),
        _ => return Err(format!("{links} is not a WebSocket address; it must start with wss://")),
    };
    Ok((host, port))
}

/// The hello this computer opens a link with: the record's database ID, and
/// the link identity from its settings. `new_link` is true only for the check
/// `ath mcp link` makes, which takes the record's link from any other computer.
pub fn hello(database_id: &str, computer_id: Option<&str>, new_link: bool) -> ComputerMessage {
    ComputerMessage::Hello {
        protocol: PROTOCOL,
        ath_version: VERSION.to_string(),
        database_id: Some(database_id.to_string()),
        computer_id: computer_id.map(str::to_string),
        new_link,
    }
}

/// This computer's link identity from its link settings. Settings written
/// before the identity have none.
pub fn computer_id(link: &LinkSettings) -> Option<&str> {
    Some(link.computer_id.as_str()).filter(|id| !id.is_empty())
}

/// A WebSocket to the host, signed in, before its first message.
type Raw = WebSocket<MaybeTlsStream<TcpStream>>;

fn unreachable(links: &str, error: &dyn std::fmt::Display) -> OpenError {
    OpenError::Unreachable(format!("the link address {links} could not be reached: {error}"))
}

/// Open the link: connect, sign in with `token`, send `hello`, made with
/// [`hello`], and wait for the host's welcome. Returns the open link and the
/// host's version.
pub fn open(links: &str, token: &str, hello: &ComputerMessage, wait: Duration) -> Result<(Socket, String), OpenError> {
    let (mut socket, deadline) = connect(links, token, wait)?;
    let text = serde_json::to_string(hello).expect("computer messages serialize");
    socket.send(Message::text(text)).map_err(|error| unreachable(links, &error))?;
    // From here the host may have acted on the hello, so a failure is
    // `Unanswered`, not `Unreachable`.
    loop {
        if Instant::now() > deadline {
            return Err(OpenError::Unanswered(format!(
                "the link address {links} did not answer this computer's hello in time"
            )));
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                if let Ok(HostMessage::Welcome { host_version, .. }) = serde_json::from_str(&text) {
                    return Ok((Socket { socket }, host_version));
                }
            }
            Ok(Message::Close(frame)) => {
                let _ = socket.flush();
                return Err(closed(frame));
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error)) if quiet(&error) => {}
            Err(error) => {
                return Err(OpenError::Unanswered(format!(
                    "the connection to the link address {links} ended after this computer's hello: {error}"
                )))
            }
        }
    }
}

/// Tell the host to forget this computer's link of the record, for `ath mcp
/// unlink`: connect, sign in with `token`, and send a goodbye in place of a
/// hello, which links nothing and never ends another computer's link. Returns
/// the host's answer, the reason it closed with [`CLOSE_GOODBYE`], which says
/// what it did.
pub fn goodbye(
    links: &str,
    token: &str,
    database_id: &str,
    computer_id: Option<&str>,
    wait: Duration,
) -> Result<String, OpenError> {
    let (mut socket, deadline) = connect(links, token, wait)?;
    let goodbye = ComputerMessage::Goodbye {
        protocol: PROTOCOL,
        database_id: database_id.to_string(),
        computer_id: computer_id.map(str::to_string),
    };
    let text = serde_json::to_string(&goodbye).expect("computer messages serialize");
    socket.send(Message::text(text)).map_err(|error| unreachable(links, &error))?;
    loop {
        if Instant::now() > deadline {
            return Err(OpenError::Unreachable(format!(
                "the link address {links} did not answer this computer's goodbye in time"
            )));
        }
        match socket.read() {
            Ok(Message::Close(frame)) => {
                let _ = socket.flush();
                return match closed(frame) {
                    OpenError::Closed(CLOSE_GOODBYE, reason) => Ok(reason),
                    other => Err(other),
                };
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error)) if quiet(&error) => {}
            Err(error) => return Err(unreachable(links, &error)),
        }
    }
}

/// Connect to the link address and sign in with `token`. Returns the
/// WebSocket and when the host must have answered the first message.
fn connect(links: &str, token: &str, wait: Duration) -> Result<(Raw, Instant), OpenError> {
    let (host, port) = link_host(links).map_err(OpenError::Address)?;
    let unreachable = |error: &dyn std::fmt::Display| unreachable(links, error);
    let addresses: Vec<_> = (host.trim_start_matches('[').trim_end_matches(']'), port)
        .to_socket_addrs()
        .map_err(|error| unreachable(&error))?
        .collect();
    let mut connection = Err(std::io::Error::new(std::io::ErrorKind::NotFound, "the name has no address"));
    for address in &addresses {
        connection = TcpStream::connect_timeout(address, wait);
        if connection.is_ok() {
            break;
        }
    }
    let stream = connection.map_err(|error| unreachable(&error))?;
    let _ = stream.set_nodelay(true);
    stream.set_read_timeout(Some(wait)).map_err(|error| unreachable(&error))?;
    stream.set_write_timeout(Some(WRITE_WAIT)).map_err(|error| unreachable(&error))?;
    let mut request = links.into_client_request().map_err(|error| OpenError::Address(error.to_string()))?;
    let headers = request.headers_mut();
    let bearer =
        format!("Bearer {token}").parse().map_err(|_| OpenError::Address("the token cannot be sent".into()))?;
    headers.insert("Authorization", bearer);
    if let Ok(agent) = format!("ath/{VERSION}").parse() {
        headers.insert("User-Agent", agent);
    }
    let deadline = Instant::now() + wait;
    // A call can carry a photo of up to 25 MiB, about 34 MB as base64 in one
    // message, so frames may be larger than the library's 16 MiB.
    let config = tungstenite::protocol::WebSocketConfig::default()
        .max_frame_size(Some(LARGEST_MESSAGE))
        .max_message_size(Some(LARGEST_MESSAGE));
    let mut attempt = tungstenite::client_tls_with_config(request, stream, Some(config), None);
    let socket = loop {
        match attempt {
            Ok((socket, _)) => break socket,
            Err(HandshakeError::Interrupted(middle)) if Instant::now() < deadline => attempt = middle.handshake(),
            Err(HandshakeError::Interrupted(_)) => {
                return Err(OpenError::Unreachable(format!("the link address {links} did not answer in time")));
            }
            Err(HandshakeError::Failure(tungstenite::Error::Http(response))) => {
                let status = response.status().as_u16();
                let body = response.body().as_deref().map(String::from_utf8_lossy).unwrap_or_default();
                let message = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|value| value["error"]["message"].as_str().map(str::to_string))
                    .unwrap_or_else(|| body.trim().to_string());
                return Err(match status {
                    401 | 403 => OpenError::SignIn(status, message),
                    _ => OpenError::Unreachable(format!("the link address {links} answered {status}: {message}")),
                });
            }
            Err(HandshakeError::Failure(error)) => return Err(unreachable(&error)),
        }
    };
    Ok((socket, deadline))
}

fn closed(frame: Option<CloseFrame>) -> OpenError {
    match frame {
        Some(frame) => OpenError::Closed(u16::from(frame.code), frame.reason.to_string()),
        None => OpenError::Closed(1005, String::new()),
    }
}

/// True for a read that ended because nothing arrived in time, or because a
/// signal came: a read with a time limit is not restarted after one, and the
/// loop then sees the request to stop.
fn quiet(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted
    )
}

/// The record's database ID, which the host names the record by (D389).
pub fn database_id(record: &Path) -> Result<String, String> {
    let options = crate::store::OpenOptions { read_only: true, allow_outdated_schema: true };
    let store = crate::store::Store::open(record, options)
        .map_err(|error| format!("The record at {} cannot be opened: {error}.", record.display()))?;
    Ok(store.metadata().database_id.clone())
}

/// What happens when a host closes the link with `code`: `Some` with what to
/// tell the athlete when the process should stop, or `None` to try again.
pub fn stop_for(code: u16, reason: &str, host: &str) -> Option<String> {
    let ours = match code {
        CLOSE_UPDATE => format!(
            "The host needs another version of ath. Update ath with ath --update, and the link starts again; with another way of updating, run ath mcp link {host} after it."
        ),
        CLOSE_UNLINKED => format!(
            "This computer was unlinked on the host's account page, or its record was deleted there. Choose Allow again there, then run ath mcp link {host} again."
        ),
        CLOSE_REFUSED => "The host refused the link.".to_string(),
        CLOSE_REPLACED => format!(
            "This record was linked again on another connection, such as a second computer with a copy of it, so this link stopped. Run ath mcp link {host} on this computer to take the link back."
        ),
        // Another computer with this computer's link settings, such as a copy
        // of its settings folder, said goodbye for both.
        CLOSE_GOODBYE => format!(
            "The link was removed with ath mcp unlink on a computer with the same link settings. Run ath mcp link {host} to link this computer again."
        ),
        // Trying again cannot help until another computer is unlinked.
        CLOSE_TOO_MANY => format!(
            "This account already links as many computers as the host allows. Unlink one on the host's account page, then run ath mcp link {host} again."
        ),
        _ => return None,
    };
    Some(if reason.is_empty() { ours } else { format!("{ours} The host said: {reason}") })
}

/// How a link that was open ended.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ended {
    /// The host closed it, with its code and reason.
    Closed(u16, String),
    /// The connection was lost.
    Lost(String),
    /// `ath mcp unlink` removed the link from the settings.
    Unlinked,
    /// The computer slept, so the connection is probably gone.
    Woke,
    /// The record file now holds another record, with another database ID.
    Replaced,
    /// The system asked the link to stop, as at logout or for an update.
    Stopping,
}

/// The refusal for a call that arrives after the record file was replaced.
const REPLACED: &str = "The record on the athlete's computer was replaced by another one, so this call was not run. The computer links again with the new record, which a chat app must be approved for on its own.";

/// True when the record file holds a record other than `expected`. A record
/// that cannot be opened for a moment counts as unchanged; its calls fail on
/// their own.
fn replaced(record: &Path, expected: &str) -> bool {
    database_id(record).is_ok_and(|id| id != expected)
}

/// Waits that double after each failure, with a little spread so computers do
/// not all try again at the same moment after a host restarts.
#[derive(Debug, Default)]
pub struct Backoff {
    failures: u32,
}

impl Backoff {
    /// The wait before the next try. `spread` is a number from 0 to 1.
    pub fn next(&mut self, spread: f64) -> Duration {
        let base = FIRST_WAIT.saturating_mul(1u32 << self.failures.min(16)).min(LONGEST_WAIT);
        self.failures = self.failures.saturating_add(1);
        base + base.mul_f64(spread.clamp(0.0, 1.0) / 4.0)
    }

    /// Start again from the first wait.
    pub fn reset(&mut self) {
        self.failures = 0;
    }
}

/// A number from 0 to 1 that differs on each call.
fn spread() -> f64 {
    f64::from(uuid::Uuid::new_v4().as_bytes()[0]) / 256.0
}

/// How the process waits between tries. A test's wait can end the run.
pub trait Pause {
    /// Wait this long. False ends the run.
    fn wait(&mut self, duration: Duration) -> bool;
}

/// The real wait. It ends early when the computer woke from sleep, so the link
/// tries again at once (spec section 15.2), and when the system asks the link
/// to stop, which ends the run.
pub struct Sleep {
    pub stop: &'static AtomicBool,
}

impl Pause for Sleep {
    fn wait(&mut self, duration: Duration) -> bool {
        let stop = self.stop;
        wait_awake(duration, WAIT_STEP, &mut SystemTime::now, &mut |step| {
            // Short steps, so a request to stop is seen within a second.
            let end = Instant::now() + step;
            while !stop.load(Ordering::SeqCst) && Instant::now() < end {
                std::thread::sleep(STOP_CHECK.min(end.saturating_duration_since(Instant::now())));
            }
        });
        !stop.load(Ordering::SeqCst)
    }
}

/// How long one step of a wait between tries is.
const WAIT_STEP: Duration = Duration::from_secs(2);
/// How much further the wall clock must move than the wait did, before the wait
/// counts the computer as woken from sleep.
const WOKE_GAP: Duration = Duration::from_secs(30);

/// Wait `duration` in steps of `step`. A sleeping computer's monotonic clock
/// stops while its wall clock goes on, and a sleep is measured on the first, so
/// after each step the time the wall clock moved is compared with the time
/// waited. True when the wait ended early because the computer had slept.
pub fn wait_awake(
    duration: Duration,
    step: Duration,
    wall: &mut dyn FnMut() -> SystemTime,
    sleep: &mut dyn FnMut(Duration),
) -> bool {
    let started = wall();
    let mut waited = Duration::ZERO;
    while waited < duration {
        let next = step.min(duration - waited);
        sleep(next);
        waited += next;
        let passed = wall().duration_since(started).unwrap_or_default();
        if passed > waited + WOKE_GAP {
            return true;
        }
    }
    false
}

/// An access token and how long it may be used.
struct Token {
    value: String,
    good_until: Instant,
    /// The token was used for an earlier link, so a refusal may only mean it
    /// expired early.
    reused: bool,
}

enum TokenError {
    /// The password store holds no sign-in for this host.
    Missing,
    /// The provider refused the saved sign-in.
    Refused(String),
    /// The provider could not answer now, and maybe asked to wait this long.
    Unreachable(String, Option<Duration>),
}

/// The newest refresh token this process holds, and whether the password store
/// has it yet.
struct Newest {
    token: String,
    saved: bool,
}

/// A new access token from the sign-in. A new refresh token from the provider
/// replaces the saved one. A provider may end the old one when it gives a new
/// one, so the newest is also kept in `newest`: when the store cannot save it,
/// the next renewal still uses it, and the save is tried again.
fn new_token(
    link: &LinkSettings,
    store: &dyn SecretStore,
    newest: &mut Option<Newest>,
    log: &mut dyn Write,
) -> Result<Token, TokenError> {
    let account = account(&link.host);
    if let Some(unsaved) = newest.as_mut().filter(|newest| !newest.saved) {
        unsaved.saved = store.set(&account, &unsaved.token).is_ok();
    }
    let saved = match newest.as_ref() {
        Some(newest) => newest.token.clone(),
        None => store.get(&account).ok_or(TokenError::Missing)?,
    };
    let provider = sign_in::discover(&link.issuer).map_err(|error| TokenError::Unreachable(error.to_string(), None))?;
    let tokens =
        sign_in::refresh_or_later(&provider, &link.client_id, &link.resource, &saved).map_err(
            |failure| match failure {
                sign_in::TokenFailure::Refused(message) => TokenError::Refused(message),
                sign_in::TokenFailure::Later { message, retry_after } => TokenError::Unreachable(message, retry_after),
            },
        )?;
    if let Some(next) = tokens.refresh_token.as_deref().filter(|next| *next != saved) {
        let stored = store.set(&account, next);
        if let Err(error) = &stored {
            // The store's refusal ends with its own period.
            let error = error.message.trim_end_matches('.');
            let _ = writeln!(
                log,
                "ath: warning: the new sign-in could not be saved in the password store: {error}. The link keeps it and tries again at the next renewal."
            );
        }
        *newest = Some(Newest { token: next.to_string(), saved: stored.is_ok() });
    }
    let lifetime = tokens.expires_in.map(Duration::from_secs).unwrap_or(TOKEN_LIFETIME);
    Ok(Token {
        value: tokens.access_token,
        good_until: Instant::now() + lifetime.saturating_sub(Duration::from_secs(60)),
        reused: false,
    })
}

/// How a host message is answered: [`link::answer`], the same tool code as
/// `ath mcp serve`. Tests slow it down.
pub type Answer = fn(HostMessage, &Path, &BTreeMap<String, String>, &Access) -> Option<ComputerMessage>;

/// The process `ath mcp link --run` runs.
pub struct Runner<'a> {
    /// The environment: where the settings are, and what each command reads.
    pub env: BTreeMap<String, String>,
    /// The password store that holds the sign-in.
    pub store: Rc<dyn SecretStore>,
    pub pause: &'a mut dyn Pause,
    /// Where each change of state is written, for the login item's log.
    pub log: &'a mut dyn Write,
    /// How often a quiet link checks the settings, the clock, and the host. It
    /// sends a ping after 3 quiet ticks, and gives up after 10.
    pub tick: Duration,
    pub answer: Answer,
    /// The calls started on this run.
    calls: Vec<std::thread::JoinHandle<()>>,
    /// The newest refresh token the provider gave this run.
    newest: Option<Newest>,
    /// When the link went down, while it is down.
    down_since: Option<String>,
    /// Set when the system asks the link to stop. The link then takes no new
    /// call, waits up to [`STOP_WAIT`] for the running ones, sends their
    /// answers, and closes.
    pub stop: &'a AtomicBool,
}

impl<'a> Runner<'a> {
    pub fn new(
        env: BTreeMap<String, String>,
        store: Rc<dyn SecretStore>,
        pause: &'a mut dyn Pause,
        log: &'a mut dyn Write,
    ) -> Runner<'a> {
        Runner {
            env,
            store,
            pause,
            log,
            tick: TICK,
            answer: link::answer,
            calls: Vec::new(),
            newest: None,
            down_since: None,
            stop: &NEVER,
        }
    }

    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Run until the link stops. Returns the exit status: 0 for a stop the
    /// athlete must act on, which the login item does not restart. Calls that
    /// are still running finish first, for a bounded time.
    pub fn run(&mut self) -> i32 {
        let status = self.keep_linked();
        self.finish_calls(if self.stopping() { STOP_WAIT } else { FINISH_WAIT });
        status
    }

    fn keep_linked(&mut self) -> i32 {
        // The login item starts this process at each login. A stop the athlete
        // must act on lasts: otherwise two computers with copies of one record
        // would take the link from each other at each login.
        if let Some(state) = read_state(&self.env).filter(|state| state.phase == Phase::Stopped && state.lasting) {
            let _ = writeln!(
                self.log,
                "ath: the link stopped at {}, and stays stopped until ath mcp link runs again: {}",
                state.since, state.detail
            );
            return 0;
        }
        let mut backoff = Backoff::default();
        let mut token: Option<Token> = None;
        loop {
            if self.stopping() {
                let _ = writeln!(self.log, "ath: the link was asked to stop, so it ended.");
                return 0;
            }
            let link = match settings::load(&self.env) {
                Ok(settings::Settings { link: Some(link), .. }) => link,
                Ok(_) => {
                    let _ = writeln!(
                        self.log,
                        "ath: this computer is not linked to a hosted connector, so the link process ended."
                    );
                    return 0;
                }
                Err(error) => {
                    if !self.wait(&mut backoff, &format!("The settings cannot be read: {error}.")) {
                        return 0;
                    }
                    continue;
                }
            };
            let database_id = match database_id(&link.record) {
                Ok(id) => id,
                Err(detail) => {
                    if !self.wait(&mut backoff, &detail) {
                        return 0;
                    }
                    continue;
                }
            };
            let current = match token.take().filter(|token| token.good_until > Instant::now()) {
                Some(mut token) => {
                    token.reused = true;
                    token
                }
                None => match new_token(&link, &*self.store, &mut self.newest, self.log) {
                    Ok(token) => token,
                    Err(TokenError::Refused(message)) => {
                        return self.stop(&format!(
                            "The sign-in provider refused this computer's saved sign-in: {message}. Run ath mcp link {} to sign in again.",
                            link.host
                        ));
                    }
                    Err(failure) => {
                        let (detail, asked) = match failure {
                            TokenError::Missing => (
                                format!(
                                    "The password store holds no sign-in for {}. Run ath mcp link {} to sign in again.",
                                    link.host, link.host
                                ),
                                None,
                            ),
                            TokenError::Unreachable(message, asked) => {
                                (format!("The sign-in provider could not be reached: {message}."), asked)
                            }
                            TokenError::Refused(_) => unreachable!("handled above"),
                        };
                        if !self.wait_at_least(&mut backoff, &detail, asked) {
                            return 0;
                        }
                        continue;
                    }
                },
            };
            self.record(Phase::Connecting, &format!("Linking to {}.", link.host));
            match open(&link.links, &current.value, &hello(&database_id, computer_id(&link), false), CONNECT_WAIT) {
                Ok((mut socket, _)) => {
                    token = Some(current);
                    self.record(
                        Phase::Connected,
                        &format!(
                            "Linked to {}. Chat apps approved there can use {} while this computer is on.",
                            link.host,
                            link.record.display()
                        ),
                    );
                    let opened = Instant::now();
                    let ended = self.serve(&mut socket, &link, &database_id);
                    if opened.elapsed() >= STEADY {
                        backoff.reset();
                    }
                    match ended {
                        // The host forgot this link for this computer's own
                        // `ath mcp unlink`.
                        Ended::Closed(CLOSE_GOODBYE, _) if !still_linked(&self.env, &link) => {
                            let _ = writeln!(self.log, "ath: the link was removed with ath mcp unlink, so it ended.");
                            return 0;
                        }
                        Ended::Closed(code, reason) => {
                            if let Some(stop) = stop_for(code, &reason, &link.host) {
                                return self.stop_for_code(&stop, code);
                            }
                            // A host that stopped, or that missed this computer's answers
                            // while it slept, is tried again soon.
                            if code == CLOSE_STOPPING || code == CLOSE_SILENT {
                                backoff.reset();
                            }
                            let detail = OpenError::Closed(code, reason).to_string();
                            if !self.wait(&mut backoff, &capitalize(&detail)) {
                                return 0;
                            }
                        }
                        Ended::Lost(detail) => {
                            if !self.wait(&mut backoff, &detail) {
                                return 0;
                            }
                        }
                        Ended::Unlinked => {
                            let _ = writeln!(self.log, "ath: the link was removed with ath mcp unlink, so it ended.");
                            return 0;
                        }
                        Ended::Woke => {
                            let _ = writeln!(self.log, "ath: this computer woke from sleep, so it links again.");
                        }
                        // The host names a record by its database ID (D389), so
                        // the new record links under its own ID at once.
                        Ended::Replaced => {
                            let _ = writeln!(
                                self.log,
                                "ath: {} now holds another record, so the computer links again with it.",
                                link.record.display()
                            );
                        }
                        // The link comes back when the login item starts it
                        // again, so the stop does not last. After `ath mcp
                        // unlink` there is no link to note.
                        Ended::Stopping => {
                            if still_linked(&self.env, &link) {
                                self.record(
                                    Phase::Stopped,
                                    "The link was stopped, as at logout or for an update. It starts again when you log in.",
                                );
                            }
                            return 0;
                        }
                    }
                }
                Err(OpenError::SignIn(..)) if current.reused => {
                    // The token may have ended early. Try once with a new one.
                }
                Err(error @ OpenError::SignIn(..)) => {
                    return self.stop(&format!(
                        "{}. Run ath mcp link {} to sign in again.",
                        capitalize(&error.to_string()),
                        link.host
                    ));
                }
                Err(OpenError::Address(message)) => {
                    return self.stop(&format!(
                        "The host's link address cannot be used: {message}. Run ath mcp link {} again.",
                        link.host
                    ));
                }
                Err(OpenError::Closed(code, reason)) => {
                    if let Some(stop) = stop_for(code, &reason, &link.host) {
                        return self.stop_for_code(&stop, code);
                    }
                    token = Some(current);
                    if !self.wait(&mut backoff, &capitalize(&OpenError::Closed(code, reason).to_string())) {
                        return 0;
                    }
                }
                Err(OpenError::Unreachable(message) | OpenError::Unanswered(message)) => {
                    token = Some(current);
                    if !self.wait(&mut backoff, &format!("{}.", capitalize(&message))) {
                        return 0;
                    }
                }
            }
        }
    }

    /// Answer host messages until the link ends. Each call runs on its own
    /// thread, so the link keeps reading and answers the host's pings while a
    /// call runs.
    fn serve(&mut self, socket: &mut Socket, link: &LinkSettings, database_id: &str) -> Ended {
        let (finished, answers) = mpsc::channel::<ComputerMessage>();
        let mut running = 0usize;
        let mut waiting = None;
        let mut heard = Instant::now();
        let mut probed = false;
        let mut checked = (Instant::now(), SystemTime::now());
        loop {
            while let Ok(answer) = answers.try_recv() {
                running = running.saturating_sub(1);
                if let Err(error) = socket.send(&answer) {
                    return Ended::Lost(format!("The answer could not be sent to the host: {error}."));
                }
            }
            if self.stopping() {
                return self.end_for_stop(socket, link, &answers, running);
            }
            // While a call runs, the link looks for its answer often. A quiet
            // link looks each second whether it was asked to stop.
            let wait = if running > 0 { ANSWER_POLL } else { self.tick.min(STOP_CHECK) };
            if waiting != Some(wait) {
                let _ = socket.set_read_timeout(Some(wait));
                waiting = Some(wait);
            }
            match socket.socket.read() {
                Ok(Message::Text(text)) => {
                    heard = Instant::now();
                    probed = false;
                    match serde_json::from_str::<HostMessage>(&text) {
                        Ok(HostMessage::Call { id, .. }) if replaced(&link.record, database_id) => {
                            // The host approved the call for the record it linked,
                            // not for the one now in its place.
                            let refused = ComputerMessage::Done { id, executed: None, refused: Some(REPLACED.into()) };
                            let _ = socket.send(&refused);
                            socket.close_now(CloseCode::Normal, "the record was replaced");
                            return Ended::Replaced;
                        }
                        Ok(message @ HostMessage::Call { .. }) => {
                            running += 1;
                            self.calls.retain(|call| !call.is_finished());
                            self.calls.push(self.start_call(message, link, finished.clone()));
                        }
                        Ok(message) => {
                            if let Some(reply) = (self.answer)(message, &link.record, &self.env, &Access::Full) {
                                if let Err(error) = socket.send(&reply) {
                                    return Ended::Lost(format!("The answer could not be sent to the host: {error}."));
                                }
                            }
                        }
                        // A message this version does not know is skipped.
                        Err(_) => {}
                    }
                }
                Ok(Message::Close(frame)) => {
                    let _ = socket.socket.flush();
                    return match closed(frame) {
                        OpenError::Closed(code, reason) => Ended::Closed(code, reason),
                        other => Ended::Lost(other.to_string()),
                    };
                }
                Ok(_) => {
                    heard = Instant::now();
                    probed = false;
                }
                Err(tungstenite::Error::Io(error)) if quiet(&error) => {}
                Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                    return Ended::Lost("The host closed the connection.".to_string());
                }
                Err(error) => return Ended::Lost(format!("The connection to the host was lost: {error}.")),
            }
            if checked.0.elapsed() < self.tick {
                continue;
            }
            // While the computer sleeps, the wall clock moves on and the
            // monotonic clock does not.
            let monotonic = checked.0.elapsed();
            let wall = SystemTime::now().duration_since(checked.1).unwrap_or_default();
            if wall > monotonic + self.tick * 4 {
                return Ended::Woke;
            }
            checked = (Instant::now(), SystemTime::now());
            if !still_linked(&self.env, link) {
                // The running calls finish first. Then the host forgets this
                // link, so a later `ath mcp link` works.
                finish_running(socket, &answers, running);
                socket.close_now(CloseCode::from(link::CLOSE_GOODBYE), "unlinked with ath mcp unlink");
                return Ended::Unlinked;
            }
            if replaced(&link.record, database_id) {
                socket.close_now(CloseCode::Normal, "the record was replaced");
                return Ended::Replaced;
            }
            if heard.elapsed() >= self.tick * 10 {
                return Ended::Lost("The host sent nothing for too long.".to_string());
            }
            if heard.elapsed() >= self.tick * 3 && !probed {
                probed = true;
                if let Err(error) = socket.socket.send(Message::Ping(Vec::new().into())) {
                    return Ended::Lost(format!("The connection to the host was lost: {error}."));
                }
            }
        }
    }

    /// The system asked the link to stop: take no new call, wait up to
    /// [`STOP_WAIT`] for the `running` calls and send each answer, then close.
    /// After `ath mcp unlink` the close says goodbye, so the host forgets the
    /// link; otherwise it says the computer is going away for now.
    fn end_for_stop(
        &mut self,
        socket: &mut Socket,
        link: &LinkSettings,
        answers: &mpsc::Receiver<ComputerMessage>,
        running: usize,
    ) -> Ended {
        finish_running(socket, answers, running);
        if still_linked(&self.env, link) {
            socket.close_now(CloseCode::Away, "the computer's link process is stopping");
        } else {
            socket.close_now(CloseCode::from(link::CLOSE_GOODBYE), "unlinked with ath mcp unlink");
        }
        Ended::Stopping
    }

    /// Run one call on its own thread, and send its answer to `finished`. A
    /// call that fails in an unexpected way is answered with a refusal, so the
    /// host is not left waiting.
    fn start_call(
        &self,
        message: HostMessage,
        link: &LinkSettings,
        finished: mpsc::Sender<ComputerMessage>,
    ) -> std::thread::JoinHandle<()> {
        let id = match &message {
            HostMessage::Call { id, .. } => id.clone(),
            _ => String::new(),
        };
        let (record, env, answer) = (link.record.clone(), self.env.clone(), self.answer);
        std::thread::spawn(move || {
            // The chat app's approval applies as the host sends it.
            let answered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                answer(message, &record, &env, &Access::Full)
            }));
            let reply = match answered {
                Ok(Some(reply)) => reply,
                Ok(None) | Err(_) => ComputerMessage::Done {
                    id,
                    executed: None,
                    refused: Some(
                        "The athlete's computer could not run this call. Run the command on the computer instead."
                            .to_string(),
                    ),
                },
            };
            // A link that ended has no one to send the answer to.
            let _ = finished.send(reply);
        })
    }

    /// Wait for the calls that are running, so the process does not end in the
    /// middle of a change. A call that takes longer than `wait` is
    /// left; the record's own transactions keep it whole.
    fn finish_calls(&mut self, wait: Duration) {
        let deadline = Instant::now() + wait;
        while self.calls.iter().any(|call| !call.is_finished()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        self.calls.clear();
    }

    /// Keep the link's state for `ath mcp status`. While the link stays down,
    /// going from waiting to trying and back, `since` stays the time it went
    /// down.
    fn record(&mut self, phase: Phase, detail: &str) {
        self.record_stop(phase, detail, false, None);
    }

    /// Keep the state, with whether a stop lasts and the host's close code.
    fn record_stop(&mut self, phase: Phase, detail: &str, lasting: bool, close_code: Option<u16>) {
        let now = utc(SystemTime::now());
        let down = |phase: Phase| matches!(phase, Phase::Waiting | Phase::Connecting);
        let since = match &self.down_since {
            Some(since) if down(phase) => since.clone(),
            _ => now.clone(),
        };
        self.down_since = down(phase).then(|| since.clone());
        let state = LinkState {
            phase,
            since,
            detail: detail.to_string(),
            process: std::process::id(),
            lasting,
            close_code,
            version: VERSION.to_string(),
        };
        let text = serde_json::to_string_pretty(&state).expect("the state serializes") + "\n";
        if let Err(error) = settings::write_private(&self.env, STATE_FILE, &text) {
            let _ = writeln!(self.log, "ath: warning: {error}");
        }
        let _ = writeln!(self.log, "ath: {now} {detail}");
    }

    /// Note why, wait, and say whether to go on.
    fn wait(&mut self, backoff: &mut Backoff, detail: &str) -> bool {
        self.wait_at_least(backoff, detail, None)
    }

    /// Wait as [`Runner::wait`] does, and at least as long as `asked`, the wait
    /// a provider asked for, up to [`LONGEST_ASKED_WAIT`].
    fn wait_at_least(&mut self, backoff: &mut Backoff, detail: &str, asked: Option<Duration>) -> bool {
        let wait = backoff.next(spread()).max(asked.unwrap_or_default().min(LONGEST_ASKED_WAIT));
        self.record(Phase::Waiting, &format!("{detail} Trying again in {} seconds.", wait.as_secs().max(1)));
        self.pause.wait(wait)
    }

    /// Note why the process stops, and return its exit status. The stop lasts
    /// until the athlete runs `ath mcp link` again.
    fn stop(&mut self, detail: &str) -> i32 {
        self.record_stop(Phase::Stopped, detail, true, None);
        0
    }

    /// Stop, as [`Runner::stop`] does, because the host closed the link with `code`.
    fn stop_for_code(&mut self, detail: &str, code: u16) -> i32 {
        self.record_stop(Phase::Stopped, detail, true, Some(code));
        0
    }
}

/// Wait up to [`STOP_WAIT`] for the `running` calls of a link that is ending,
/// and send each answer as it comes, before the link closes.
fn finish_running(socket: &mut Socket, answers: &mpsc::Receiver<ComputerMessage>, mut running: usize) {
    let deadline = Instant::now() + STOP_WAIT;
    while running > 0 {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        if let Ok(answer) = answers.recv_timeout(left) {
            running -= 1;
            let _ = socket.send(&answer);
        }
    }
}

/// True while the settings still hold this link. Settings that cannot be read
/// for a moment count as unchanged.
fn still_linked(env: &BTreeMap<String, String>, link: &LinkSettings) -> bool {
    match settings::load(env) {
        Ok(settings) => settings.link.as_ref().is_some_and(|now| now.host == link.host && now.record == link.record),
        Err(_) => true,
    }
}

fn capitalize(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

/// `ath mcp link --run`, with this process's environment and password store.
pub fn run_main() -> i32 {
    let env: BTreeMap<String, String> = std::env::vars_os()
        .map(|(key, value)| (key.to_string_lossy().into_owned(), value.to_string_lossy().into_owned()))
        .collect();
    let mut log = std::io::stderr();
    #[cfg(windows)]
    {
        let host = settings::load(&env).ok().and_then(|settings| settings.link).map(|link| link.host);
        name_the_window(&mut log, host.as_deref());
    }
    if let Ok(temporary) = std::fs::canonicalize(std::env::temp_dir()) {
        let removed = remove_leftover_files(&temporary, LEFTOVER_AGE);
        if removed > 0 {
            let _ = writeln!(log, "ath: removed {removed} folders of received files that an ended call left.");
        }
    }
    signals::listen();
    let store: Rc<dyn SecretStore> = Rc::new(crate::runtime::keyring::OsSecretStore::for_this_system());
    let mut pause = Sleep { stop: &signals::REQUESTED };
    let mut runner = Runner::new(env, store, &mut pause, &mut log);
    runner.stop = &signals::REQUESTED;
    let status = runner.run();
    signals::STATUS.store(status, Ordering::SeqCst);
    signals::FINISHED.store(true, Ordering::SeqCst);
    status
}

/// On Windows the link runs in a console window the athlete can see (D396).
/// Its title and first line say what the window is, and that closing it stops
/// the link. QuickEdit is turned off: with it on, one click in the window
/// starts a selection, and the link's next line of output would then wait
/// until the athlete pressed Enter, so chat could not reach the record.
#[cfg(windows)]
fn name_the_window(log: &mut impl Write, host: Option<&str>) {
    type Handle = *mut core::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleTitleW(title: *const u16) -> i32;
        fn GetStdHandle(which: u32) -> Handle;
        fn GetConsoleMode(console: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(console: Handle, mode: u32) -> i32;
    }
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const ENABLE_QUICK_EDIT_MODE: u32 = 0x0040;
    const ENABLE_EXTENDED_FLAGS: u32 = 0x0080;
    let title: Vec<u16> = "Athletic Standard link".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the title is a NUL-terminated UTF-16 string that lives through
    // the call, and the mode calls take the process's own input handle and a
    // local integer. A failed call changes nothing.
    unsafe {
        SetConsoleTitleW(title.as_ptr());
        let input = GetStdHandle(STD_INPUT_HANDLE);
        let mut mode = 0u32;
        if !input.is_null() && input as isize != -1 && GetConsoleMode(input, &mut mode) != 0 {
            SetConsoleMode(input, (mode | ENABLE_EXTENDED_FLAGS) & !ENABLE_QUICK_EDIT_MODE);
        }
    }
    let _ = writeln!(log, "{}", window_note(host));
}

/// The first line of the link's window on Windows. It names the command that
/// starts the link again, with the host when one is saved.
pub fn window_note(host: Option<&str>) -> String {
    let again = match host {
        Some(host) => format!("run ath mcp link {host} in your record's folder"),
        None => "run ath mcp link again".to_string(),
    };
    format!(
        "ath: this window keeps chat apps linked to your record. Closing it stops the link until you log in again, or until you {again}."
    )
}

/// How long a received file's folder must be unused before `ath mcp link --run`
/// removes it as left over. A call that is running now, in another process such
/// as `ath-host` on the same computer, keeps its folder.
pub const LEFTOVER_AGE: Duration = Duration::from_secs(900);

/// Remove the private folders of received files in `temporary` that a process
/// left when it was ended during a call (spec section 12.7): folders named
/// with [`files::FOLDER_PREFIX`](super::files::FOLDER_PREFIX), that this user
/// owns, unchanged for at least `age`. Returns how many it removed.
pub fn remove_leftover_files(temporary: &Path, age: Duration) -> usize {
    let Ok(entries) = std::fs::read_dir(temporary) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(super::files::FOLDER_PREFIX) {
            continue;
        }
        // A link is never followed.
        let Ok(found) = std::fs::symlink_metadata(entry.path()) else { continue };
        if !found.is_dir() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // SAFETY: getuid has no arguments and cannot fail.
            if found.uid() != unsafe { libc::getuid() } {
                continue;
            }
        }
        let unused = found.modified().ok().and_then(|changed| changed.elapsed().ok());
        if unused.is_some_and(|unused| unused >= age) && std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Requests to stop from the system: SIGTERM, SIGINT, and SIGHUP, as from
/// `launchctl bootout`, `systemctl stop`, Ctrl-C, or a logout; and on Windows
/// the console's events, as when its host closes or the athlete logs off.
pub mod signals {
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Set when the system asked the link to stop.
    pub static REQUESTED: AtomicBool = AtomicBool::new(false);

    /// Set when the link has finished its calls and closed, so a Windows event
    /// handler that waits for it can let Windows end the process.
    pub static FINISHED: AtomicBool = AtomicBool::new(false);

    /// The link's exit status, set before [`FINISHED`], so the Windows event
    /// handler ends the process with it.
    pub static STATUS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

    /// Catch the requests to stop. A second request ends the process at once.
    #[cfg(unix)]
    pub fn listen() {
        extern "C" fn on_signal(signal: libc::c_int) {
            if REQUESTED.swap(true, Ordering::SeqCst) {
                // SAFETY: signal and raise are safe in a signal handler.
                unsafe {
                    libc::signal(signal, libc::SIG_DFL);
                    libc::raise(signal);
                }
            }
        }
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            // SAFETY: the structure is plain data that sigaction reads, and the
            // handler only makes calls that are safe in a signal handler.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                libc::sigemptyset(&mut action.sa_mask);
                // Other calls go on as if no signal came; the link notices the
                // request within a second.
                action.sa_flags = libc::SA_RESTART;
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }

    /// Catch the console's events. Windows ends the process as soon as the
    /// handler returns from a close, logoff, or shutdown event, and gives it
    /// about 5 seconds, so the handler waits for the link to finish until then.
    /// It then ends the process itself with the link's own status, 0 for a
    /// stop. Task Scheduler starts the link again after a failure, so closing
    /// the link's window must end it cleanly, or the window would come back
    /// (D396).
    #[cfg(windows)]
    pub fn listen() {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
        }
        const CTRL_CLOSE_EVENT: u32 = 2;
        const CTRL_LOGOFF_EVENT: u32 = 5;
        const CTRL_SHUTDOWN_EVENT: u32 = 6;
        unsafe extern "system" fn on_event(event: u32) -> i32 {
            REQUESTED.store(true, Ordering::SeqCst);
            if matches!(event, CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT) {
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(4500);
                while !FINISHED.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                std::process::exit(STATUS.load(Ordering::SeqCst));
            }
            1
        }
        // SAFETY: the handler is a function that lives as long as the program.
        unsafe {
            SetConsoleCtrlHandler(Some(on_event), 1);
        }
    }

    #[cfg(not(any(unix, windows)))]
    pub fn listen() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `wait_awake` with a wall clock that moves with each step, and an
    /// hour more after step `sleeps_in`. Returns whether it woke early and how
    /// many steps it took.
    fn waited(duration: Duration, sleeps_in: Option<usize>) -> (bool, usize) {
        let clock = std::cell::Cell::new(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000));
        let steps = std::cell::Cell::new(0);
        let woke = wait_awake(duration, WAIT_STEP, &mut || clock.get(), &mut |step| {
            steps.set(steps.get() + 1);
            clock.set(clock.get() + step);
            if Some(steps.get()) == sleeps_in {
                clock.set(clock.get() + Duration::from_secs(3600));
            }
        });
        (woke, steps.get())
    }

    #[test]
    fn received_files_left_by_an_ended_call_are_removed_and_nothing_else() {
        let base = tempfile::tempdir().unwrap();
        let left = base.path().join(format!("{}left", crate::mcp::files::FOLDER_PREFIX));
        std::fs::create_dir_all(left.join("0")).unwrap();
        std::fs::write(left.join("0/whiteboard.jpg"), b"\xff\xd8\xff").unwrap();
        let file = base.path().join(format!("{}file", crate::mcp::files::FOLDER_PREFIX));
        std::fs::write(&file, b"not a folder").unwrap();
        let other = base.path().join("other-folder");
        std::fs::create_dir_all(&other).unwrap();
        // A folder a running call may use now is kept.
        assert_eq!(remove_leftover_files(base.path(), LEFTOVER_AGE), 0);
        assert!(left.is_dir());
        assert_eq!(remove_leftover_files(base.path(), Duration::ZERO), 1);
        assert!(!left.exists(), "the photo is gone");
        assert!(file.is_file() && other.is_dir(), "only the received files' folders go");
    }

    #[test]
    fn a_wait_ends_soon_after_the_computer_wakes() {
        // A five-minute wait, and the computer sleeps for an hour in its third step.
        assert_eq!(
            waited(Duration::from_secs(300), Some(3)),
            (true, 3),
            "the wait ends right after the computer wakes"
        );
        // A wait with no sleep runs to its end, in steps of 2 seconds.
        assert_eq!(waited(Duration::from_secs(9), None), (false, 5), "2, 2, 2, 2, and 1 seconds");
    }

    #[test]
    fn waits_double_up_to_five_minutes_and_spread_a_little() {
        let mut backoff = Backoff::default();
        let waits: Vec<u64> = (0..10).map(|_| backoff.next(0.0).as_secs()).collect();
        assert_eq!(waits, [2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
        let spread = backoff.next(1.0);
        assert_eq!(spread, Duration::from_secs(375), "a quarter more at most");
        backoff.reset();
        assert_eq!(backoff.next(0.5), Duration::from_millis(2250));
    }

    #[test]
    fn the_host_close_codes_that_stop_the_link_say_what_to_do() {
        let host = "https://host.example";
        let update = stop_for(CLOSE_UPDATE, "speaks link protocol 2", host).unwrap();
        assert!(
            update.contains("ath --update") && update.contains("The host said: speaks link protocol 2"),
            "{update}"
        );
        assert!(stop_for(CLOSE_UNLINKED, "", host).unwrap().contains("Allow again"));
        assert!(stop_for(CLOSE_REFUSED, "no hello", host).unwrap().contains("no hello"));
        assert!(stop_for(CLOSE_REPLACED, "", host).unwrap().contains("second computer"));
        assert!(stop_for(CLOSE_GOODBYE, "", host).unwrap().contains("ath mcp unlink"));
        assert!(stop_for(CLOSE_TOO_MANY, "", host).unwrap().contains("as many computers as the host allows"));
        for code in [CLOSE_STOPPING, CLOSE_SILENT, 1000, 1005, 1006, 1011] {
            assert_eq!(stop_for(code, "", host), None, "{code} tries again");
        }
    }

    #[test]
    fn a_link_address_is_encrypted_or_on_this_computer() {
        assert_eq!(link_host("wss://host.example/v1/links"), Ok(("host.example".to_string(), 443)));
        assert_eq!(link_host("wss://host.example:8443/v1/links"), Ok(("host.example".to_string(), 8443)));
        assert_eq!(link_host("ws://127.0.0.1:9000/v1/links"), Ok(("127.0.0.1".to_string(), 9000)));
        assert!(link_host("ws://host.example/v1/links").unwrap_err().contains("not encrypted"));
        assert!(link_host("https://host.example/v1/links").is_err());
        assert_eq!(account("https://host.example/"), "mcp-link:https://host.example");
    }
}
