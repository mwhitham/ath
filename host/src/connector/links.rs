//! Computer links: the WebSocket a computer keeps open to `/v1/links`, so chat
//! reaches the record on it while it is on (spec section 15.2, D380).
//!
//! The computer signs in with the host's own sign-in, so its token has the host
//! API's audience. Its first message is `hello` with the link protocol and the
//! record's database ID, and the host answers `welcome`. The host then sends
//! each chat call as a `call` with the access the athlete approved, and waits for
//! `done`. Calls to one computer run one at a time, and a few more may wait
//! their turn. A call is never kept for a computer that is off.
//!
//! The host pings each link, and the computer answers every ping, also while a
//! call runs. A link that misses three pings is closed, and its calls end with
//! a plain message.
//!
//! The hello names the computer by its link identity, which `ath mcp link`
//! makes fresh each time it runs (D407). The computer that last ran `ath mcp
//! link` for a record keeps its link: a hello from `ath mcp link` takes it, and
//! a hello from `ath mcp link --run` on another computer is refused with
//! code 4003. A hello from `ath mcp link --run` that finds no row for the record
//! is refused with code 4002, so it never makes a link again by itself. `ath mcp
//! unlink` sends `goodbye` in place of a hello. The host answers it without
//! linking anything, never ends another computer's link for it, and forgets the
//! link only when the row names the computer that says goodbye.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use athleticstandard::mcp::handler::{Executed, ToolCall};
use athleticstandard::mcp::link::{ComputerMessage, HostMessage, PROTOCOL};
use athleticstandard::mcp::settings::Access;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use tokio::sync::{mpsc, oneshot, OwnedMutexGuard};

use crate::api::Shared;
use crate::directory::{Farewell, LinkStanding};
use crate::error::ApiError;

/// How many calls may wait behind the one a computer is running.
pub const QUEUE: usize = 4;
/// How long a new link has to say hello.
pub const HELLO_WAIT: Duration = Duration::from_secs(10);

/// The times a link keeps. Tests shorten them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How long a call waits for its turn. A call that does not get it in time
    /// is refused as busy, and nothing is sent.
    pub turn_wait: Duration,
    /// How long a call that was sent waits for its answer.
    pub answer_wait: Duration,
    /// How often the host pings a link. A link that has not answered for two
    /// pings gets no new call, and one silent for three is closed.
    pub ping_every: Duration,
    /// The slowest connection a link is given time for, in bytes a second. A
    /// call's send gets time for its size, and while an answer may be on its
    /// way, silence is allowed for the largest answer at this speed.
    pub slowest_bytes_per_second: u64,
}

/// The largest message the host reads on a link. One answer past
/// [`LARGEST_ANSWER`] is refused for its call only, and the link stays.
pub const LARGEST_MESSAGE: usize = 64 << 20;
/// The largest answer the host shows: what `ath mcp link` reads and sends.
pub const LARGEST_ANSWER: usize = 48 << 20;

const TOO_LARGE: &str = "The athlete's computer answered with more than this host takes in one answer, 48 MiB, so the answer is not shown. Ask for less, such as fewer records or a shorter time.";

impl Timing {
    /// How long sending `bytes` may take.
    pub fn send_limit(&self, bytes: usize) -> Duration {
        self.ping_every + Duration::from_secs_f64(bytes as f64 / self.slowest_bytes_per_second.max(1) as f64)
    }

    /// How long a link may be silent: three pings, and while a call waits,
    /// time for the largest answer to arrive, since the computer's answers to
    /// pings wait behind it.
    fn silence_allowed(&self, waiting: bool) -> Duration {
        let pings = self.ping_every * 3;
        if waiting {
            pings + self.send_limit(LARGEST_ANSWER) - self.ping_every
        } else {
            pings
        }
    }
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            turn_wait: Duration::from_secs(60),
            answer_wait: Duration::from_secs(600),
            ping_every: Duration::from_secs(30),
            slowest_bytes_per_second: 256 * 1024,
        }
    }
}

/// The close codes, each with a reason a person can read. The computer side
/// reads the same ones.
pub use athleticstandard::mcp::link::{
    CLOSE_GOODBYE, CLOSE_REFUSED, CLOSE_REPLACED, CLOSE_SILENT, CLOSE_STOPPING, CLOSE_TOO_MANY, CLOSE_UNLINKED,
    CLOSE_UPDATE,
};

// A close frame's reason holds at most 123 bytes, so each reason is short. The
// computer puts its own sentence about what to do before it.

/// Why a computer the athlete unlinked on the account page is refused, or its
/// live link ended.
pub const UNLINKED_ON_PAGE: &str =
    "This computer was unlinked on the host's account page. Allow it again there to link it.";
/// Why a computer whose record the athlete deleted is refused, or its live link
/// ended.
pub const RECORD_DELETED: &str =
    "This record was deleted on the host's account page. Choose Allow again there to link it again.";
/// Why a live link ends while the athlete deletes the whole account.
pub const ACCOUNT_DELETING: &str =
    "Your account on this host is being deleted, so the host links this computer no more.";
/// Why a computer is refused when another computer ran `ath mcp link` for the
/// record after it.
const OTHER_COMPUTER: &str =
    "Another computer ran ath mcp link for this record after this one. Run ath mcp link here to take the link back.";
/// Why a live link ends when another computer ran `ath mcp link` for its record.
const TAKEN: &str = "Another computer linked this record with ath mcp link, so the host ended this link.";
/// Why a live link ends when the same computer linked the record again.
const LINKED_AGAIN: &str = "This computer linked again on another connection.";
/// Why a hello from `ath mcp link --run` with a link identity is refused when
/// the host has no row for the record, as after the computer that held the
/// link said goodbye. Only `ath mcp link` makes a row for such a computer.
const NOT_LINKED_HERE: &str =
    "The host holds no link of this record for this computer now. Run ath mcp link here to link it again.";
/// Why a computer of a person an invitation-only host does not know is
/// refused, when the person reaches the link only through unlinked computers.
const INVITATION_NEEDED: &str =
    "This host takes people by invitation. Enter your invitation code on its account page, then run ath mcp link.";
/// Why a computer of a person whose account was deleted is refused.
const ACCOUNT_DELETED: &str =
    "Your account on this host was deleted. Sign in on its account page to use the host again, then run ath mcp link.";

/// The host's answers to a goodbye, each the reason of its close.
const FORGOT: &str = "The host forgot this computer's link, so its account page lists it no more.";
const ALREADY_UNLINKED: &str =
    "This computer was already unlinked on the host's account page. It stays unlinked until you choose Allow again there.";
const ALREADY_DELETED: &str =
    "This record was already deleted on the host's account page. It stays unlinked until you choose Allow again there.";
const KEPT_FOR_OTHER: &str =
    "Another computer ran ath mcp link for this record after this one, so the host keeps that computer's link.";
// The link process that `ath mcp unlink` stops may have closed its link with
// code 4006 just before, and the host then forgot the link already.
const NO_LINK: &str = "The host holds no link of this computer now, so its account page does not list it.";
const NO_ACCOUNT: &str = "Your account on this host was deleted, so the host had no link of this computer to forget.";
const CONNECTED_NOW: &str = "A computer is connected with this record now, so the host keeps its link.";
/// The live link of the computer that says goodbye, if it is still connected.
const UNLINKED_HERE: &str = "This computer was unlinked with ath mcp unlink.";

/// Why the host closes a link that did not say hello first.
const HELLO_FIRST: &str = "The computer must say hello first.";
/// Why the host refuses a hello that names no record.
const NO_RECORD: &str = "This computer has no record to link. Run `ath init` first.";
/// Why the host refuses a goodbye that names no record.
const GOODBYE_NO_RECORD: &str = "This goodbye names no record.";
/// Why the host refuses a link it could not write down.
const NOT_RECORDED: &str = "The host could not record the link. Try again later.";
/// Why the host closes a goodbye it could not act on.
const NOT_FORGOTTEN: &str = "The host could not forget the link. Try again later.";
/// Why the host closes a link that missed its pings.
const SILENT: &str = "The computer did not answer the host's pings, so the host ended the link.";
/// Why the host closes every link when it stops.
const STOPPING: &str = "The host is stopping. The computer links again when it is back.";

/// The reason for a computer that is unlinked.
fn unlinked(record_deleted: bool) -> &'static str {
    if record_deleted {
        RECORD_DELETED
    } else {
        UNLINKED_ON_PAGE
    }
}

const WENT_OFFLINE: &str = "The athlete's computer went offline before it answered, so the result is unknown. Check the record before calling again.";
const BUSY: &str = "The athlete's computer is busy with other calls from this chat, so this call was not sent. Wait a moment, then call again.";
const TOO_SLOW: &str =
    "The athlete's computer did not answer in time, so the result is unknown. Check the record before calling again.";

/// Why a call on a linked computer has no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The computer ran the call and refused it, with its own message.
    Refused(String),
    /// The call did not reach the computer, or its answer did not come back.
    NoAnswer(String),
}

impl Failure {
    pub fn message(self) -> String {
        match self {
            Failure::Refused(message) | Failure::NoAnswer(message) => message,
        }
    }
}

enum Outgoing {
    Message(HostMessage),
    Close(u16, String),
}

/// The calls sent to a computer and not yet answered.
#[derive(Default)]
struct Pending {
    /// The link has ended, so no call may be sent on it.
    ended: bool,
    waiting: HashMap<String, oneshot::Sender<ComputerMessage>>,
}

/// One linked computer that is connected now.
pub struct Link {
    pub link_id: String,
    pub principal_id: String,
    /// The database ID of the record on the computer.
    pub database_id: String,
    /// The computer's link identity, from its hello.
    pub computer_id: Option<String>,
    outbox: mpsc::UnboundedSender<Outgoing>,
    pending: Mutex<Pending>,
    turn: Arc<tokio::sync::Mutex<()>>,
    /// Calls running or waiting.
    in_line: AtomicUsize,
    /// When the computer was last heard from.
    heard: Mutex<Instant>,
    timing: Timing,
}

/// Leaves the line when the call ends, however it ends.
struct InLine<'a>(&'a AtomicUsize);

impl Drop for InLine<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A call's turn on a computer: no other call is sent until it ends.
pub struct Turn<'a> {
    link: &'a Link,
    _in_line: InLine<'a>,
    turn: OwnedMutexGuard<()>,
}

impl Link {
    fn new(
        link_id: String,
        principal_id: String,
        database_id: String,
        computer_id: Option<String>,
        outbox: mpsc::UnboundedSender<Outgoing>,
        timing: Timing,
    ) -> Link {
        Link {
            link_id,
            principal_id,
            database_id,
            computer_id,
            outbox,
            pending: Mutex::new(Pending::default()),
            turn: Arc::new(tokio::sync::Mutex::new(())),
            in_line: AtomicUsize::new(0),
            heard: Mutex::new(Instant::now()),
            timing,
        }
    }

    /// Run one call on the computer and wait for its answer. The computer runs
    /// it with `access`, the approval the athlete gave the chat app on the host.
    pub async fn call(&self, call: ToolCall, access: Access) -> Result<Executed, Failure> {
        self.take_turn().await.map_err(Failure::NoAnswer)?.send(call, access).await
    }

    /// Wait for this call's turn. A call is refused as busy, with nothing sent,
    /// when too many wait already or the turn does not come in time.
    pub async fn take_turn(&self) -> Result<Turn<'_>, String> {
        if self.in_line.fetch_add(1, Ordering::SeqCst) > QUEUE {
            self.in_line.fetch_sub(1, Ordering::SeqCst);
            return Err(BUSY.to_string());
        }
        let in_line = InLine(&self.in_line);
        match tokio::time::timeout(self.timing.turn_wait, self.turn.clone().lock_owned()).await {
            Ok(turn) => Ok(Turn { link: self, _in_line: in_line, turn }),
            Err(_) => Err(BUSY.to_string()),
        }
    }

    /// Calls running or waiting their turn.
    pub fn calls(&self) -> usize {
        self.in_line.load(Ordering::SeqCst)
    }

    /// Close the link with a reason the computer shows the athlete.
    pub fn close(&self, code: u16, reason: &str) {
        let _ = self.outbox.send(Outgoing::Close(code, reason.to_string()));
    }

    /// End the link: every waiting call gets its answer that the computer went
    /// offline, and no call is sent on it again.
    fn end(&self) {
        let mut pending = self.pending.lock().expect("pending calls");
        pending.ended = true;
        pending.waiting.clear();
    }

    fn answered(&self, done: ComputerMessage) {
        let ComputerMessage::Done { id, .. } = &done else { return };
        if let Some(sender) = self.pending.lock().expect("pending calls").waiting.remove(id) {
            let _ = sender.send(done);
        }
    }

    fn heard_now(&self) {
        *self.heard.lock().expect("heard") = Instant::now();
    }

    /// How long the computer has been silent.
    fn silent_for(&self) -> Duration {
        self.heard.lock().expect("heard").elapsed()
    }

    /// True when the computer missed a ping, so it may be off or asleep.
    fn quiet(&self) -> bool {
        self.silent_for() > self.timing.ping_every * 2
    }
}

impl Turn<'_> {
    /// Send the call and wait for its answer.
    pub async fn send(self, call: ToolCall, access: Access) -> Result<Executed, Failure> {
        let link = self.link;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let (sender, mut receiver) = oneshot::channel();
        {
            let mut pending = link.pending.lock().expect("pending calls");
            if pending.ended {
                return Err(Failure::NoAnswer(super::OFFLINE.to_string()));
            }
            pending.waiting.insert(id.clone(), sender);
        }
        let message = HostMessage::Call { id: id.clone(), call: Box::new(call), access };
        if link.outbox.send(Outgoing::Message(message)).is_err() {
            link.pending.lock().expect("pending calls").waiting.remove(&id);
            return Err(Failure::NoAnswer(super::OFFLINE.to_string()));
        }
        match tokio::time::timeout(link.timing.answer_wait, &mut receiver).await {
            Ok(Ok(ComputerMessage::Done { executed: Some(executed), .. })) => Ok(*executed),
            Ok(Ok(ComputerMessage::Done { refused: Some(refused), .. })) => Err(Failure::Refused(refused)),
            Ok(Ok(_)) => {
                Err(Failure::NoAnswer("The athlete's computer sent an answer the host cannot read.".to_string()))
            }
            Ok(Err(_)) => Err(Failure::NoAnswer(WENT_OFFLINE.to_string())),
            Err(_) => {
                // The computer may still be running the call. It keeps the turn
                // until its late answer comes or the link ends, so no other call
                // is sent while it is busy.
                let turn = self.turn;
                tokio::spawn(async move {
                    let _ = receiver.await;
                    drop(turn);
                });
                Err(Failure::NoAnswer(TOO_SLOW.to_string()))
            }
        }
    }
}

/// The computers linked now, for every person.
#[derive(Default)]
pub struct Links {
    open: Mutex<Vec<Arc<Link>>>,
    timing: Mutex<Timing>,
    /// The tasks that serve a link, from its upgrade until it is noted as seen.
    tasks: Arc<super::InFlight>,
}

impl Links {
    /// This person's connected computer that holds this record, while it
    /// answers. Another person's computer is never returned.
    pub fn connected(&self, principal_id: &str, database_id: &str) -> Option<Arc<Link>> {
        self.open
            .lock()
            .expect("links")
            .iter()
            .find(|link| link.principal_id == principal_id && link.database_id == database_id && !link.quiet())
            .cloned()
    }

    /// Set the times of links made from now on. Tests shorten them.
    pub fn set_timing(&self, timing: Timing) {
        *self.timing.lock().expect("timing") = timing;
    }

    fn timing(&self) -> Timing {
        *self.timing.lock().expect("timing")
    }

    /// True while any connection of this person holds this record, also one
    /// that missed a ping.
    fn holds(&self, principal_id: &str, database_id: &str) -> bool {
        self.open
            .lock()
            .expect("links")
            .iter()
            .any(|link| link.principal_id == principal_id && link.database_id == database_id)
    }

    /// Close this person's connections of one record that the computer with
    /// `computer_id` holds.
    fn close_computer(
        &self,
        principal_id: &str,
        database_id: &str,
        computer_id: Option<&str>,
        code: u16,
        reason: &str,
    ) {
        for link in self.open.lock().expect("links").iter().filter(|link| {
            link.principal_id == principal_id
                && link.database_id == database_id
                && link.computer_id.as_deref() == computer_id
        }) {
            link.close(code, reason);
        }
    }

    /// Add a link. An earlier connection for the same person and record is
    /// returned, so it can be closed.
    fn add(&self, link: Arc<Link>) -> Option<Arc<Link>> {
        let mut open = self.open.lock().expect("links");
        let earlier = open
            .iter()
            .position(|other| other.principal_id == link.principal_id && other.database_id == link.database_id)
            .map(|index| open.remove(index));
        open.push(link);
        earlier
    }

    fn remove(&self, link: &Arc<Link>) {
        self.open.lock().expect("links").retain(|other| !Arc::ptr_eq(other, link));
    }

    /// Close the connection of one link, such as one the athlete unlinked.
    pub fn close(&self, link_id: &str, code: u16, reason: &str) {
        for link in self.open.lock().expect("links").iter().filter(|link| link.link_id == link_id) {
            link.close(code, reason);
        }
    }

    /// Close every link, when the host stops.
    pub fn close_all(&self) {
        for link in self.open.lock().expect("links").iter() {
            link.close(CLOSE_STOPPING, STOPPING);
        }
    }

    /// Wait until every link task has ended, for at most `wait`.
    pub async fn wait_closed(&self, wait: Duration) -> bool {
        self.tasks.idle(wait).await
    }

    /// How many of this person's links hold another record than this one.
    fn others_of(&self, principal_id: &str, database_id: &str) -> usize {
        self.open
            .lock()
            .expect("links")
            .iter()
            .filter(|link| link.principal_id == principal_id && link.database_id != database_id)
            .count()
    }

    /// How many links are connected now.
    pub fn count(&self) -> usize {
        self.open.lock().expect("links").len()
    }
}

/// Who a computer's sign-in names, as the link route found them.
enum Person {
    /// A person the host knows, or one it takes on an open host.
    Admitted(String),
    /// A person an invitation-only host does not know, whose computer links
    /// are all unlinked. Such a computer may still say goodbye, and hears why
    /// it stays unlinked.
    Unknown(String),
    /// A person whose account was deleted, who has not signed in on the host's
    /// own pages since (D408, D414).
    Deleted,
}

/// The sign-in of a request to `/v1/links`, checked as the host API's caller
/// is, except that the principal row of a deleted account is not made again.
async fn signed_in(state: &Shared, headers: &HeaderMap) -> Result<(crate::auth::Verified, Option<String>), ApiError> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(crate::api::bearer_token)
        .ok_or_else(|| ApiError::sign_in_required("Sign in and send the access token as a Bearer token"))?;
    let verified = state.verifier.verify(token.trim(), state.config.host_resource()).await?;
    let principal = state
        .directory
        .linking_principal(&verified.issuer, &verified.subject, verified.name.as_deref())
        .await
        .map_err(|error| ApiError::internal("directory", error))?;
    let principal_id = principal.as_ref().map(|principal| principal.principal_id.clone());
    let limited =
        principal_id.clone().unwrap_or_else(|| crate::directory::principal_id_for(&verified.issuer, &verified.subject));
    state.limiter.person(&state.config.limits, &limited, headers)?;
    Ok((verified, principal_id))
}

/// `GET /v1/links`: a computer links its record (spec section 15.2). Only a
/// token issued to the connector's computer app links. Another app of the same
/// person would otherwise receive every chat call for the record, and its
/// answers would be shown as the record's.
pub(crate) async fn route(State(state): State<Shared>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    let (verified, principal_id) = match signed_in(&state, &headers).await {
        Ok(signed_in) => signed_in,
        Err(error) => return error.into_response(),
    };
    let Some(connector) = &state.config.connector else { return super::not_running() };
    if verified.service {
        return ApiError::permission_denied("A service adds data to records; it never links a computer")
            .into_response();
    }
    let Some(computer_app) = connector.computer_client_id.as_deref() else {
        return ApiError::permission_denied(
            "This host names no app for linking computers, so it links none. The operator sets `connector.computer_client_id`.",
        )
        .into_response();
    };
    if verified.client_id != computer_app {
        return ApiError::permission_denied(
            "Only `ath mcp link` links a computer, and this token was issued to another app",
        )
        .into_response();
    }
    let person = match principal_id {
        None => Person::Deleted,
        Some(principal_id) => match super::admitted(&state, &principal_id).await {
            Ok(()) => Person::Admitted(principal_id),
            Err(refused) => match state.directory.computer_links(&principal_id).await {
                Ok(links) if !links.is_empty() => Person::Unknown(principal_id),
                Ok(_) => return refused.into_response(),
                Err(error) => return ApiError::internal("directory", error).into_response(),
            },
        },
    };
    let task = state.connector.links.tasks.enter();
    // An answer can be as large as the computer sends, 48 MiB, and more is
    // refused for its call only.
    let upgrade = upgrade.max_frame_size(LARGEST_MESSAGE).max_message_size(LARGEST_MESSAGE);
    upgrade.on_upgrade(move |socket| async move {
        serve(state, person, socket).await;
        drop(task);
    })
}

fn text(message: &HostMessage) -> Message {
    Message::Text(serde_json::to_string(message).expect("host messages serialize").into())
}

async fn close(socket: &mut WebSocket, code: u16, reason: &str) {
    let frame = CloseFrame { code, reason: reason.to_string().into() };
    let _ = socket.send(Message::Close(Some(frame))).await;
}

/// The first text message, or `None` when the computer closed first.
async fn first_text(socket: &mut WebSocket) -> Option<String> {
    loop {
        match socket.recv().await? {
            Ok(Message::Text(text)) => return Some(text.to_string()),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => continue,
        }
    }
}

/// Send one message, or give up when the computer does not take it within
/// `limit`, as when it stopped reading.
async fn send_within(socket: &mut WebSocket, message: Message, limit: Duration) -> bool {
    matches!(tokio::time::timeout(limit, socket.send(message)).await, Ok(Ok(())))
}

fn update_reason() -> String {
    format!("This host speaks link protocol {PROTOCOL}. Update ath with `ath --update`, then link again.")
}

/// Why a person who links as many computers as the host allows is refused.
fn too_many_reason(most: usize) -> String {
    format!("This host links at most {most} computers for one person. Unlink one on the host's account page first.")
}

async fn serve(state: Shared, person: Person, mut socket: WebSocket) {
    let Ok(Some(first)) = tokio::time::timeout(HELLO_WAIT, first_text(&mut socket)).await else {
        return close(&mut socket, CLOSE_REFUSED, HELLO_FIRST).await;
    };
    let (protocol, ath_version, database_id, computer_id, new_link) = match serde_json::from_str(&first) {
        Ok(ComputerMessage::Hello { protocol, ath_version, database_id, computer_id, new_link }) => {
            (protocol, ath_version, database_id, computer_id, new_link)
        }
        Ok(ComputerMessage::Goodbye { protocol, database_id, computer_id }) => {
            return goodbye(&state, &person, protocol, &database_id, computer_id.as_deref(), &mut socket).await;
        }
        _ => return close(&mut socket, CLOSE_REFUSED, HELLO_FIRST).await,
    };
    if protocol != PROTOCOL {
        return close(&mut socket, CLOSE_UPDATE, &update_reason()).await;
    }
    let Some(database_id) = database_id.filter(|id| athleticstandard::model::is_record_id(id)) else {
        return close(&mut socket, CLOSE_REFUSED, NO_RECORD).await;
    };
    let principal_id = match person {
        Person::Admitted(principal_id) => principal_id,
        Person::Deleted => return close(&mut socket, CLOSE_REFUSED, ACCOUNT_DELETED).await,
        // Every link of this person is unlinked. Only "Allow again" on the
        // account page admits them again.
        Person::Unknown(principal_id) => {
            return match state.directory.link_standing(&principal_id, &database_id, computer_id.as_deref()).await {
                Ok(Some(LinkStanding::Unlinked { record_deleted })) => {
                    close(&mut socket, CLOSE_UNLINKED, unlinked(record_deleted)).await
                }
                _ => close(&mut socket, CLOSE_REFUSED, INVITATION_NEEDED).await,
            };
        }
    };
    // A computer that links its record again replaces its own earlier link, so
    // only other records count.
    let most = state.config.limits.computer_links_per_person;
    if state.connector.links.others_of(&principal_id, &database_id) >= most {
        return close(&mut socket, CLOSE_TOO_MANY, &too_many_reason(most)).await;
    }
    let linked = state
        .directory
        .link_computer(&principal_id, &database_id, &ath_version, computer_id.as_deref(), new_link)
        .await;
    let row = match linked {
        Ok(Some(LinkStanding::Linked(row))) => row,
        Ok(Some(LinkStanding::Unlinked { record_deleted })) => {
            return close(&mut socket, CLOSE_UNLINKED, unlinked(record_deleted)).await;
        }
        Ok(Some(LinkStanding::OtherComputer)) => return close(&mut socket, CLOSE_REPLACED, OTHER_COMPUTER).await,
        // The refusal lasts on the computer: an old computer that slept through
        // another computer's `ath mcp link` and `ath mcp unlink` stays unlinked.
        Ok(None) => return close(&mut socket, CLOSE_REFUSED, NOT_LINKED_HERE).await,
        Err(error) => {
            crate::error::log("recording a computer link", error);
            return close(&mut socket, 1011, NOT_RECORDED).await;
        }
    };
    // The link is in the list before the computer hears welcome, so a computer
    // that was welcomed can always be reached. A call sent meanwhile waits in the
    // outbox, and goes out after the welcome.
    let timing = state.connector.links.timing();
    let (outbox, mut inbox) = mpsc::unbounded_channel();
    let link = Arc::new(Link::new(row.link_id.clone(), principal_id.clone(), database_id, computer_id, outbox, timing));
    if let Some(earlier) = state.connector.links.add(link.clone()) {
        let reason = if earlier.computer_id == link.computer_id { LINKED_AGAIN } else { TAKEN };
        earlier.close(CLOSE_REPLACED, reason);
    }
    // The row is read again now that the link is in the list. An unlink, a
    // deletion, or another computer's new link that changed the row meanwhile
    // either shows here, or finds this link in the list and closes it.
    match state.directory.link_standing(&link.principal_id, &link.database_id, link.computer_id.as_deref()).await {
        Ok(Some(LinkStanding::Unlinked { record_deleted })) => {
            state.connector.links.remove(&link);
            return close(&mut socket, CLOSE_UNLINKED, unlinked(record_deleted)).await;
        }
        Ok(Some(LinkStanding::OtherComputer)) => {
            state.connector.links.remove(&link);
            return close(&mut socket, CLOSE_REPLACED, OTHER_COMPUTER).await;
        }
        // The row went meanwhile, as for a goodbye or an account deletion.
        Ok(None) if link.computer_id.is_some() => {
            state.connector.links.remove(&link);
            return close(&mut socket, CLOSE_REFUSED, NOT_LINKED_HERE).await;
        }
        Ok(_) => {}
        Err(error) => crate::error::log("reading a computer link", error),
    }
    let welcome = HostMessage::Welcome { protocol: PROTOCOL, host_version: crate::version().to_string() };
    if socket.send(text(&welcome)).await.is_err() {
        state.connector.links.remove(&link);
        return;
    }
    let mut ping = tokio::time::interval(timing.ping_every);
    ping.tick().await;
    let mut said_goodbye = false;
    loop {
        tokio::select! {
            received = socket.recv() => match received {
                Some(Ok(Message::Text(text))) => {
                    link.heard_now();
                    match serde_json::from_str::<ComputerMessage>(&text) {
                        Ok(ComputerMessage::Done { id, .. }) if text.len() > LARGEST_ANSWER => {
                            link.answered(ComputerMessage::Done { id, executed: None, refused: Some(TOO_LARGE.to_string()) });
                        }
                        Ok(done @ ComputerMessage::Done { .. }) => link.answered(done),
                        _ => {}
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    said_goodbye = frame.is_some_and(|frame| frame.code == CLOSE_GOODBYE);
                    break;
                }
                Some(Err(_)) | None => break,
                Some(Ok(_)) => link.heard_now(),
            },
            outgoing = inbox.recv() => match outgoing {
                Some(Outgoing::Message(message)) => {
                    // A call with photos can be 34 MB, so its send gets time for
                    // its size on a slow connection.
                    let message = text(&message);
                    let size = if let Message::Text(body) = &message { body.len() } else { 0 };
                    let limit = timing.send_limit(size);
                    if !send_within(&mut socket, message, limit).await {
                        break;
                    }
                }
                Some(Outgoing::Close(code, reason)) => {
                    close(&mut socket, code, &reason).await;
                    break;
                }
                None => break,
            },
            _ = ping.tick() => {
                // The computer answers every ping, also while it runs a call. One
                // that missed three is off, asleep, or cut off without a close, so
                // its waiting calls end now instead of at their limit.
                if link.silent_for() > timing.silence_allowed(!link.pending.lock().expect("pending").waiting.is_empty()) {
                    let frame = CloseFrame { code: CLOSE_SILENT, reason: SILENT.into() };
                    let _ = send_within(&mut socket, Message::Close(Some(frame)), timing.ping_every).await;
                    break;
                }
                let ping_frame = Message::Ping(axum::body::Bytes::new());
                if !send_within(&mut socket, text(&HostMessage::Ping), timing.ping_every).await
                    || !send_within(&mut socket, ping_frame, timing.ping_every).await
                {
                    break;
                }
            }
        }
    }
    state.connector.links.remove(&link);
    // Every waiting call learns the computer went offline, and a call that gets
    // its turn from now on is not sent.
    link.end();
    // `ath mcp unlink` on the computer: the host forgets the link, so the
    // account page lists it no more, and a later `ath mcp link` works. Only a
    // row that names this computer goes. A computer with no identity leaves
    // the row to a connection that holds the record now.
    let computer_id = link.computer_id.as_deref();
    let noted = if said_goodbye {
        if computer_id.is_none() && state.connector.links.holds(&link.principal_id, &link.database_id) {
            Ok(())
        } else {
            state.directory.forget_computer(&link.principal_id, &link.database_id, computer_id).await.map(|_| ())
        }
    } else {
        state.directory.computer_seen(&link.link_id, computer_id).await
    };
    if let Err(error) = noted {
        crate::error::log("noting a computer link", error);
    }
}

/// Answer the goodbye of `ath mcp unlink`, which links nothing: forget this
/// computer's link of the record when the row names it, and close with
/// [`CLOSE_GOODBYE`] and a reason that says what the host did. A goodbye never
/// ends another computer's link (D407).
async fn goodbye(
    state: &Shared,
    person: &Person,
    protocol: u32,
    database_id: &str,
    computer_id: Option<&str>,
    socket: &mut WebSocket,
) {
    if protocol != PROTOCOL {
        return close(socket, CLOSE_UPDATE, &update_reason()).await;
    }
    let principal_id = match person {
        Person::Admitted(principal_id) | Person::Unknown(principal_id) => principal_id,
        Person::Deleted => return close(socket, CLOSE_GOODBYE, NO_ACCOUNT).await,
    };
    if !athleticstandard::model::is_record_id(database_id) {
        return close(socket, CLOSE_REFUSED, GOODBYE_NO_RECORD).await;
    }
    // A computer with no identity cannot tell its own link from another's.
    if computer_id.is_none() && state.connector.links.holds(principal_id, database_id) {
        return close(socket, CLOSE_GOODBYE, CONNECTED_NOW).await;
    }
    let reason = match state.directory.forget_computer(principal_id, database_id, computer_id).await {
        Ok(Farewell::Forgot) => {
            // This computer's own link process, if it is still connected.
            state.connector.links.close_computer(principal_id, database_id, computer_id, CLOSE_GOODBYE, UNLINKED_HERE);
            FORGOT
        }
        Ok(Farewell::Unlinked { record_deleted: false }) => ALREADY_UNLINKED,
        Ok(Farewell::Unlinked { record_deleted: true }) => ALREADY_DELETED,
        Ok(Farewell::OtherComputer) => KEPT_FOR_OTHER,
        Ok(Farewell::NoLink) => NO_LINK,
        Err(error) => {
            crate::error::log("forgetting a computer link", error);
            return close(socket, 1011, NOT_FORGOTTEN).await;
        }
    };
    close(socket, CLOSE_GOODBYE, reason).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats() -> ToolCall {
        ToolCall {
            tool: "stats".into(),
            inputs: Default::default(),
            mode: athleticstandard::mcp::run::Mode::Run,
            confirmation: None,
            confirmed_list: None,
            agent: None,
            agent_version: None,
            files: Vec::new(),
        }
    }

    /// Every reason the link route closes a link with fits in a close frame,
    /// 123 bytes. A longer one would end the connection with a protocol error,
    /// and the computer would never see it.
    #[test]
    fn every_close_reason_fits_in_a_close_frame() {
        for reason in [
            UNLINKED_ON_PAGE,
            RECORD_DELETED,
            OTHER_COMPUTER,
            TAKEN,
            LINKED_AGAIN,
            NOT_LINKED_HERE,
            ACCOUNT_DELETED,
            ACCOUNT_DELETING,
            INVITATION_NEEDED,
            FORGOT,
            ALREADY_UNLINKED,
            ALREADY_DELETED,
            KEPT_FOR_OTHER,
            NO_LINK,
            NO_ACCOUNT,
            CONNECTED_NOW,
            UNLINKED_HERE,
            HELLO_FIRST,
            NO_RECORD,
            GOODBYE_NO_RECORD,
            NOT_RECORDED,
            NOT_FORGOTTEN,
            SILENT,
            STOPPING,
            &update_reason(),
            &too_many_reason(usize::MAX),
        ] {
            assert!(reason.len() <= 123, "{} bytes: {reason}", reason.len());
        }
    }

    /// A call of 34 MB gets time for its size on a slow connection, and a
    /// waiting call gets time for the largest answer to arrive.
    #[test]
    fn a_large_call_and_a_large_answer_get_time_for_their_size() {
        let timing = Timing::default();
        let limit = timing.send_limit(34 * 1000 * 1000);
        assert!(limit > Duration::from_secs(150) && limit < Duration::from_secs(200), "{limit:?}");
        assert_eq!(timing.silence_allowed(false), Duration::from_secs(90));
        assert!(timing.silence_allowed(true) > Duration::from_secs(250), "{:?}", timing.silence_allowed(true));
    }

    /// A call that gets its turn after the link ended, while the host still
    /// writes down that the computer was seen, gets the offline message at once.
    /// It is never sent to a link that is gone, where it would wait its limit.
    #[tokio::test]
    async fn a_call_after_the_link_ended_is_not_sent() {
        let (outbox, mut inbox) = mpsc::unbounded_channel();
        let timing = Timing { answer_wait: Duration::from_secs(30), ..Timing::default() };
        let link = Link::new("link_1".into(), "principal_1".into(), "database_1".into(), None, outbox, timing);
        link.end();
        let started = Instant::now();
        let answer = link.call(stats(), Access::Full).await;
        assert_eq!(answer, Err(Failure::NoAnswer(crate::connector::OFFLINE.to_string())));
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(inbox.try_recv().is_err(), "nothing was sent");
    }
}
