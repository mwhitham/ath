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
use athleticstandard::mcp::run::Mode;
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
    /// Which record answered each preview a chat app showed.
    previews: Previews,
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
            previews: Previews::new(),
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
    // A chat app that still holds a token never brings back a deleted account.
    let principal = match state
        .directory
        .principal_unless_deleted(&verified.issuer, &verified.subject, verified.name.as_deref())
        .await
    {
        Ok(Some(principal)) => principal,
        Ok(None) => return crate::api::account_deleted(&state).into_response(),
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

// ---- Previews ------------------------------------------------------------------------------

/// How long a preview is remembered, as `ath mcp serve` remembers one (spec
/// section 12.4).
const PREVIEW_KEPT: Duration = Duration::from_secs(60 * 60);

/// The most previews remembered for one person. An older one is forgotten
/// first.
const PREVIEWS_PER_PERSON: usize = 100;

/// Which record answered each preview a chat app showed, so that the save of
/// the same call reaches the same record (D404). Each call
/// picks its record again, and with two records approved for one app, a
/// preview and its save could reach different ones.
///
/// The host keeps no inputs and no plan here. An entry holds a digest of the
/// call, the record's database ID, the home that answered, and for `log`,
/// `grade`, or `apply` a digest of the plan. The digests use a key made when the host
/// starts, so they match nothing outside this run of the host.
pub struct Previews {
    key: String,
    shown: std::sync::Mutex<Vec<Shown>>,
}

/// One preview a chat app showed.
#[derive(Debug, Clone)]
struct Shown {
    principal_id: String,
    call: String,
    database_id: String,
    home: Answered,
    /// For `log`, `grade`, or `apply`, the plan the athlete saw, as a digest.
    plan: Option<String>,
    at: Instant,
}

/// The home that answered a call: the copy on this host, or one link of a
/// computer. Each link keeps its own previews, so a computer that links again,
/// or another computer with the same record, is another home
/// (D404).
#[derive(Debug, Clone)]
enum Answered {
    Copy,
    /// The link stays allocated while this is kept, so no later link can be
    /// taken for it.
    Computer(std::sync::Weak<links::Link>),
}

impl Answered {
    fn of(home: &Home) -> Answered {
        match home {
            Home::Computer(home) => Answered::Computer(Arc::downgrade(&home.link)),
            Home::Copy(_) => Answered::Copy,
        }
    }

    fn on_copy(&self) -> bool {
        matches!(self, Answered::Copy)
    }

    /// True when both calls reached the same home, so it holds the preview.
    fn same(&self, other: &Answered) -> bool {
        match (self, other) {
            (Answered::Copy, Answered::Copy) => true,
            (Answered::Computer(one), Answered::Computer(other)) => std::sync::Weak::ptr_eq(one, other),
            _ => false,
        }
    }
}

impl Previews {
    fn new() -> Previews {
        Previews { key: crate::directory::new_code(), shown: std::sync::Mutex::new(Vec::new()) }
    }

    fn digest(key: &str, parts: &[&[u8]]) -> String {
        use sha2::{Digest, Sha256};
        let mut digest = Sha256::new();
        digest.update(key.as_bytes());
        for part in parts {
            digest.update([0]);
            digest.update(part);
        }
        crate::directory::hex(&digest.finalize())
    }

    /// The call a preview stands for: the person, the app, the tool, its
    /// inputs in any order, and the files the chat sent, by their names and
    /// bytes. The record is left out.
    fn call_key(&self, principal_id: &str, client_id: &str, call: &ToolCall) -> String {
        use sha2::{Digest, Sha256};
        let inputs = crate::api::canonical_body(
            athleticstandard::json::to_string(&Value::Object(call.inputs.clone())).as_bytes(),
        );
        let files: Vec<String> = call
            .files
            .iter()
            .map(|file| format!("{}:{}", file.name, crate::directory::hex(&Sha256::digest(file.data.as_bytes()))))
            .collect();
        let files = files.join("\n");
        let parts: [&[u8]; 5] =
            [principal_id.as_bytes(), client_id.as_bytes(), call.tool.as_bytes(), &inputs, files.as_bytes()];
        Previews::digest(&self.key, &parts)
    }

    fn kept<T>(&self, work: impl FnOnce(&mut Vec<Shown>) -> T) -> T {
        let mut shown = self.shown.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        shown.retain(|entry| entry.at.elapsed() < PREVIEW_KEPT);
        work(&mut shown)
    }

    fn shown(&self, principal_id: &str, call: &str) -> Option<Shown> {
        self.kept(|shown| shown.iter().find(|entry| entry.principal_id == principal_id && entry.call == call).cloned())
    }

    fn remember(&self, entry: Shown) {
        self.kept(|shown| {
            shown.retain(|kept| !(kept.principal_id == entry.principal_id && kept.call == entry.call));
            let theirs = shown.iter().filter(|kept| kept.principal_id == entry.principal_id).count();
            if theirs >= PREVIEWS_PER_PERSON {
                if let Some(oldest) = shown.iter().position(|kept| kept.principal_id == entry.principal_id) {
                    shown.remove(oldest);
                }
            }
            shown.push(entry);
        });
    }

    fn forget(&self, principal_id: &str, call: &str) {
        self.kept(|shown| shown.retain(|entry| !(entry.principal_id == principal_id && entry.call == call)));
    }

    /// The plan a `log`, `grade`, or `apply` preview showed, as the digest an entry keeps.
    fn plan(&self, preview: &Value) -> String {
        Previews::digest(&self.key, &[athleticstandard::mcp::local::plan_of(preview).as_bytes()])
    }
}

/// The plan a `log`, `grade`, or `apply` preview of the same record showed. A
/// save of any of them plans again, and saves only when that plan is the one the
/// athlete saw (spec section 12.4, D404). The host checks this when
/// the save reaches another home than its preview, and on the copy always,
/// because the copy's own memory of previews is shared by every person on
/// this host.
#[derive(Debug, Clone)]
pub struct ShownPlan {
    key: String,
    digest: String,
    /// The preview ran on the copy on this host, not on a computer.
    shown_on_copy: bool,
    /// The save reaches the copy on this host, not a computer.
    here_on_copy: bool,
}

impl ShownPlan {
    /// True when `preview`, a plan as the app may see it, is the plan shown.
    pub fn matches(&self, preview: &Value) -> bool {
        Previews::digest(&self.key, &[athleticstandard::mcp::local::plan_of(preview).as_bytes()]) == self.digest
    }

    /// The refusal when the plan here differs from the one shown.
    pub fn refusal(&self, tool: &str) -> String {
        let again = "Nothing was saved. Call preview again and show the athlete the new result before saving.";
        match (self.shown_on_copy, self.here_on_copy) {
            (true, true) => {
                format!("The record changed after the preview, so {tool} would now save something else. {again}")
            }
            (false, false) => format!(
                "The preview of {tool} ran on an earlier link of a computer with this record, and the computer linked now would save something else. {again}"
            ),
            (shown_on_copy, _) => {
                let (shown_on, here) = if shown_on_copy {
                    ("the copy on this host", "the athlete's computer")
                } else {
                    ("the athlete's computer", "the copy on this host")
                };
                format!(
                    "The preview of {tool} ran on {shown_on}, and {here}, which answers now, would save something else. The two can differ until the next `ath host sync`. {again}"
                )
            }
        }
    }
}

/// The refusal when a save would reach another record than its preview did.
fn previewed_elsewhere(tool: &str, previewed: &str, here: &str) -> String {
    format!(
        "The preview of {tool} ran on the record with database ID {previewed}, and this save would reach the record with database ID {here}, so nothing was saved. Call preview again and show the athlete the new result before saving."
    )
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

    fn state(&self) -> &Shared {
        match self {
            Home::Computer(home) => &home.state,
            Home::Copy(copy) => &copy.state,
        }
    }

    /// The database ID of the record this home holds, which the approval names.
    fn database_id(&self) -> &str {
        match self {
            Home::Computer(home) => &home.database_id,
            Home::Copy(copy) => &copy.database_id,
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
    /// The person and the app, for the previews the host remembers.
    principal_id: String,
    client_id: String,
    /// The app called the `preview` tool, so the preview this call runs is the
    /// one the app shows. A form's own preview, as before an erase, is not.
    previewing: bool,
}

impl Answering {
    fn answered(&self) {
        self.ran.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Run one call on the linked computer, in its turn.
    async fn on_computer(&self, home: &ComputerHome, call: ToolCall, access: Access) -> Result<Executed, String> {
        let turn = home.link.take_turn().await?;
        // The athlete may have withdrawn or changed the approval while the
        // call waited its turn behind a slow one.
        let approved = still_approved(&home.state, &home.principal_id, &home.client_id, &home.database_id, &access);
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

    /// `executed` is what the home answered; `repeat` is true for a save that
    /// repeats an earlier one. Only a save that ran and saved is a change.
    fn touched(&self, call: &ToolCall, executed: Option<&Executed>, repeat: bool) {
        let saved = executed.is_some_and(|executed| executed.ran.status == 0);
        let changed = call.mode == Mode::Save && saved && !repeat;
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
    /// A repeat of an erase on the copy gets the first result, which the
    /// directory keeps, before any preview or form (D389).
    async fn repeated(&self, call: &ToolCall) -> Result<Option<Executed>, String> {
        let Home::Copy(copy) = &self.home else { return Ok(None) };
        let Some((executed, note)) = copy.repeated(call).await? else { return Ok(None) };
        self.answered();
        self.touched(call, Some(&executed), true);
        *self.note.lock().expect("the note") = note;
        Ok(Some(executed))
    }

    /// A tool that does not run on the copy on this host is refused as such,
    /// before any access check, because no access can use it there
    /// (D428).
    fn refused_here(&self, tool: &athleticstandard::mcp::catalog::ToolSpec) -> Option<String> {
        match &self.home {
            Home::Copy(_) => (!copy::runs_on_copy(tool)).then(|| copy::refusal(tool)),
            Home::Computer(_) => None,
        }
    }

    /// No terminal reaches the copy on this host, so an app without forms is
    /// told what works there instead of a command (D427).
    fn without_forms(&self, tool: &athleticstandard::mcp::catalog::ToolSpec) -> Option<String> {
        match &self.home {
            Home::Copy(_) => copy::without_forms(tool),
            Home::Computer(_) => None,
        }
    }

    async fn execute(&self, mut call: ToolCall, access: Access) -> Result<Executed, String> {
        let tool = call.spec()?;
        let state = self.home.state();
        // Photos sent in the chat: the host downloads them, and the home gets
        // their bytes (spec section 12.7).
        if athleticstandard::mcp::files::attaches(tool) {
            let offered = athleticstandard::mcp::files::take_photos(&mut call.inputs)?;
            if !offered.is_empty() {
                let test_server =
                    state.config.connector.as_ref().and_then(|connector| connector.test_photo_server.clone());
                call.files = tokio::task::spawn_blocking(move || photos::download(&offered, test_server.as_deref()))
                    .await
                    .map_err(|_| "the host could not download a photo, so nothing was saved".to_string())??;
            }
        }
        // A save reaches only the record its preview ran on. It may land on
        // another home of that record: the copy on this host, or a computer on
        // another link. Then a `log`, `grade`, or `apply` save is compared with the plan
        // shown (D404). A save with no preview remembered takes
        // the record that answers now.
        let previews = &state.connector.previews;
        let saving = tool.kind == athleticstandard::mcp::catalog::Kind::Save;
        let key = saving.then(|| previews.call_key(&self.principal_id, &self.client_id, &call));
        let here = Answered::of(&self.home);
        // The preview a form makes before an erase is part of the save, so it
        // is refused too, before the athlete is asked to type an ID.
        let part_of_save = call.mode == Mode::Save || (call.mode == Mode::Preview && !self.previewing);
        let mut compare = None;
        if part_of_save {
            if let Some(shown) = key.as_deref().and_then(|key| previews.shown(&self.principal_id, key)) {
                if shown.database_id != self.home.database_id() {
                    return Err(previewed_elsewhere(&call.tool, &shown.database_id, self.home.database_id()));
                }
                // The link a preview ran on checks its own save. The copy's
                // memory holds every person's previews on this host, and only
                // so many, so a save on the copy is compared here too.
                if call.mode == Mode::Save && (!shown.home.same(&here) || here.on_copy()) {
                    compare = shown.plan.map(|digest| ShownPlan {
                        key: previews.key.clone(),
                        digest,
                        shown_on_copy: shown.home.on_copy(),
                        here_on_copy: here.on_copy(),
                    });
                }
            }
        }
        let mode = call.mode;
        let executed = match &self.home {
            Home::Computer(home) => {
                if let Some(shown) = &compare {
                    // The computer plans the entry first, and the save is sent
                    // only when that plan is the one shown on the other home.
                    // The computer then checks its own save against that plan.
                    let planned =
                        self.on_computer(home, ToolCall { mode: Mode::Preview, ..call.clone() }, access.clone());
                    let planned = planned.await?;
                    let same =
                        planned.ran.status == 0 && planned.value.as_ref().is_some_and(|plan| shown.matches(plan));
                    if !same {
                        return Err(shown.refusal(&call.tool));
                    }
                }
                self.on_computer(home, call, access).await?
            }
            Home::Copy(copy) => {
                let asked = call.clone();
                let (executed, note) = copy.execute(call, access, compare).await?;
                self.answered();
                // A repeat's result says so. A note can also say that an
                // erasure left a file, which is still a change.
                let repeat = executed.value.as_ref().is_some_and(|value| value.get("repeat").is_some());
                self.touched(&asked, Some(&executed), repeat);
                *self.note.lock().expect("the note") = note;
                executed
            }
        };
        if let (Some(key), 0) = (key, executed.ran.status) {
            match mode {
                Mode::Preview if self.previewing => previews.remember(Shown {
                    principal_id: self.principal_id.clone(),
                    call: key,
                    database_id: self.home.database_id().to_string(),
                    home: here,
                    plan: athleticstandard::mcp::local::remembers_preview(tool)
                        .then_some(executed.value.as_ref())
                        .flatten()
                        .map(|plan| previews.plan(plan)),
                    at: Instant::now(),
                }),
                Mode::Save => previews.forget(&self.principal_id, &key),
                _ => {}
            }
        }
        Ok(executed)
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
                principal_id: caller.principal.principal_id.clone(),
                client_id: caller.client_id.clone(),
                previewing: request.name == athleticstandard::mcp::handler::PREVIEW,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A call as a backend gets it, read from JSON so that a field added to
    /// `ToolCall` later takes its default.
    fn call(tool: &str, inputs: Value) -> ToolCall {
        serde_json::from_value(serde_json::json!({
            "tool": tool, "inputs": inputs, "mode": "save",
            "confirmation": null, "agent": "probe-chat", "agent_version": null,
        }))
        .unwrap()
    }

    /// Remember a preview of `call` on the first record, and return it.
    fn shown(previews: &Previews, principal_id: &str, call: &str) -> Shown {
        let entry = Shown {
            principal_id: principal_id.into(),
            call: call.into(),
            database_id: "database-1".into(),
            home: Answered::Copy,
            plan: None,
            at: Instant::now(),
        };
        previews.remember(entry.clone());
        entry
    }

    #[test]
    fn a_preview_is_found_by_the_person_the_app_the_tool_and_the_inputs_in_any_order() {
        let previews = Previews::new();
        let one = call("log", serde_json::json!({ "entry": "sore quads 4/5", "at": "2026-12-26T08:00:00.000Z" }));
        let reordered = call("log", serde_json::json!({ "at": "2026-12-26T08:00:00.000Z", "entry": "sore quads 4/5" }));
        let key = previews.call_key("person-1", "chat-app", &one);
        assert_eq!(key, previews.call_key("person-1", "chat-app", &reordered));
        let other_entry = call("log", serde_json::json!({ "entry": "sore quads 3/5" }));
        assert_ne!(key, previews.call_key("person-1", "chat-app", &other_entry));
        assert_ne!(key, previews.call_key("person-2", "chat-app", &one));
        assert_ne!(key, previews.call_key("person-1", "other-app", &one));
        assert_ne!(key, previews.call_key("person-1", "chat-app", &call("correct", Value::Object(one.inputs.clone()))));
        let mut with_photo = one.clone();
        with_photo
            .files
            .push(athleticstandard::mcp::handler::CallFile { name: "knee.png".into(), data: "AAAA".into() });
        assert_ne!(key, previews.call_key("person-1", "chat-app", &with_photo));
        // The key names no input, so the host keeps no health data in it.
        assert!(!key.contains("quads") && key.len() == 64, "{key}");
        // Another run of the host makes other keys.
        assert_ne!(key, Previews::new().call_key("person-1", "chat-app", &one));
    }

    #[test]
    fn each_person_keeps_their_newest_previews_and_a_save_forgets_its_own() {
        let previews = Previews::new();
        let other = shown(&previews, "person-2", "theirs");
        for index in 0..=PREVIEWS_PER_PERSON {
            shown(&previews, "person-1", &format!("call-{index}"));
        }
        assert!(previews.shown("person-1", "call-0").is_none(), "the oldest is forgotten first");
        assert!(previews.shown("person-1", "call-1").is_some());
        assert!(previews.shown("person-1", &format!("call-{PREVIEWS_PER_PERSON}")).is_some());
        assert_eq!(previews.shown("person-2", "theirs").map(|kept| kept.database_id), Some(other.database_id));
        assert!(previews.shown("person-2", "call-1").is_none(), "one person never finds another's preview");
        previews.forget("person-1", "call-1");
        assert!(previews.shown("person-1", "call-1").is_none());
        assert!(previews.shown("person-1", "call-2").is_some());
        // A new preview of the same call replaces the old one.
        let mut moved = shown(&previews, "person-1", "call-2");
        moved.database_id = "database-2".into();
        previews.remember(moved);
        assert_eq!(previews.shown("person-1", "call-2").map(|kept| kept.database_id).as_deref(), Some("database-2"));
    }

    #[test]
    fn a_shown_plan_matches_the_same_plan_with_new_ids_and_entry_time() {
        let previews = Previews::new();
        let plan = |id: &str, at: &str, rating: u64| {
            serde_json::json!({
                "file": "/somewhere/athlete.ath.sqlite", "interpretation": "athlete report",
                "records": [{ "record_id": id, "record_type": "athlete_report", "created_at": at,
                    "data": { "report_type": "soreness", "reported_at": at, "rating": rating } }],
                "write_confirmed": false,
            })
        };
        let first = plan("01a2c523-3c2e-7363-9430-6de5c4c4a940", "2026-12-26T08:00:00.000Z", 4);
        let shown = |shown_on_copy: bool, here_on_copy: bool| ShownPlan {
            key: previews.key.clone(),
            digest: previews.plan(&first),
            shown_on_copy,
            here_on_copy,
        };
        let moved = shown(false, true);
        assert!(moved.matches(&plan("01a2c523-3d3c-7199-b92b-053f1e73d0af", "2026-12-26T08:01:00.000Z", 4)));
        assert!(!moved.matches(&plan("01a2c523-3d3c-7199-b92b-053f1e73d0af", "2026-12-26T08:01:00.000Z", 3)));
        // Each refusal says where the preview ran and what answers now.
        assert!(moved.refusal("log").contains("ran on the athlete's computer, and the copy on this host"));
        assert!(shown(true, false).refusal("log").contains("ran on the copy on this host, and the athlete's computer"));
        assert!(shown(false, false).refusal("log").contains("an earlier link of a computer with this record"));
        assert!(shown(true, true).refusal("log").starts_with("The record changed after the preview"));
        for (shown_on_copy, here_on_copy) in [(false, true), (true, false), (false, false), (true, true)] {
            let said = shown(shown_on_copy, here_on_copy).refusal("log");
            assert!(said.contains("Nothing was saved. Call preview again"), "{said}");
        }
    }

    #[test]
    fn the_copy_is_one_home_and_a_computer_is_not_the_copy() {
        assert!(Answered::Copy.same(&Answered::Copy));
        let gone = Answered::Computer(std::sync::Weak::new());
        assert!(!gone.same(&Answered::Copy) && !Answered::Copy.same(&gone));
        assert!(Answered::Copy.on_copy() && !gone.on_copy());
    }
}
