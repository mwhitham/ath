//! Computer links: the WebSocket a computer keeps open to `/v1/links`, so chat
//! reaches the record on it while it is on (spec section 15.2, D380).
//!
//! The computer signs in with the host's own sign-in, so its token has the host
//! API's audience. Its first message is `hello` with the link protocol and the
//! record's database ID, and the host answers `welcome`. The host then sends
//! each chat call as a `call` with the access the athlete approved, and waits for
//! `done`. Calls to one computer run one at a time, and a few more may wait
//! their turn. A call is never kept for a computer that is off.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use athleticstandard::mcp::handler::{Executed, ToolCall};
use athleticstandard::mcp::link::{ComputerMessage, HostMessage, PROTOCOL};
use athleticstandard::mcp::settings::Access;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use tokio::sync::{mpsc, oneshot};

use crate::api::{Caller, Shared};
use crate::directory::LinkStanding;
use crate::error::ApiError;

/// How many calls may wait behind the one a computer is running.
pub const QUEUE: usize = 4;
/// How long a call waits for its turn and its answer together.
pub const ANSWER_WAIT: Duration = Duration::from_secs(600);
/// How long a new link has to say hello.
pub const HELLO_WAIT: Duration = Duration::from_secs(10);
/// How often an idle link is checked.
pub const PING_EVERY: Duration = Duration::from_secs(30);

/// Close codes the host sends, each with a reason a person can read.
pub const CLOSE_UPDATE: u16 = 4000;
pub const CLOSE_UNLINKED: u16 = 4001;
pub const CLOSE_REFUSED: u16 = 4002;
pub const CLOSE_REPLACED: u16 = 4003;
pub const CLOSE_STOPPING: u16 = 1001;

const WENT_OFFLINE: &str = "The athlete's computer went offline before it answered, so the result is unknown. Check the record before calling again.";
const BUSY: &str = "The athlete's computer is busy with other calls from this chat. Wait a moment, then call again.";
const TOO_SLOW: &str =
    "The athlete's computer did not answer in time, so the result is unknown. Check the record before calling again.";

enum Outgoing {
    Message(HostMessage),
    Close(u16, String),
}

/// One linked computer that is connected now.
pub struct Link {
    pub link_id: String,
    pub principal_id: String,
    /// The database ID of the record on the computer.
    pub database_id: String,
    outbox: mpsc::UnboundedSender<Outgoing>,
    pending: Mutex<HashMap<String, oneshot::Sender<ComputerMessage>>>,
    turn: tokio::sync::Mutex<()>,
    /// Calls running or waiting.
    in_line: AtomicUsize,
}

/// Leaves the line when the call ends, however it ends.
struct InLine<'a>(&'a AtomicUsize);

impl Drop for InLine<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Link {
    /// Run one call on the computer and wait for its answer. The computer runs
    /// it with the narrower of its own limit and `access`.
    pub async fn call(&self, call: ToolCall, access: Access) -> Result<Executed, String> {
        if self.in_line.fetch_add(1, Ordering::SeqCst) > QUEUE {
            self.in_line.fetch_sub(1, Ordering::SeqCst);
            return Err(BUSY.to_string());
        }
        let _in_line = InLine(&self.in_line);
        let started = Instant::now();
        let Ok(_turn) = tokio::time::timeout(ANSWER_WAIT, self.turn.lock()).await else {
            return Err(TOO_SLOW.to_string());
        };
        let id = uuid::Uuid::new_v4().simple().to_string();
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().expect("pending calls").insert(id.clone(), sender);
        let message = HostMessage::Call { id: id.clone(), call: Box::new(call), access };
        if self.outbox.send(Outgoing::Message(message)).is_err() {
            self.pending.lock().expect("pending calls").remove(&id);
            return Err(super::OFFLINE.to_string());
        }
        let left = ANSWER_WAIT.saturating_sub(started.elapsed());
        match tokio::time::timeout(left, receiver).await {
            Ok(Ok(ComputerMessage::Done { executed: Some(executed), .. })) => Ok(*executed),
            Ok(Ok(ComputerMessage::Done { refused: Some(refused), .. })) => Err(refused),
            Ok(Ok(_)) => Err("The athlete's computer sent an answer the host cannot read.".to_string()),
            Ok(Err(_)) => Err(WENT_OFFLINE.to_string()),
            Err(_) => {
                self.pending.lock().expect("pending calls").remove(&id);
                Err(TOO_SLOW.to_string())
            }
        }
    }

    /// Close the link with a reason the computer shows the athlete.
    pub fn close(&self, code: u16, reason: &str) {
        let _ = self.outbox.send(Outgoing::Close(code, reason.to_string()));
    }

    fn answered(&self, done: ComputerMessage) {
        let ComputerMessage::Done { id, .. } = &done else { return };
        if let Some(sender) = self.pending.lock().expect("pending calls").remove(id) {
            let _ = sender.send(done);
        }
    }

    fn waiting(&self) -> bool {
        !self.pending.lock().expect("pending calls").is_empty()
    }
}

/// The computers linked now, for every person.
#[derive(Default)]
pub struct Links {
    open: Mutex<Vec<Arc<Link>>>,
}

impl Links {
    /// This person's connected computer that holds this record. Another
    /// person's computer is never returned.
    pub fn connected(&self, principal_id: &str, database_id: &str) -> Option<Arc<Link>> {
        self.open
            .lock()
            .expect("links")
            .iter()
            .find(|link| link.principal_id == principal_id && link.database_id == database_id)
            .cloned()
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
            link.close(CLOSE_STOPPING, "The host is stopping. The computer links again when it is back.");
        }
    }

    /// How many links are connected now.
    pub fn count(&self) -> usize {
        self.open.lock().expect("links").len()
    }
}

/// `GET /v1/links`: a computer links its record (spec section 15.2). Only a
/// token issued to the connector's computer app links. Another app of the same
/// person would otherwise receive every chat call for the record, and its
/// answers would be shown as the record's.
pub(crate) async fn route(State(state): State<Shared>, caller: Caller, upgrade: WebSocketUpgrade) -> Response {
    let Some(connector) = &state.config.connector else { return super::not_running() };
    if caller.service {
        return ApiError::permission_denied("A service adds data to records; it never links a computer")
            .into_response();
    }
    let Some(computer_app) = connector.computer_client_id.as_deref() else {
        return ApiError::permission_denied(
            "This host names no app for linking computers, so it links none. The operator sets `connector.computer_client_id`.",
        )
        .into_response();
    };
    if caller.client_id != computer_app {
        return ApiError::permission_denied(
            "Only `ath mcp link` links a computer, and this token was issued to another app",
        )
        .into_response();
    }
    let principal_id = caller.principal.principal_id;
    upgrade.on_upgrade(move |socket| serve(state, principal_id, socket))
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

async fn serve(state: Shared, principal_id: String, mut socket: WebSocket) {
    let Ok(Some(first)) = tokio::time::timeout(HELLO_WAIT, first_text(&mut socket)).await else {
        return close(&mut socket, CLOSE_REFUSED, "The computer must say hello first.").await;
    };
    let Ok(ComputerMessage::Hello { protocol, ath_version, database_id }) = serde_json::from_str(&first) else {
        return close(&mut socket, CLOSE_REFUSED, "The computer must say hello first.").await;
    };
    if protocol != PROTOCOL {
        let reason =
            format!("This host speaks link protocol {PROTOCOL}. Update ath with `ath --update`, then link again.");
        return close(&mut socket, CLOSE_UPDATE, &reason).await;
    }
    let Some(database_id) = database_id.filter(|id| athleticstandard::model::is_record_id(id)) else {
        return close(&mut socket, CLOSE_REFUSED, "This computer has no record to link. Run `ath init` first.").await;
    };
    let row = match state.directory.link_computer(&principal_id, &database_id, &ath_version).await {
        Ok(LinkStanding::Linked(row)) => row,
        Ok(LinkStanding::Unlinked) => {
            let reason = "This computer was unlinked on the host's account page. Allow it again there to link it.";
            return close(&mut socket, CLOSE_UNLINKED, reason).await;
        }
        Err(error) => {
            eprintln!("ath-host: recording a computer link: {error}");
            return close(&mut socket, 1011, "The host could not record the link. Try again later.").await;
        }
    };
    let welcome = HostMessage::Welcome { protocol: PROTOCOL, host_version: crate::version().to_string() };
    if socket.send(text(&welcome)).await.is_err() {
        return;
    }
    let (outbox, mut inbox) = mpsc::unbounded_channel();
    let link = Arc::new(Link {
        link_id: row.link_id.clone(),
        principal_id: principal_id.clone(),
        database_id,
        outbox,
        pending: Mutex::new(HashMap::new()),
        turn: tokio::sync::Mutex::new(()),
        in_line: AtomicUsize::new(0),
    });
    if let Some(earlier) = state.connector.links.add(link.clone()) {
        earlier.close(CLOSE_REPLACED, "This computer linked again on another connection.");
    }
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            received = socket.recv() => match received {
                Some(Ok(Message::Text(text))) => {
                    heard = Instant::now();
                    if let Ok(done @ ComputerMessage::Done { .. }) = serde_json::from_str::<ComputerMessage>(&text) {
                        link.answered(done);
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => heard = Instant::now(),
            },
            outgoing = inbox.recv() => match outgoing {
                Some(Outgoing::Message(message)) => {
                    if socket.send(text(&message)).await.is_err() {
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
                // A computer that runs a long call may be quiet; one with
                // nothing to do answers each ping.
                if !link.waiting() && heard.elapsed() > PING_EVERY * 3 {
                    break;
                }
                if heard.elapsed() >= PING_EVERY && socket.send(text(&HostMessage::Ping)).await.is_err() {
                    break;
                }
            }
        }
    }
    state.connector.links.remove(&link);
    // Dropping the waiting answers tells each waiting call the computer went
    // offline.
    link.pending.lock().expect("pending calls").clear();
    if let Err(error) = state.directory.computer_seen(&link.link_id).await {
        eprintln!("ath-host: noting a computer link: {error}");
    }
}
