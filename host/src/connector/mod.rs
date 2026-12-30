//! The hosted MCP connector for chat apps such as Claude and ChatGPT (spec
//! section 15, D380, D381, D384).
//!
//! A chat app calls `<public_url>/mcp` with a token whose audience is that
//! address. The host checks the token, and the token goes no further. The calls
//! run with the same tool code as `ath mcp serve` (`athleticstandard::mcp`), with
//! `hosted` set, so a tool never names a file and never asks for a secret.
//!
//! The record lives in one of two homes: on the athlete's computer, which keeps
//! a WebSocket open to the host ([`links`]), or in a copy on the host
//! ([`copy`]). A record is named by its database ID, which both homes share.
//! The athlete approves each chat app for one record on the host's approval
//! page ([`pages`]).
//!
//! - [`check`] is `ath-host check-sign-in`.

pub mod account;
pub mod check;
pub mod copy;
pub mod links;
pub mod pages;
pub mod photos;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use athleticstandard::mcp::confirm;
use athleticstandard::mcp::handler::{tool_list, Backend, Executed, Handler, ToolCall};
use athleticstandard::mcp::settings::Access;
use athleticstandard::mcp::views;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ElicitRequest, ElicitRequestParams,
    InputRequest, InputRequests, InputRequiredResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse, RequestStateCodec, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::Value;
use tokio::sync::RwLock;

use crate::api::{AppState, Shared};
use crate::directory::{Athlete, ChatAppApproval, ComputerLink, Principal};
use crate::error::{ApiError, ApiResult};

/// How long the provider's published settings are kept before they are read
/// again.
const PROVIDER_LIFETIME: Duration = Duration::from_secs(600);

/// How long a chat app that can open links is given to answer the request to
/// open the approval page.
const URL_WAIT: Duration = Duration::from_secs(120);

/// The key of the approval link in an "input required" result.
const APPROVE: &str = "approve";

/// What the hosted connector keeps while the host runs.
pub struct Connector {
    /// Seals a confirmation form's request between two calls, for every
    /// connection to this host.
    pub codec: Arc<RequestStateCodec>,
    /// The computers linked now.
    pub links: links::Links,
    /// Chat app sessions on MCP versions before 2026-07-28.
    sessions: Arc<LocalSessionManager>,
    server: StreamableHttpServerConfig,
    /// The sign-in provider's published settings, read when first needed.
    provider: RwLock<Option<(Instant, Value)>>,
    /// The chat tool calls running now.
    calls: Arc<InFlight>,
    /// Set when the host stops, which ends every chat app event stream.
    streams_end: tokio::sync::watch::Sender<bool>,
}

/// A count of work that runs now, and a way to wait until none does.
#[derive(Default)]
pub struct InFlight {
    count: AtomicUsize,
    idle: tokio::sync::Notify,
}

/// One piece of work counted in an [`InFlight`], until it is dropped.
pub struct Entered(Arc<InFlight>);

impl InFlight {
    pub fn enter(self: &Arc<Self>) -> Entered {
        self.count.fetch_add(1, Ordering::SeqCst);
        Entered(self.clone())
    }

    /// Wait until nothing runs, for at most `wait`. True when nothing runs.
    pub async fn idle(&self, wait: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            // Made before the count is read, so a wake between the two is kept.
            let notified = self.idle.notified();
            if self.count.load(Ordering::SeqCst) == 0 {
                return true;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return self.count.load(Ordering::SeqCst) == 0;
            }
        }
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

impl Default for Connector {
    fn default() -> Self {
        Connector::new()
    }
}

impl Connector {
    pub fn new() -> Connector {
        // The host checks every request's token before the library sees it, so
        // the library's check of the `Host` header, which protects programs
        // without sign-in on a person's computer, is left off.
        let server = StreamableHttpServerConfig::default().disable_allowed_hosts().with_json_response(true);
        Connector {
            codec: Arc::new(confirm::new_codec()),
            links: links::Links::default(),
            sessions: Arc::new(LocalSessionManager::default()),
            server,
            provider: RwLock::new(None),
            calls: Arc::default(),
            streams_end: tokio::sync::watch::channel(false).0,
        }
    }

    /// Stop: let the chat tool calls that run finish, for at most `wait`, so
    /// each app gets its real result. Then end every chat app event stream and
    /// close every computer link. A call still running after `wait` is ended.
    pub async fn wind_down(&self, wait: Duration) {
        let finished = self.calls.idle(wait).await;
        let _ = self.streams_end.send(true);
        self.links.close_all();
        if !finished {
            self.server.cancellation_token.cancel();
        }
    }

    /// The sign-in provider's published settings.
    pub async fn provider(&self, issuer: &str) -> ApiResult<Value> {
        if let Some((read_at, settings)) = &*self.provider.read().await {
            if read_at.elapsed() < PROVIDER_LIFETIME {
                return Ok(settings.clone());
            }
        }
        let issuer = issuer.to_string();
        let found = tokio::task::spawn_blocking(move || check::fetch_metadata(&issuer))
            .await
            .map_err(|error| ApiError::internal("reading the provider's settings", error))?
            .map_err(|error| ApiError::internal("reading the provider's settings", error))?;
        *self.provider.write().await = Some((Instant::now(), found.1.clone()));
        Ok(found.1)
    }
}

/// A person signed in to a chat app, as the `/mcp` route found them.
#[derive(Debug, Clone)]
pub struct ChatCaller {
    pub principal: Principal,
    /// The chat app's client ID at the sign-in provider.
    pub client_id: String,
}

/// On a host that takes people by invitation only (`open_enrollment` false),
/// the connector serves only a person the host knows, with the message the host
/// API gives a person without an invitation.
pub(crate) async fn admitted(state: &AppState, principal_id: &str) -> ApiResult<()> {
    if state.config.open_enrollment {
        return Ok(());
    }
    match state.directory.knows(principal_id).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(ApiError::permission_denied(format!(
            "{}. If you have an invitation code, enter it on your account page: {}/account",
            ApiError::invitation_needed().message,
            state.config.public_base()
        ))),
        Err(error) => Err(ApiError::internal("directory", error)),
    }
}

/// The connector's settings, or `None` when this host runs no connector.
fn running(state: &AppState) -> Option<&crate::config::ConnectorConfig> {
    state.config.connector.as_ref()
}

/// The answer when this host runs no connector.
pub(crate) fn not_running() -> Response {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "This host does not run the hosted connector").into_response()
}

/// A 401 that names the connector's protected-resource metadata and the scopes
/// to ask for (RFC 9728 section 5.1, RFC 6750 section 3).
fn challenge(state: &AppState, refused: Option<&str>) -> Response {
    let base = state.config.public_base();
    let scopes = running(state).map(|connector| connector.scopes.join(" ")).unwrap_or_default();
    let mut value =
        format!("Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource/mcp\", scope=\"{scopes}\"");
    if refused.is_some() {
        value.push_str(", error=\"invalid_token\"");
    }
    let message = refused.unwrap_or("Sign in to use this connector, and send the access token as a Bearer token");
    let mut response = ApiError::sign_in_required(message).into_response();
    if let Ok(value) = HeaderValue::from_str(&value) {
        response.headers_mut().insert(header::WWW_AUTHENTICATE, value);
    }
    response
}

/// `GET /.well-known/oauth-protected-resource/mcp`: the connector's resource and
/// the sign-in provider as its only authorization server (spec section 15.1).
pub(crate) async fn protected_resource(State(state): State<Shared>) -> Response {
    let Some(connector) = running(&state) else { return not_running() };
    axum::Json(crate::shapes::ProtectedResource {
        resource: state.config.connector_resource(),
        authorization_servers: vec![state.verifier.issuer().to_string()],
        bearer_methods_supported: vec!["header".to_string()],
        resource_name: "Athletic Standard connector".to_string(),
        scopes_supported: Some(connector.scopes.clone()),
    })
    .into_response()
}

/// `POST`, `GET`, and `DELETE /mcp`: one MCP message, a session's event stream,
/// or the end of a session. The token is checked here and removed, so neither
/// the library nor a linked computer ever sees it (spec section 15.1).
pub(crate) async fn mcp(State(state): State<Shared>, mut request: Request) -> Response {
    if running(&state).is_none() {
        return not_running();
    }
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(crate::api::bearer_token)
        .map(str::to_string);
    let Some(token) = token else { return challenge(&state, None) };
    let verified = match state.verifier.verify_connector(&token, &state.config.connector_resource()).await {
        Ok(verified) => verified,
        // Only a refused token is the app's to fix. When the host cannot read
        // the provider's signing keys, its own error goes back unchanged, so
        // the app keeps its token.
        Err(error) if error.status == StatusCode::UNAUTHORIZED => return challenge(&state, Some(&error.message)),
        Err(error) => return error.into_response(),
    };
    if verified.service {
        return ApiError::permission_denied("A service adds data to records; it never uses the connector")
            .into_response();
    }
    let principal = match state.directory.principal(&verified.issuer, &verified.subject, verified.name.as_deref()).await
    {
        Ok(principal) => principal,
        Err(error) => return ApiError::internal("directory", error).into_response(),
    };
    if let Err(error) = state.limiter.person(&state.config.limits, &principal.principal_id, request.headers()) {
        return error.into_response();
    }
    if let Err(error) = admitted(&state, &principal.principal_id).await {
        return error.into_response();
    }
    request.headers_mut().remove(header::AUTHORIZATION);
    request.extensions_mut().insert(ChatCaller { principal, client_id: verified.client_id });
    let event_stream = request.method() == axum::http::Method::GET;
    let weak = Arc::downgrade(&state);
    let service = StreamableHttpService::new(
        move || Ok(HostedServer { state: weak.clone(), bound: OnceLock::new() }),
        state.connector.sessions.clone(),
        state.connector.server.clone(),
    );
    let response = service.handle(request).await.map(axum::body::Body::new);
    if !event_stream {
        return response;
    }
    // A session's event stream stays open until the host stops. It ends then,
    // after the calls that run finish, so the host can stop.
    use futures_util::StreamExt;
    let mut stopping = state.connector.streams_end.subscribe();
    let (parts, body) = response.into_parts();
    let until_stop = body.into_data_stream().take_until(async move {
        let _ = stopping.wait_for(|stopped| *stopped).await;
    });
    Response::from_parts(parts, axum::body::Body::from_stream(until_stop))
}

/// The MCP server for one chat app connection. On MCP versions before
/// 2026-07-28 it lives as long as the session, which belongs to the person and
/// app that started it.
pub struct HostedServer {
    state: Weak<AppState>,
    /// The person and app the session belongs to.
    bound: OnceLock<(String, String)>,
}

impl HostedServer {
    fn caller(&self, context: &RequestContext<RoleServer>) -> Result<(Shared, ChatCaller), ErrorData> {
        let state = self.state.upgrade().ok_or_else(|| ErrorData::internal_error("the host is stopping", None))?;
        let caller = context
            .extensions
            .get::<axum::http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<ChatCaller>())
            .cloned()
            .ok_or_else(|| ErrorData::invalid_request("the request names no signed-in person", None))?;
        let key = (caller.principal.principal_id.clone(), caller.client_id.clone());
        if self.bound.get_or_init(|| key.clone()) != &key {
            return Err(ErrorData::invalid_request("this session belongs to another person or app", None));
        }
        Ok((state, caller))
    }
}

impl ServerHandler for HostedServer {
    fn get_info(&self) -> ServerConfig {
        athleticstandard::mcp::server::info()
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let (state, caller) = self.caller(&context)?;
        // An app the athlete has not approved sees the full list; each call
        // then answers with the approval link.
        let approvals = state
            .directory
            .chat_app_approvals_for(&caller.principal.principal_id, &caller.client_id)
            .await
            .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
        let access = approvals.first().map_or(Access::Full, |approval| approval.access.clone());
        Ok(ListToolsResult::with_all_items(tool_list(true, &access)))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tool_list(true, &Access::Full).into_iter().find(|tool| tool.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let (state, caller) = self.caller(&context)?;
        // A stop waits for this call to finish (spec section 15.6).
        let _running = state.connector.calls.enter();
        answer(&state, &caller, request, &context).await
    }

    /// The views, the same pages `ath mcp serve` serves (spec section 12.9).
    /// They hold no data, so an app the athlete has not approved may read
    /// them; each draws only a result the app was given.
    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        self.caller(&context)?;
        Ok(views::list())
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        self.caller(&context)?;
        views::read(&request.uri).map(ReadResourceResponse::from)
    }
}

// ---- Record homes ------------------------------------------------------------------

/// One record a person has on this host or a linked computer, by its database
/// ID.
#[derive(Debug, Clone)]
pub struct KnownRecord {
    pub database_id: String,
    /// The copy on this host, when there is one.
    pub copy: Option<Athlete>,
    /// The computer link, when one was made and not unlinked.
    pub link: Option<ComputerLink>,
    /// The linked computer is connected now.
    pub connected: bool,
}

/// One copy of a record on this host that a person owns, in any state:
/// active, frozen for a move, moved away (`retired`), or arriving (`staged`).
#[derive(Debug, Clone)]
pub struct OwnedCopy {
    pub athlete: Athlete,
    /// The record's database ID. For a copy that is being deleted, which is
    /// not read, it is the one its deletion request names. `None` when the
    /// host could not read the copy.
    pub database_id: Option<String>,
    /// An unfinished deletion names this copy.
    pub deleting: bool,
}

/// Every athlete row this person owns, one entry each, oldest first, for the
/// account page and its download (D402). Unlike [`known_records`], two
/// copies with one database ID are both here, and so is a copy that cannot
/// be read.
pub async fn owned_copies(state: &AppState, principal_id: &str) -> ApiResult<Vec<OwnedCopy>> {
    let directory = &state.directory;
    let failed = |error: crate::db::DbError| ApiError::internal("directory", error);
    let open = directory.open_deletions(Some(principal_id)).await.map_err(failed)?;
    let mut athletes = directory.all_athletes_of(principal_id).await.map_err(failed)?;
    athletes.sort_by(|one, other| (&one.created_at, &one.resource_id).cmp(&(&other.created_at, &other.resource_id)));
    let mut copies = Vec::new();
    for athlete in athletes {
        let request = open.iter().find(|request| request.athlete_id.as_deref() == Some(athlete.resource_id.as_str()));
        let (database_id, deleting) = match request {
            Some(request) => (request.database_id.clone(), true),
            None => (
                state.storage.read(&athlete.resource_id, |store| Ok(store.metadata().database_id.clone())).await.ok(),
                false,
            ),
        };
        copies.push(OwnedCopy { athlete, database_id, deleting });
    }
    Ok(copies)
}

/// Every record this person has, one for each database ID, in a fixed order:
/// host copies first, then linked computers. Chat calls and the approval page
/// use it. A copy that is being deleted is left out.
pub async fn known_records(state: &AppState, principal_id: &str) -> ApiResult<Vec<KnownRecord>> {
    let mut known: Vec<KnownRecord> = Vec::new();
    let athletes = state
        .directory
        .athletes_owned_by(principal_id)
        .await
        .map_err(|error| ApiError::internal("directory", error))?;
    for athlete in athletes.into_iter().filter(|athlete| athlete.state == "active" || athlete.state == "frozen") {
        let Ok(database_id) =
            state.storage.read(&athlete.resource_id, |store| Ok(store.metadata().database_id.clone())).await
        else {
            continue;
        };
        match known.iter_mut().find(|record| record.database_id == database_id) {
            // Two host records with one database ID: the first one answers.
            Some(_) => {}
            None => known.push(KnownRecord { database_id, copy: Some(athlete), link: None, connected: false }),
        }
    }
    let links =
        state.directory.computer_links(principal_id).await.map_err(|error| ApiError::internal("directory", error))?;
    for link in links.into_iter().filter(|link| link.unlinked_at.is_none()) {
        let connected = state.connector.links.connected(principal_id, &link.database_id).is_some();
        match known.iter_mut().find(|record| record.database_id == link.database_id) {
            Some(record) => {
                record.connected = connected;
                record.link = Some(link);
            }
            None => known.push(KnownRecord {
                database_id: link.database_id.clone(),
                copy: None,
                link: Some(link),
                connected,
            }),
        }
    }
    Ok(known)
}

/// Where one call runs.
pub enum Home {
    Computer(ComputerHome),
    Copy(copy::HostCopy),
}

/// A linked computer, for one person's chat app and one record.
pub struct ComputerHome {
    pub link: Arc<links::Link>,
    pub state: Shared,
    pub principal_id: String,
    pub client_id: String,
    /// The record's database ID, which the approval names.
    pub database_id: String,
}

/// The refusal when the athlete withdrew or changed an app's approval while
/// its call waited.
pub const APPROVAL_CHANGED: &str =
    "The athlete changed or withdrew this app's approval while this call waited, so nothing was saved or sent. Ask again.";

/// True while this app's approval for the record is in force with `access`.
pub async fn still_approved(
    state: &AppState,
    principal_id: &str,
    client_id: &str,
    database_id: &str,
    access: &Access,
) -> Result<bool, String> {
    let approvals =
        state.directory.chat_app_approvals_for(principal_id, client_id).await.map_err(|error| error.to_string())?;
    Ok(approvals.iter().any(|approval| approval.database_id == database_id && &approval.access == access))
}

impl Home {
    /// The sentence added to the summary, so the athlete knows which home
    /// answered (spec section 15.3).
    fn note(&self) -> &'static str {
        match self {
            Home::Computer(_) => "The athlete's computer answered.",
            Home::Copy(_) => "The copy on this host answered.",
        }
    }
}

/// A home, whether it ran a call, and what it adds to the summary. A call the
/// host refused first reached no home.
struct Answering {
    home: Home,
    ran: std::sync::atomic::AtomicBool,
    /// A sentence for the summary, such as that a save repeats an earlier one.
    note: std::sync::Mutex<Option<String>>,
    /// What each call the home ran touched, for the audit log: the tool, whether
    /// it changed the record, and the data categories of the records in its
    /// result.
    touched: std::sync::Mutex<Vec<(String, bool, Vec<String>)>>,
}

impl Answering {
    fn answered(&self) {
        self.ran.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// `executed` is what the home answered; `repeat` is true for a save that
    /// repeats an earlier one. Only a save that ran and saved is a change.
    fn touched(&self, call: &ToolCall, executed: Option<&Executed>, repeat: bool) {
        let saved = executed.is_some_and(|executed| executed.ran.status == 0);
        let changed = call.mode == athleticstandard::mcp::run::Mode::Save && saved && !repeat;
        let categories =
            executed.and_then(|executed| executed.value.as_ref()).map(result_categories).unwrap_or_default();
        self.touched.lock().expect("the audit").push((call.tool.clone(), changed, categories));
    }
}

/// The data categories of the records in a tool's result. The audit log keeps
/// these, never the values.
pub fn result_categories(value: &Value) -> Vec<String> {
    fn records(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(map) => {
                if map.get("record_type").is_some_and(Value::is_string) && map.contains_key("data") {
                    found.push(value.clone());
                }
                map.values().for_each(|inner| records(inner, found));
            }
            Value::Array(items) => items.iter().for_each(|inner| records(inner, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    records(value, &mut found);
    let lookup = athleticstandard::access::MemoryLookup::new(found.clone());
    let description = athleticstandard::access::AccessDescription::full();
    let now = crate::directory::now();
    let filter = athleticstandard::access::Filter::new(&description, &now, &lookup);
    let mut categories: Vec<String> = found
        .iter()
        .flat_map(|record| filter.categories_of(record))
        .map(|category| category.as_str().to_string())
        .collect();
    categories.sort();
    categories.dedup();
    categories
}

impl Backend for Answering {
    async fn execute(&self, mut call: ToolCall, access: Access) -> Result<Executed, String> {
        // Photos sent in the chat: the host downloads them, and the home gets
        // their bytes (spec section 12.7).
        if athleticstandard::mcp::files::attaches(call.spec()?) {
            let offered = athleticstandard::mcp::files::take_photos(&mut call.inputs)?;
            if !offered.is_empty() {
                let state = match &self.home {
                    Home::Computer(home) => &home.state,
                    Home::Copy(copy) => &copy.state,
                };
                let test_server =
                    state.config.connector.as_ref().and_then(|connector| connector.test_photo_server.clone());
                call.files = tokio::task::spawn_blocking(move || photos::download(&offered, test_server.as_deref()))
                    .await
                    .map_err(|_| "the host could not download a photo, so nothing was saved".to_string())??;
            }
        }
        match &self.home {
            Home::Computer(home) => {
                let turn = home.link.take_turn().await?;
                // The athlete may have withdrawn or changed the approval while
                // the call waited its turn behind a slow one.
                let approved =
                    still_approved(&home.state, &home.principal_id, &home.client_id, &home.database_id, &access);
                if !approved.await? {
                    return Err(APPROVAL_CHANGED.to_string());
                }
                let asked = call.clone();
                match turn.send(call, access).await {
                    Ok(executed) => {
                        self.answered();
                        self.touched(&asked, Some(&executed), false);
                        Ok(executed)
                    }
                    Err(links::Failure::Refused(message)) => {
                        self.answered();
                        self.touched(&asked, None, false);
                        Err(message)
                    }
                    Err(links::Failure::NoAnswer(message)) => Err(message),
                }
            }
            Home::Copy(copy) => {
                let asked = call.clone();
                let (executed, note) = copy.execute(call, access).await?;
                self.answered();
                self.touched(&asked, Some(&executed), note.is_some());
                *self.note.lock().expect("the note") = note;
                Ok(executed)
            }
        }
    }
}

/// What a chat app's call reaches.
enum Resolved {
    /// The approved record, and the home that answers for it.
    Answer(Box<(ChatAppApproval, Home)>),
    /// The approved record is only on a computer that is off.
    Offline,
    /// The athlete has not approved this app for any record that is here.
    /// `elsewhere` is true when the app is approved for a record that is not
    /// here now, as after the record file on the computer was replaced.
    Unapproved { elsewhere: bool },
    /// The person has no record on this host or a linked computer.
    NoRecord,
}

/// Choose the home for a call. The newest approval whose record can answer
/// wins. A connected computer answers before the copy on this host, because the
/// record on the computer is the athlete's own (D380).
async fn resolve(state: &Shared, caller: &ChatCaller) -> ApiResult<Resolved> {
    let principal_id = &caller.principal.principal_id;
    let known = known_records(state, principal_id).await?;
    if known.is_empty() {
        return Ok(Resolved::NoRecord);
    }
    let approvals = state
        .directory
        .chat_app_approvals_for(principal_id, &caller.client_id)
        .await
        .map_err(|error| ApiError::internal("directory", error))?;
    let mut offline = false;
    for approval in approvals {
        let Some(record) = known.iter().find(|record| record.database_id == approval.database_id) else { continue };
        if let Some(link) = state.connector.links.connected(principal_id, &approval.database_id) {
            let home = ComputerHome {
                link,
                state: state.clone(),
                principal_id: principal_id.clone(),
                client_id: caller.client_id.clone(),
                database_id: approval.database_id.clone(),
            };
            return Ok(Resolved::Answer(Box::new((approval, Home::Computer(home)))));
        }
        if let Some(athlete) = &record.copy {
            let copy = copy::HostCopy {
                state: state.clone(),
                athlete: athlete.clone(),
                principal_id: principal_id.clone(),
                client_id: caller.client_id.clone(),
                database_id: approval.database_id.clone(),
            };
            return Ok(Resolved::Answer(Box::new((approval, Home::Copy(copy)))));
        }
        offline |= record.link.is_some();
    }
    // The approved record is only on a computer that is off. When another
    // record of this person can answer now, the computer may hold a new record
    // file, so the athlete is asked to approve the record that is here.
    let here = known.iter().any(|record| {
        record.copy.is_some() || state.connector.links.connected(principal_id, &record.database_id).is_some()
    });
    Ok(match (offline, here) {
        (true, false) => Resolved::Offline,
        (elsewhere, _) => Resolved::Unapproved { elsewhere },
    })
}

/// The plain message when the approved record is only on a computer that is
/// off. The host never keeps a call for later (spec section 15.2).
pub const OFFLINE: &str = "The athlete's computer is offline, so this chat cannot reach the record now. Nothing was read or saved, and the host keeps no call for later. The computer answers while it is on and `ath mcp link` runs on it.";

fn said(text: impl Into<String>) -> CallToolResponse {
    CallToolResult::success(vec![ContentBlock::text(text.into())]).into()
}

fn refused(text: impl Into<String>) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(text.into())]).into()
}

/// Answer one `tools/call` from a chat app.
async fn answer(
    state: &Shared,
    caller: &ChatCaller,
    request: CallToolRequestParams,
    context: &RequestContext<RoleServer>,
) -> Result<CallToolResponse, ErrorData> {
    let (request, asked_before) = without_approval_answer(request);
    let resolved = match resolve(state, caller).await {
        Ok(resolved) => resolved,
        Err(error) => return Ok(refused(error.message)),
    };
    match resolved {
        Resolved::NoRecord => Ok(said(format!(
            "This person has no Athletic Standard record on this host yet, so nothing was read or saved. To chat about the record on a computer, the athlete runs `ath mcp link {base}` on it. To keep a copy on this host, the athlete runs `ath host connect` on the computer.",
            base = state.config.public_base()
        ))),
        Resolved::Offline => Ok(said(OFFLINE)),
        Resolved::Unapproved { elsewhere } => ask_for_approval(state, caller, context, asked_before, elsewhere).await,
        Resolved::Answer(answer) => {
            let (approval, home) = *answer;
            let note = home.note();
            let (home_name, athlete_id) = match &home {
                Home::Computer(_) => ("computer", None),
                Home::Copy(copy) => ("copy", Some(copy.athlete.resource_id.clone())),
            };
            let backend = Arc::new(Answering {
                home,
                ran: Default::default(),
                note: Default::default(),
                touched: Default::default(),
            });
            let database_id = approval.database_id.clone();
            let handler = Handler {
                backend: backend.clone(),
                access: approval.access,
                app: None,
                hosted: true,
                codec: state.connector.codec.clone(),
            };
            let mut response = handler.call(&request, context).await?;
            let touched = std::mem::take(&mut *backend.touched.lock().expect("the audit"));
            for (tool, changed, categories) in touched {
                let event = crate::directory::AuditEvent {
                    at: String::new(),
                    actor: crate::directory::Actor::ChatApp.as_str().to_string(),
                    principal_id: Some(caller.principal.principal_id.clone()),
                    client_id: Some(caller.client_id.clone()),
                    athlete_id: athlete_id.clone(),
                    database_id: Some(database_id.clone()),
                    action: if changed { "change" } else { "read" }.to_string(),
                    tool: Some(tool),
                    home: Some(home_name.to_string()),
                    categories,
                };
                if let Err(error) = state.directory.audit(&event).await {
                    crate::error::log("writing the audit log", error);
                }
            }
            if let CallToolResponse::Complete(result) = &mut response {
                if let Some(said) = backend.note.lock().expect("the note").take() {
                    add_note(result, &said);
                }
                if backend.ran.load(std::sync::atomic::Ordering::SeqCst) {
                    add_note(result, note);
                }
            }
            Ok(response)
        }
    }
}

/// Add a sentence to the summary line, the first text of a result.
fn add_note(result: &mut CallToolResult, note: &str) {
    let first = result.content.first().and_then(|content| content.as_text()).map(|text| text.text.clone());
    match first {
        Some(text) => result.content[0] = ContentBlock::text(format!("{text} {note}")),
        None => result.content.insert(0, ContentBlock::text(note)),
    }
}

/// A call that comes back from the approval link of MCP 2026-07-28 carries the
/// app's answer to it. The answer is taken off, so the tool sees the call as it
/// was. The second value is true when the call is such a return.
fn without_approval_answer(mut request: CallToolRequestParams) -> (CallToolRequestParams, bool) {
    let returned = request.input_responses.as_ref().is_some_and(|responses| responses.contains_key(APPROVE));
    if returned {
        request.input_responses = None;
        request.request_state = None;
    }
    (request, returned)
}

fn modern(context: &RequestContext<RoleServer>) -> bool {
    context.protocol_version().is_some_and(|version| version.as_str() >= ProtocolVersion::V_2026_07_28.as_str())
}

/// The first call from an app the athlete has not approved: a normal result
/// with a link to the approval page (spec sections 13.2 and 15.5). An app that
/// can open links is asked to open it first (MCP URL elicitation).
async fn ask_for_approval(
    state: &Shared,
    caller: &ChatCaller,
    context: &RequestContext<RoleServer>,
    asked_before: bool,
    elsewhere: bool,
) -> Result<CallToolResponse, ErrorData> {
    let client = context.client_info();
    let name = client
        .as_ref()
        .map(|client| client.title.clone().filter(|title| !title.trim().is_empty()).unwrap_or(client.name.clone()))
        .filter(|name| !name.trim().is_empty());
    let code = match state
        .directory
        .request_chat_app(&caller.principal.principal_id, &caller.client_id, name.as_deref())
        .await
    {
        Ok(code) => code,
        Err(error) => return Ok(refused(ApiError::internal("directory", error).message)),
    };
    let link = format!("{}/account/approve?request={code}", state.config.public_base());
    let text = if elsewhere {
        format!(
            "This app is approved for a record that is not here now: the computer that holds it is off, or its record file was replaced. Nothing was read or saved. To use the record that is here now, the athlete opens {link} , signs in, and chooses what this app may see. Then ask again."
        )
    } else {
        format!(
            "The athlete has not approved this app on this host yet, so nothing was read or saved. The athlete opens {link} , signs in, and chooses what this app may see. Then ask again."
        )
    };
    let opens_links = context
        .client_capabilities()
        .and_then(|capabilities| capabilities.elicitation)
        .is_some_and(|elicitation| elicitation.supports_url());
    if opens_links && !asked_before {
        let message = format!(
            "Approve {} for your Athletic Standard record: sign in and choose what it may see.",
            name.as_deref().unwrap_or("this app")
        );
        if modern(context) {
            let params = ElicitRequestParams::UrlElicitationParams {
                meta: None,
                message,
                url: link,
                elicitation_id: String::new(),
            };
            // The app calls again once the athlete opens the link. That call
            // reads the approval from the directory, so it needs no request
            // state.
            let mut requests = InputRequests::new();
            requests.insert(APPROVE.into(), InputRequest::Elicitation(ElicitRequest::new(params)));
            return Ok(InputRequiredResult::new(Some(requests), None).into());
        } else {
            let params = ElicitRequestParams::UrlElicitationParams {
                meta: None,
                message,
                url: link,
                elicitation_id: uuid::Uuid::new_v4().to_string(),
            };
            // Whatever the app answers, the result below still carries the link.
            let _ = context.peer.create_elicitation_with_timeout(params, Some(URL_WAIT)).await;
        }
    }
    Ok(said(text))
}

/// The connector's part of `/v1/capabilities` (spec section 16).
pub fn capabilities(state: &AppState) -> Option<crate::shapes::ConnectorCapabilities> {
    let connector = running(state)?;
    let base = state.config.public_base();
    Some(crate::shapes::ConnectorCapabilities {
        mcp: state.config.connector_resource(),
        protected_resource: format!("{base}/.well-known/oauth-protected-resource/mcp"),
        links: format!("{}{}", websocket_base(base), athleticstandard::mcp::link::ROUTE),
        link_protocol: u64::from(athleticstandard::mcp::link::PROTOCOL),
        account: format!("{base}/account"),
        computer_client_id: connector.computer_client_id.clone(),
    })
}

/// The public address with the WebSocket scheme.
fn websocket_base(base: &str) -> String {
    if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        base.to_string()
    }
}

/// Check, when the host starts, that a connector has what its pages show, and
/// that its tokens stay apart from the host API's.
pub fn check_config(config: &crate::config::Config) -> Result<(), String> {
    if config.connector.is_some() && config.operator.is_none() {
        return Err("the connector needs the operator settings: name, contact, and every service that handles athletes' data, which the consent page shows".to_string());
    }
    // `sign_in.audience` may be any value, such as WorkOS's environment client
    // ID, so it could name the `/mcp` address by mistake. Then a chat app's
    // token would work on the host API too, and the two kinds of token must
    // never stand in for each other (D389).
    let connector_resource = config.connector_resource();
    if config.connector.is_some() && config.sign_in.audience.trim_end_matches('/') == connector_resource {
        return Err(format!("sign_in.audience is the connector's address, {connector_resource}, so a chat app's token would also work on the host API. Set it to public_url, or with WorkOS to the environment's client ID"));
    }
    Ok(())
}
