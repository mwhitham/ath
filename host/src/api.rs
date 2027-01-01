//! Version 1 of the host API (spec section 6.5, D266).
//!
//! Every request carries an OAuth access token. The host checks the token, then the
//! caller's relation to the athlete: owner through a main app or a limited app, coach
//! with a grant through this app, service with a service grant, guardian, or nothing
//! (D339, D343, D344, D346). A caller with no relation gets `not_found`, the same as
//! for a record that does not exist. Everything a recipient reads goes through the
//! core filter (D340). Every write carries an `Idempotency-Key`; a repeated request
//! with the same body returns the original result (D261).

use std::path::PathBuf;
use std::sync::Arc;

use athleticstandard::json;
use athleticstandard::model::{BecameKnownAtBasis, ErasureReasonCode, RecordActor, RecordData, RecordType};
use athleticstandard::package::{
    apply_with_attachments, erase_record, export_package, preview_erasure, ErasurePreview, ErasureResult,
    ExportOptions, PreparedAttachment,
};
use athleticstandard::store::hosting::WriteReceipt;
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::write::StaleStyle;
use athleticstandard::store::{Changes, Correction, Deletion, ExtensionsUpdate, NewRecord, Store};
use axum::body::Bytes;
use axum::extract::Request;
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json as j, Value};
use sha2::{Digest, Sha256};

use crate::auth::Verifier;
use crate::config::Config;
use athleticstandard::access::{
    self as access_rules, AccessDescription, AccessOperation, CategoryPermission, Filter, RecipientKind, RecordLookup,
};

use crate::directory::{
    converted, hex, now, AppConnection, AppStanding, Athlete, Directory, Disconnection, Grant, Guardian, Permission,
    Principal,
};
use crate::error::{ApiError, ApiResult};
use crate::shapes::{self, AppView, GrantView, WriteResult};
use crate::storage::Storage;

pub struct AppState {
    pub config: Config,
    pub directory: Directory,
    pub storage: Storage,
    pub verifier: Verifier,
    /// The key that makes receipt digests (D261). It never leaves the host.
    pub receipt_key: String,
    /// The hosted connector's sessions and computer links (spec section 15).
    pub connector: crate::connector::Connector,
    /// This minute's requests and bytes, per person and per address.
    pub limiter: crate::limits::Limiter,
}

pub type Shared = Arc<AppState>;

pub fn router(state: Shared) -> Router {
    let body_limit = state.config.limits.body_bytes;
    let mut router = Router::new();
    for route in crate::operations::routes() {
        router = router.route(route.operation.path, route.handler);
    }
    router
        .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "not_found", "There is no such route") })
        .layer(axum::middleware::from_fn_with_state(state.clone(), idempotent))
        .layer(axum::middleware::from_fn_with_state(state.clone(), sign_in_challenge))
        .layer(axum::extract::DefaultBodyLimit::max(body_limit))
        .layer(axum::middleware::from_fn_with_state(state.clone(), crate::limits::per_address))
        .with_state(state)
}

/// A 401 names where to find the sign-in server (RFC 9728 section 5.1).
async fn sign_in_challenge(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let mut response = json_errors(next.run(request).await).await;
    // The connector's own 401 names the connector's metadata.
    if response.status() == StatusCode::UNAUTHORIZED && !response.headers().contains_key(header::WWW_AUTHENTICATE) {
        let value = format!(
            "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource\"",
            state.config.public_url.trim_end_matches('/')
        );
        if let Ok(value) = HeaderValue::from_str(&value) {
            response.headers_mut().insert(header::WWW_AUTHENTICATE, value);
        }
    }
    response
}

/// Every error answer is JSON with a stable code, including the ones the web
/// framework makes itself, such as a malformed query or a body that is too large.
async fn json_errors(response: Response) -> Response {
    let status = response.status();
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        // The host's pages answer a person in a browser with a page.
        .is_some_and(|value| value.starts_with("application/json") || value.starts_with("text/html"));
    if !(status.is_client_error() || status.is_server_error()) || is_json {
        return response;
    }
    let headers = response.headers().clone();
    let message = match axum::body::to_bytes(response.into_body(), 64 * 1024).await {
        Ok(bytes) if !bytes.is_empty() => String::from_utf8_lossy(&bytes).into_owned(),
        _ => status.canonical_reason().unwrap_or("error").to_string(),
    };
    let code = match status {
        StatusCode::PAYLOAD_TOO_LARGE => "limit_reached",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::UNAUTHORIZED => "sign_in_required",
        StatusCode::METHOD_NOT_ALLOWED | StatusCode::UNSUPPORTED_MEDIA_TYPE => "invalid",
        status if status.is_server_error() => "internal",
        _ => "invalid",
    };
    let mut answer = ApiError::new(status, code, message).into_response();
    // Headers such as `Allow` and `Mcp-Session-Id` stay with the answer.
    for (name, value) in headers.iter() {
        if name != header::CONTENT_TYPE && name != header::CONTENT_LENGTH {
            answer.headers_mut().insert(name.clone(), value.clone());
        }
    }
    answer
}

/// Requests with an `Idempotency-Key` that change the host: a repeat with the same body
/// gets the first answer; the same key with another body is a conflict (D261). Record
/// writes also keep a receipt in the record. Grant offers and move steps are left out:
/// their answers carry one-time codes that are stored only as hashes.
async fn idempotent(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let changes = method == Method::POST || method == Method::PUT || method == Method::DELETE;
    let excluded = not_remembered(&path);
    let key = request
        .headers()
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|key| !key.is_empty() && key.len() <= 200)
        .map(str::to_string);
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(bearer_token)
        .map(|token| token.trim().to_string());
    let (Some(key), Some(token), true, false) = (key, token, changes, excluded) else {
        return next.run(request).await;
    };
    let Ok(verified) = state.verifier.verify(&token, state.config.host_resource()).await else {
        return next.run(request).await;
    };
    // A person whose account was deleted is not made again here; the route
    // refuses them.
    let Ok(Some(principal)) =
        state.directory.principal_unless_deleted(&verified.issuer, &verified.subject, verified.name.as_deref()).await
    else {
        return next.run(request).await;
    };
    let (parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, state.config.limits.body_bytes).await {
        Ok(bytes) => bytes,
        Err(_) => return ApiError::limit("The request body is too large").into_response(),
    };
    let operation = format!("{method} {path}");
    let mut digest = Sha256::new();
    digest.update(state.receipt_key.as_bytes());
    digest.update([0]);
    digest.update(operation.as_bytes());
    digest.update([0]);
    digest.update(canonical_body(&bytes));
    let digest = hex(&digest.finalize());
    match state.directory.find_request(&principal.principal_id, &verified.client_id, &key).await {
        Ok(Some((stored_operation, stored_digest, result))) => {
            if stored_operation != operation || stored_digest != digest {
                return ApiError::request_conflict().into_response();
            }
            let stored: Value = serde_json::from_str(&result).unwrap_or(Value::Null);
            let status = stored["status"]
                .as_u64()
                .and_then(|code| StatusCode::from_u16(code as u16).ok())
                .unwrap_or(StatusCode::OK);
            return (status, Json(stored["body"].clone())).into_response();
        }
        Ok(None) => {}
        Err(error) => return ApiError::internal("directory", error).into_response(),
    }
    let response = next.run(Request::from_parts(parts, axum::body::Body::from(bytes))).await;
    if !response.status().is_success() {
        return response;
    }
    let (parts, body) = response.into_parts();
    let Ok(body) = axum::body::to_bytes(body, usize::MAX).await else {
        return ApiError::internal("reading a response", "unreadable").into_response();
    };
    if let Ok(json) = serde_json::from_slice::<Value>(&body) {
        let stored = j!({ "status": parts.status.as_u16(), "body": json }).to_string();
        if let Err(error) = state
            .directory
            .store_request(&principal.principal_id, &verified.client_id, &key, &operation, &digest, &stored)
            .await
        {
            crate::error::log("storing a request result", error);
        }
    }
    Response::from_parts(parts, axum::body::Body::from(body))
}

/// Writes whose answers carry one-time codes, so a repeat is not answered from memory:
/// grant offers and move steps (`Key::NotRemembered` in the operation table).
fn not_remembered(path: &str) -> bool {
    path.starts_with("/v1/transfers/")
        || path.contains("/move/")
        || path.ends_with("/grant-offers")
        || path.ends_with("/guardian-invitations")
}

// ---- The caller -------------------------------------------------------------

/// A signed-in caller: the person or service, and the app the token was issued to.
pub struct Caller {
    pub principal: Principal,
    pub client_id: String,
    /// True when the token was issued to a client the host names as a service
    /// (D344). A service is never an owner, a coach, or a guardian.
    pub service: bool,
}

impl FromRequestParts<Shared> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Shared) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(bearer_token)
            .ok_or_else(|| ApiError::sign_in_required("Sign in and send the access token as a Bearer token"))?;
        let verified = state.verifier.verify(token.trim(), state.config.host_resource()).await?;
        // An app that still holds a token never brings back a deleted account.
        let principal = state
            .directory
            .principal_unless_deleted(&verified.issuer, &verified.subject, verified.name.as_deref())
            .await
            .map_err(|error| ApiError::internal("directory", error))?
            .ok_or_else(|| account_deleted(state))?;
        state.limiter.person(&state.config.limits, &principal.principal_id, &parts.headers)?;
        Ok(Caller { principal, client_id: verified.client_id, service: verified.service })
    }
}

/// The refusal for a person whose account was deleted on this host, on the
/// host API and on `/mcp`. Only a sign-in on the host's own pages makes the
/// person again, so the refusal names the account page. A host that serves no
/// pages now has no such sign-in, so the person asks its operator
/// (D414).
pub(crate) fn account_deleted(state: &AppState) -> ApiError {
    let message = if state.config.connector.is_some() {
        format!(
            "Your account on this host was deleted. To use this host again, sign in on your account page first: {}/account",
            state.config.public_base()
        )
    } else {
        "Your account on this host was deleted. This host has no account page now, so ask its operator how to use it again"
            .to_string()
    };
    ApiError::permission_denied(message)
}

/// How the caller relates to one athlete's record.
pub(crate) enum Relation {
    /// The owner, through a main app: the whole record (D343).
    Owner(Athlete),
    /// The owner, through an app that reads only what was approved (D343).
    OwnerApp(Athlete, AppConnection),
    /// A coach with an active grant through this app.
    Coach(Athlete, Grant),
    /// A service with an active service grant (D344).
    Service(Athlete, Grant),
    /// A guardian who has control of who can see the record (D346).
    Guardian(Athlete, Guardian),
}

impl Relation {
    pub(crate) fn athlete(&self) -> &Athlete {
        match self {
            Relation::Owner(athlete)
            | Relation::OwnerApp(athlete, _)
            | Relation::Coach(athlete, _)
            | Relation::Service(athlete, _)
            | Relation::Guardian(athlete, _) => athlete,
        }
    }

    /// The caller's role, as `GET /v1/athletes/{id}` reports it.
    pub(crate) fn role(&self) -> &'static str {
        match self {
            Relation::Owner(_) => "owner",
            Relation::OwnerApp(..) => "app",
            Relation::Coach(..) => "coach",
            Relation::Service(..) => "service",
            Relation::Guardian(..) => "guardian",
        }
    }

    /// What the caller may see and do, for the core filter (D340). A guardian
    /// manages access and reads no records.
    pub(crate) fn description(&self, caller: &Caller) -> AccessDescription {
        match self {
            Relation::Owner(_) => AccessDescription::full(),
            Relation::OwnerApp(_, app) => app.description(),
            Relation::Coach(_, grant) => grant.description(Some(&caller.principal.coach_id)),
            Relation::Service(_, grant) => grant.description(None),
            // A guardian manages who can see the record until control passes.
            Relation::Guardian(_, guardian) => AccessDescription {
                recipient_kind: RecipientKind::Person,
                permissions: Vec::new(),
                ends_at: Some(format!("{}T00:00:00.000Z", guardian.control_passes_on)),
                full: None,
                author_id: None,
            },
        }
    }
}

pub(crate) async fn relation(state: &AppState, caller: &Caller, resource_id: &str) -> ApiResult<Relation> {
    let athlete = state
        .directory
        .athlete(resource_id)
        .await
        .map_err(|error| ApiError::internal("directory", error))?
        .filter(|athlete| athlete.state != "retired")
        .ok_or_else(ApiError::not_found)?;
    let grant = state
        .directory
        .active_grant(resource_id, &caller.principal.principal_id, &caller.client_id)
        .await
        .map_err(|error| ApiError::internal("directory", error))?;
    if caller.service {
        return match grant {
            Some(grant) if grant.recipient_kind == RecipientKind::Service => Ok(Relation::Service(athlete, grant)),
            _ => Err(ApiError::not_found()),
        };
    }
    if athlete.owner_principal_id == caller.principal.principal_id {
        return match owner_app(state, caller, resource_id).await? {
            AppStanding::Main(_) => Ok(Relation::Owner(athlete)),
            AppStanding::Limited(app) => Ok(Relation::OwnerApp(athlete, app)),
            AppStanding::Disconnected => Err(ApiError::app_disconnected()),
        };
    }
    if let Some(grant) = grant.filter(|grant| grant.recipient_kind == RecipientKind::Person) {
        return Ok(Relation::Coach(athlete, grant));
    }
    let today = &now()[..10];
    let guardian = state
        .directory
        .guardians(resource_id)
        .await
        .map_err(|error| ApiError::internal("directory", error))?
        .into_iter()
        .find(|guardian| guardian.guardian_principal_id == caller.principal.principal_id && guardian.in_control(today));
    match guardian {
        Some(guardian) => Ok(Relation::Guardian(athlete, guardian)),
        None => Err(ApiError::not_found()),
    }
}

/// How the owner's app stands with this record (D270, D343). An app joins the
/// record's list on its first use, unless the athlete approved it ahead. Its first
/// use marks it as used.
pub(crate) async fn owner_app(state: &AppState, caller: &Caller, resource_id: &str) -> ApiResult<AppStanding> {
    state
        .directory
        .app_standing(resource_id, &caller.client_id)
        .await
        .map_err(|error| ApiError::internal("directory", error))
}

/// The owner's record and the access epoch, read between two owner checks. A write
/// guarded by this epoch fails if the app is disconnected while the write waits, as a
/// coach write does after a revocation (D262, D270).
async fn owner_write(state: &AppState, caller: &Caller, resource_id: &str) -> ApiResult<(Athlete, u64)> {
    owner(state, caller, resource_id).await?;
    let epoch = state.storage.access_epoch(resource_id).await.map_err(hide_missing)?;
    let athlete = owner(state, caller, resource_id).await?;
    Ok((athlete, epoch))
}

/// The library operations that run their own transaction check the guard themselves
/// in directory mode. In remote mode `epoch` is `None` and the server commit checks it.
fn same_epoch(store: &Store, epoch: Option<u64>) -> athleticstandard::Result<()> {
    match epoch {
        Some(expected) if store.current_access_epoch()? != expected => Err(athleticstandard::Error::stale(
            "Access to this record changed while the request was waiting; try again",
        )),
        _ => Ok(()),
    }
}

/// The owner, through a main app (D343).
pub(crate) async fn owner(state: &AppState, caller: &Caller, resource_id: &str) -> ApiResult<Athlete> {
    match relation(state, caller, resource_id).await? {
        Relation::Owner(athlete) => Ok(athlete),
        Relation::OwnerApp(..) => Err(ApiError::app_limited()),
        _ => Err(ApiError::permission_denied("Only the athlete can do this")),
    }
}

/// Who may change who can see the record: the guardian while they have control,
/// otherwise the owner through a main app (D346). Returns the record and the
/// principal making the change. Guardianships whose day has come end first, and
/// the owner is told what the guardian set up.
pub(crate) async fn controller(state: &AppState, caller: &Caller, resource_id: &str) -> ApiResult<(Athlete, String)> {
    crate::access_routes::pass_control(state, resource_id).await?;
    match relation(state, caller, resource_id).await? {
        Relation::Guardian(athlete, _) => Ok((athlete, caller.principal.principal_id.clone())),
        Relation::Owner(athlete) => {
            let today = &now()[..10];
            let guarded = state
                .directory
                .guardians(resource_id)
                .await
                .map_err(|error| ApiError::internal("directory", error))?
                .into_iter()
                .find(|guardian| guardian.in_control(today));
            match guarded {
                Some(guardian) => Err(ApiError::guardian_control(&guardian.control_passes_on)),
                None => Ok((athlete, caller.principal.principal_id.clone())),
            }
        }
        Relation::OwnerApp(..) => Err(ApiError::app_limited()),
        _ => Err(ApiError::permission_denied("Only the athlete or their guardian can do this")),
    }
}

/// Who may read the record's sharing settings: the owner through a main app, or a
/// guardian with control.
pub(crate) async fn controller_reads(state: &AppState, caller: &Caller, resource_id: &str) -> ApiResult<Athlete> {
    crate::access_routes::pass_control(state, resource_id).await?;
    match relation(state, caller, resource_id).await? {
        Relation::Owner(athlete) | Relation::Guardian(athlete, _) => Ok(athlete),
        Relation::OwnerApp(..) => Err(ApiError::app_limited()),
        _ => Err(ApiError::permission_denied("Only the athlete or their guardian can do this")),
    }
}

/// A coach's grant, with the access epoch read before the grant check (D262): a
/// write committed after a revocation then fails.
async fn coach_grant(state: &AppState, caller: &Caller, resource_id: &str) -> ApiResult<(Grant, u64)> {
    // The athlete must exist and be shared with this caller before storage is touched,
    // so an unknown ID and an unshared one look the same.
    relation(state, caller, resource_id).await?;
    // Read the epoch before the grant check that decides (D262).
    let epoch = state.storage.access_epoch(resource_id).await.map_err(hide_missing)?;
    match relation(state, caller, resource_id).await? {
        Relation::Coach(_, grant) => Ok((grant, epoch)),
        Relation::Owner(_) | Relation::OwnerApp(..) => {
            Err(ApiError::permission_denied("Use the owner operations for your own record"))
        }
        _ => Err(ApiError::permission_denied("Your access to this athlete does not include this")),
    }
}

fn hide_missing(error: ApiError) -> ApiError {
    if error.code == "not_found" {
        ApiError::not_found()
    } else {
        error
    }
}

/// Writes are refused while a record is frozen for a move or staged as an incoming
/// move (D267).
pub(crate) fn not_moving(athlete: &Athlete) -> ApiResult<()> {
    if athlete.state == "frozen" || athlete.state == "staged" {
        return Err(ApiError::moving());
    }
    Ok(())
}

// ---- Receipts ----------------------------------------------------------------

/// The token in an `Authorization` value. The scheme name is not case-sensitive
/// (RFC 9110 section 11.1).
pub(crate) fn bearer_token(value: &str) -> Option<&str> {
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(token.trim()).filter(|token| !token.is_empty())
}

/// A request body in a standard form for comparing retries: JSON with object keys
/// sorted and no spaces. Anything that is not JSON is compared as sent.
pub(crate) fn canonical_body(body: &[u8]) -> Vec<u8> {
    fn sort(value: Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut entries: Vec<(String, Value)> =
                    map.into_iter().map(|(key, value)| (key, sort(value))).collect();
                entries.sort_by(|left, right| left.0.cmp(&right.0));
                let mut sorted = serde_json::Map::new();
                for (key, value) in entries {
                    sorted.insert(key, value);
                }
                Value::Object(sorted)
            }
            Value::Array(items) => Value::Array(items.into_iter().map(sort).collect()),
            other => other,
        }
    }
    match serde_json::from_slice::<Value>(body) {
        Ok(value) => serde_json::to_vec(&sort(value)).unwrap_or_else(|_| body.to_vec()),
        Err(_) => body.to_vec(),
    }
}

pub(crate) fn idempotency_key(headers: &HeaderMap) -> ApiResult<String> {
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|key| !key.is_empty() && key.len() <= 200)
        .ok_or_else(|| ApiError::invalid("Send an Idempotency-Key header of 1 to 200 characters with every write"))?;
    Ok(key.to_string())
}

pub(crate) fn receipt(
    state: &AppState,
    caller: &Caller,
    operation: &str,
    request_id: String,
    body: &[u8],
) -> WriteReceipt {
    let mut digest = Sha256::new();
    digest.update(state.receipt_key.as_bytes());
    digest.update([0]);
    digest.update(operation.as_bytes());
    digest.update([0]);
    digest.update(canonical_body(body));
    WriteReceipt {
        principal_id: caller.principal.principal_id.clone(),
        client_id: caller.client_id.clone(),
        request_id,
        operation: operation.to_string(),
        request_digest: hex(&digest.finalize()),
    }
}

enum Outcome {
    Done(Value),
    Conflict,
}

/// Run one write with a receipt. `build` makes the change; it runs again if the server
/// moved on. A repeated request returns the stored result.
pub(crate) async fn write_with_receipt(
    state: &AppState,
    resource_id: &str,
    guard_epoch: Option<u64>,
    receipt: WriteReceipt,
    attachments: Vec<PathBuf>,
    build: impl Fn(&Store) -> athleticstandard::Result<Changes> + Send + Sync + 'static,
) -> ApiResult<WriteResult> {
    let outcome = state
        .storage
        .write(resource_id, guard_epoch, move |store, epoch| {
            if let Some(found) = store.find_receipt(&receipt.principal_id, &receipt.client_id, &receipt.request_id)? {
                if found.request_digest != receipt.request_digest || found.operation != receipt.operation {
                    return Ok(Outcome::Conflict);
                }
                return Ok(Outcome::Done(found.result));
            }
            let mut changes = build(store)?;
            changes.receipt = Some(receipt.clone());
            changes.expected_access_epoch = epoch;
            let applied = if attachments.is_empty() {
                store.apply(changes)?
            } else {
                let actor = changes.creates.first().map(|create| create.changed_by.clone()).unwrap_or(RecordActor::Athlete);
                let prepared = athleticstandard::package::prepare_attachments(store, &attachments, &actor, &now())?;
                let mut changes = changes;
                let ids: Vec<String> = prepared.iter().map(|attachment| attachment.record_id.clone()).collect();
                link_attachments(&mut changes, &ids)?;
                changes.creates.splice(0..0, prepared.iter().map(PreparedAttachment::new_record));
                apply_with_attachments(store, &prepared, changes)?
            };
            Ok(Outcome::Done(j!({
                "database_revision": applied.database_revision,
                "records": applied.records.iter().map(|record| j!({ "record_id": record.record_id, "revision": record.current_revision })).collect::<Vec<_>>(),
            })))
        })
        .await?;
    match outcome {
        Outcome::Done(value) => {
            serde_json::from_value(value).map_err(|error| ApiError::internal("reading a write result", error))
        }
        Outcome::Conflict => Err(ApiError::request_conflict()),
    }
}

fn link_attachments(changes: &mut Changes, ids: &[String]) -> athleticstandard::Result<()> {
    let create = changes
        .creates
        .first_mut()
        .ok_or_else(|| athleticstandard::Error::refused("attachments need a record to belong to"))?;
    match &mut create.data {
        RecordData::AthleteReport(data) => data.attachment_ids.get_or_insert_with(Vec::new).extend(ids.iter().cloned()),
        RecordData::NutritionEntry(data) => {
            data.attachment_ids.get_or_insert_with(Vec::new).extend(ids.iter().cloned())
        }
        _ => {
            return Err(athleticstandard::Error::refused(
                "attachments belong to an athlete report or a nutrition entry",
            ))
        }
    }
    Ok(())
}

// ---- Helpers --------------------------------------------------------------------

fn to_json(value: &json::Value) -> Value {
    serde_json::from_str(&json::to_string(value)).unwrap_or(Value::Null)
}

fn from_json(value: &Value) -> ApiResult<json::Value> {
    json::parse(&value.to_string())
        .map_err(|error| ApiError::invalid(format!("The request is not valid JSON: {error}")))
}

pub(crate) fn decode(record_type: RecordType, data: &Value) -> ApiResult<RecordData> {
    RecordData::decode(record_type, &from_json(data)?).map_err(|error| ApiError::invalid(error.to_string()))
}

/// A JSON request body, checked against its published shape (D266).
pub(crate) fn body_json<T: athleticstandard::model::Shape + serde::de::DeserializeOwned>(body: &[u8]) -> ApiResult<T> {
    shapes::read(body).map_err(ApiError::invalid)
}

pub(crate) fn coach_author(caller: &Caller, grant: &Grant) -> Value {
    let name = grant
        .coach_label
        .clone()
        .or_else(|| caller.principal.display_name.clone())
        .unwrap_or_else(|| "Coach".to_string());
    j!({ "author_type": "coach", "coach": name, "coach_id": caller.principal.coach_id })
}

pub(crate) fn coach_actor(caller: &Caller, grant: &Grant) -> ApiResult<RecordActor> {
    serde_json::from_value(coach_author(caller, grant)).map_err(|error| ApiError::internal("coach author", error))
}

fn staged_upload(state: &AppState, resource_id: &str, upload_id: &str) -> ApiResult<PathBuf> {
    if upload_id.len() != 32 || !upload_id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ApiError::invalid("An upload ID is 32 hexadecimal characters"));
    }
    let path = state.storage.staging().join("uploads").join(resource_id).join(upload_id);
    if !path.is_file() {
        return Err(ApiError::invalid(format!("There is no upload {upload_id}")));
    }
    Ok(path)
}

// ---- Discovery -------------------------------------------------------------------

/// `GET /.well-known/oauth-protected-resource`: the host API's resource and its
/// sign-in provider. Apps ask the provider for a token for this resource, so the
/// host API takes a token whose audience is exactly this value.
pub(crate) async fn protected_resource(State(state): State<Shared>) -> Json<shapes::ProtectedResource> {
    Json(shapes::ProtectedResource {
        resource: state.config.host_resource().to_string(),
        authorization_servers: vec![state.verifier.issuer().to_string()],
        bearer_methods_supported: vec!["header".to_string()],
        resource_name: "Athletic Standard host".to_string(),
        scopes_supported: None,
    })
}

pub(crate) async fn capabilities(State(state): State<Shared>) -> Json<shapes::Capabilities> {
    Json(shapes::Capabilities {
        api_version: 1,
        athleticstandard_version: athleticstandard::model::package::ATHLETIC_STANDARD_VERSION.to_string(),
        storage: if state.storage.is_remote() { "libsql" } else { "directory" }.to_string(),
        permissions: Permission::ALL.to_vec(),
        operator_disclosure: state.config.operator_disclosure.clone(),
        open_enrollment: state.config.open_enrollment,
        categories: Some(access_rules::Category::ALL.to_vec()),
        guardian_age: Some(u64::from(state.config.guardian_age)),
        connector: crate::connector::capabilities(&state),
    })
}

pub(crate) async fn me(State(state): State<Shared>, caller: Caller) -> ApiResult<Json<shapes::Me>> {
    let owned = state
        .directory
        .athletes_owned_for_app(&caller.principal.principal_id, &caller.client_id)
        .await
        .map_err(|e| ApiError::internal("directory", e))?;
    Ok(Json(shapes::Me {
        principal_id: caller.principal.principal_id.clone(),
        client_id: caller.client_id.clone(),
        coach_id: caller.principal.coach_id.clone(),
        athletes: owned.iter().map(|athlete| athlete.resource_id.clone()).collect(),
    }))
}

// ---- Owner: records -----------------------------------------------------------------

pub(crate) async fn create_athlete(
    State(state): State<Shared>,
    caller: Caller,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<shapes::CreatedAthlete>)> {
    if caller.service {
        return Err(ApiError::permission_denied("A service adds data to records; it never owns one"));
    }
    // A record arriving from another host (`incoming`) accepts only its package and
    // stays hidden until the move activates it (D267).
    let request: shapes::NewAthleteRequest = if body.is_empty() {
        shapes::NewAthleteRequest { display_name: None, invitation: None, incoming: None }
    } else {
        body_json(&body)?
    };
    let invited = match &request.invitation {
        Some(code) => state
            .directory
            .use_athlete_invitation(code, &caller.principal.principal_id)
            .await
            .map_err(|e| ApiError::internal("directory", e))?,
        None => false,
    };
    if !invited && !state.config.open_enrollment {
        return Err(ApiError::invitation_needed());
    }
    let athlete = state
        .directory
        .create_athlete_in(
            &caller.principal.principal_id,
            request.display_name.as_deref(),
            if request.incoming == Some(true) { "staged" } else { "active" },
        )
        .await
        .map_err(|e| ApiError::internal("directory", e))?;
    let revision = state.storage.create(&athlete.resource_id).await?;
    // The app that creates a record is its first main app (D270, D343).
    owner_app(&state, &caller, &athlete.resource_id).await?;
    Ok((
        StatusCode::CREATED,
        Json(shapes::CreatedAthlete {
            athlete_id: athlete.resource_id,
            database_revision: revision,
            operator_disclosure: state.config.operator_disclosure.clone(),
        }),
    ))
}

pub(crate) async fn list_athletes(State(state): State<Shared>, caller: Caller) -> ApiResult<Json<shapes::AthleteList>> {
    let owned = state
        .directory
        .athletes_owned_for_app(&caller.principal.principal_id, &caller.client_id)
        .await
        .map_err(|e| ApiError::internal("directory", e))?;
    Ok(Json(shapes::AthleteList {
        athletes: owned
            .into_iter()
            .map(|athlete| shapes::AthleteEntry {
                athlete_id: athlete.resource_id,
                display_name: athlete.display_name,
                state: athlete.state,
            })
            .collect(),
    }))
}

pub(crate) async fn athlete_summary(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::AthleteSummary>> {
    crate::access_routes::pass_control(&state, &id).await?;
    let relation = relation(&state, &caller, &id).await?;
    let athlete = relation.athlete();
    let mut summary = shapes::AthleteSummary {
        athlete_id: athlete.resource_id.clone(),
        role: relation.role().to_string(),
        state: athlete.state.clone(),
        operator_disclosure: state.config.operator_disclosure.clone(),
        database_revision: None,
        access_review_due_at: None,
    };
    if let Relation::Owner(_) = relation {
        summary.database_revision = Some(state.storage.read(&id, |store| store.database_revision()).await?);
        summary.access_review_due_at = Some(crate::access_routes::review_due_at(&state, &id).await?);
    }
    Ok(Json(summary))
}

/// Connect an existing record: restore a complete package (a zip of the package
/// folder) into an athlete's empty record.
pub(crate) async fn put_package(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Json<shapes::DatabaseRevision>> {
    let (athlete, epoch) = owner_write(&state, &caller, &id).await?;
    if athlete.state == "frozen" {
        return Err(ApiError::moving());
    }
    let folder = state.storage.staging().join("packages").join(uuid::Uuid::new_v4().simple().to_string());
    crate::package_zip::unpack(&body, &folder)
        .map_err(|error| ApiError::invalid(format!("The package is not a readable zip: {error}")))?;
    let restore_from = folder.clone();
    let result = state
        .storage
        .write(&id, Some(epoch), move |store, epoch| {
            same_epoch(store, epoch)?;
            let preview = athleticstandard::package::preview_package_import(store, &restore_from)?;
            if !preview.restore {
                return Err(athleticstandard::Error::refused("A package can only be restored into an empty record"));
            }
            athleticstandard::package::apply_package_import(store, &preview, &[])?;
            store.database_revision()
        })
        .await;
    let _ = std::fs::remove_dir_all(&folder);
    Ok(Json(shapes::DatabaseRevision { database_revision: result? }))
}

/// The optional `since` of an export.
#[derive(Deserialize, serde::Serialize, Default)]
pub(crate) struct ExportSince {
    since: Option<u64>,
}

/// Refuse what an owner may not send in a merge: a coach's revision or
/// deletion, or a coach's authorship this record does not already hold (D255).
/// A coach's changes reach a host only through the coach routes.
fn owner_may_send(store: &Store, loaded: &athleticstandard::package::LoadedPackage) -> athleticstandard::Result<()> {
    let refuse = |message: String| Err(athleticstandard::Error::refused(message));
    let coach_authorship = |value: &json::Value| {
        value
            .get("authorship")
            .filter(|authorship| {
                authorship.get("author").and_then(|author| author.get("author_type")).and_then(json::Value::as_str)
                    == Some("coach")
            })
            .cloned()
    };
    for revision in &loaded.revisions {
        let here = store.revisions(&revision.record_id)?;
        if here.iter().any(|known| known.revision == revision.revision) {
            continue;
        }
        if revision.changed_by.is_coach() {
            return refuse(format!(
                "Record {} has a coach's revision. A coach's changes reach the host only through the coach routes",
                revision.record_id
            ));
        }
        if let Some(authorship) = coach_authorship(&revision.data.to_value()) {
            let held = here.iter().any(|known| {
                coach_authorship(&known.data.to_value()).is_some_and(|known| json::semantic_eq(&known, &authorship))
            });
            if !held {
                return refuse(format!(
                    "Record {} names a coach as its author. Only the host writes a coach's authorship",
                    revision.record_id
                ));
            }
        }
    }
    for deletion in &loaded.deletions {
        if deletion.deleted_by.is_coach() {
            return refuse(format!("Record {} has a coach's deletion", deletion.record_id));
        }
    }
    Ok(())
}

/// Merge a partial package of the owner's changes (D313).
pub(crate) async fn merge(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Json<shapes::MergeResult>> {
    let (athlete, epoch) = owner_write(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    let folder = state.storage.staging().join("merges").join(uuid::Uuid::new_v4().simple().to_string());
    crate::package_zip::unpack(&body, &folder)
        .map_err(|error| ApiError::invalid(format!("The package is not a readable zip: {error}")))?;
    let result = merge_folder(&state, &id, epoch, &folder).await;
    let _ = std::fs::remove_dir_all(&folder);
    Ok(Json(result?))
}

async fn merge_folder(
    state: &AppState,
    id: &str,
    epoch: u64,
    folder: &std::path::Path,
) -> ApiResult<shapes::MergeResult> {
    // Erasures are noted in the directory before they are made (section 10.4).
    let package = folder.to_path_buf();
    let to_erase = state
        .storage
        .read(id, move |store| {
            let loaded = athleticstandard::package::load_package(&package)?;
            if !loaded.partial {
                return Err(athleticstandard::Error::refused(
                    "A merge takes a partial package, as a sync sends it; restore a complete package with PUT /package",
                ));
            }
            owner_may_send(store, &loaded)?;
            let mut erasures = Vec::new();
            for marker in loaded.erasure_markers {
                if store.get_record(&marker.record_id)?.is_some() {
                    erasures.push((marker.record_id, marker.reason_code));
                }
            }
            Ok(erasures)
        })
        .await?;
    let mut intents = Vec::new();
    for (record_id, reason) in &to_erase {
        intents.push(
            state
                .directory
                .record_erasure_intent(id, record_id, reason.as_str())
                .await
                .map_err(|e| ApiError::internal("directory", e))?,
        );
    }
    let package = folder.to_path_buf();
    let result = state
        .storage
        .write(id, Some(epoch), move |store, epoch| {
            same_epoch(store, epoch)?;
            let from_revision = store.database_revision()?;
            let merged = athleticstandard::package::sync::merge_changes(
                store,
                &package,
                &athleticstandard::package::sync::OnConflict::Refuse,
            )?;
            Ok(shapes::MergeResult {
                from_revision,
                database_revision: store.database_revision()?,
                added: merged.added,
                changed: merged.changed,
                deleted: merged.deleted,
                erased: merged.erased,
            })
        })
        .await?;
    for intent in &intents {
        state.directory.complete_erasure_intent(intent).await.map_err(|e| ApiError::internal("directory", e))?;
    }
    Ok(result)
}

pub(crate) async fn export(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<ExportSince>,
) -> ApiResult<Response> {
    owner(&state, &caller, &id).await?;
    let (bytes, digest) = export_zip_since(&state, &id, query.since).await?;
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    response.headers_mut().insert("x-manifest-digest", HeaderValue::from_str(&digest).expect("hex digest"));
    Ok(response)
}

/// The complete package as a zip, and the SHA-256 of its manifest (D263).
pub async fn export_zip(state: &AppState, id: &str) -> ApiResult<(Vec<u8>, String)> {
    export_zip_since(state, id, None).await
}

/// The complete package, or with `since` the partial package of the records
/// changed after that revision (D313).
pub async fn export_zip_since(state: &AppState, id: &str, since: Option<u64>) -> ApiResult<(Vec<u8>, String)> {
    state.storage.ensure_attachment_files(id).await?;
    let exports = state.storage.staging().join("exports");
    std::fs::create_dir_all(&exports).map_err(|error| ApiError::internal("creating the export folder", error))?;
    let folder = exports.join(uuid::Uuid::new_v4().simple().to_string());
    let output = folder.clone();
    let result = state
        .storage
        .read(id, move |store| {
            let records = match since {
                None => None,
                Some(since) => {
                    Some(athleticstandard::package::sync::records_changed_since(store, since)?.ok_or_else(|| {
                        athleticstandard::Error::stale(format!(
                            "The change list no longer reaches back to revision {since}; download the complete export"
                        ))
                    })?)
                }
            };
            export_package(store, &output, &ExportOptions { records, ..ExportOptions::default() })?;
            Ok(())
        })
        .await;
    let packed = result.and_then(|_| {
        let digest = std::fs::read(folder.join(athleticstandard::package::MANIFEST_DOCUMENT))
            .map(|bytes| hex(&Sha256::digest(&bytes)))
            .map_err(|error| ApiError::internal("reading the manifest", error))?;
        let bytes =
            crate::package_zip::pack(&folder).map_err(|error| ApiError::internal("packing an export", error))?;
        Ok((bytes, digest))
    });
    let _ = std::fs::remove_dir_all(&folder);
    packed
}

/// Query parameters. Their names are listed in `operations.rs`; a test checks them.
#[derive(Deserialize, serde::Serialize, Default)]
pub(crate) struct Since {
    since: u64,
}

pub(crate) async fn changes(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    Query(since): Query<Since>,
) -> ApiResult<Json<shapes::ChangeList>> {
    owner(&state, &caller, &id).await?;
    let found = state.storage.read(&id, move |store| store.changes_since(since.since)).await?;
    Ok(Json(shapes::ChangeList {
        from: found.from,
        to: found.to,
        complete: found.complete,
        changes: found
            .changes
            .into_iter()
            .map(|change| shapes::LoggedChange {
                database_revision: change.database_revision,
                record_id: change.record_id,
                record_revision: change.record_revision,
                kind: change.kind,
            })
            .collect(),
    }))
}

/// Query parameters. Their names are listed in `operations.rs`; a test checks them.
#[derive(Deserialize, serde::Serialize, Default)]
pub(crate) struct ListQuery {
    #[serde(default)]
    record_type: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

pub(crate) async fn list_records(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<shapes::RecordList>> {
    owner(&state, &caller, &id).await?;
    let record_type = match &query.record_type {
        Some(name) => {
            Some(RecordType::parse(name).ok_or_else(|| ApiError::invalid(format!("Unknown record type: {name}")))?)
        }
        None => None,
    };
    let limit = query.limit.unwrap_or(state.config.limits.page_size).clamp(1, state.config.limits.page_size);
    let records = state
        .storage
        .read(&id, move |store| store.list_records(&ListOptions { record_type, include_deleted: false, limit }))
        .await?;
    Ok(Json(shapes::RecordList { records: records.iter().map(|record| to_json(&record.to_value())).collect() }))
}

pub(crate) async fn get_record(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::RecordWithHistory>> {
    owner(&state, &caller, &id).await?;
    let lookup = record_id.clone();
    let (record, revisions) =
        state.storage.read(&id, move |store| Ok((store.get_record(&lookup)?, store.revisions(&lookup)?))).await?;
    let record = record.ok_or_else(ApiError::not_found)?;
    Ok(Json(shapes::RecordWithHistory {
        record: to_json(&record.to_value()),
        revisions: revisions.iter().map(|revision| to_json(&revision.to_value())).collect(),
    }))
}

pub(crate) async fn create_record(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<WriteResult>)> {
    let (athlete, epoch) = owner_write(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    let request: shapes::CreateRecordRequest = body_json(&body)?;
    let data = decode(request.record_type, &request.data)?;
    let uploads = request
        .attachments
        .iter()
        .flatten()
        .map(|upload| staged_upload(&state, &id, upload))
        .collect::<ApiResult<Vec<_>>>()?;
    let receipt = receipt(&state, &caller, "create_record", idempotency_key(&headers)?, &body);
    let record_id = request.record_id.clone();
    let result = write_with_receipt(&state, &id, Some(epoch), receipt, uploads, move |_| {
        Ok(Changes {
            creates: vec![NewRecord {
                record_id: record_id.clone(),
                ..NewRecord::new(data.clone(), RecordActor::Athlete)
            }],
            ..Changes::default()
        })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

pub(crate) async fn correct_record(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<WriteResult>> {
    let (athlete, epoch) = owner_write(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    let request: shapes::CorrectionRequest = body_json(&body)?;
    let receipt = receipt(&state, &caller, "correct_record", idempotency_key(&headers)?, &body);
    let data = request.data.clone();
    let expected_revision = request.expected_revision;
    let result = write_with_receipt(&state, &id, Some(epoch), receipt, Vec::new(), move |store| {
        let current = store
            .get_record(&record_id)?
            .ok_or_else(|| athleticstandard::Error::not_found(format!("No record {record_id}")))?;
        let data = RecordData::decode(
            current.record_type(),
            &json::parse(&data.to_string()).map_err(|e| athleticstandard::Error::refused(e.to_string()))?,
        )?;
        Ok(Changes {
            corrections: vec![Correction {
                record_id: record_id.clone(),
                expected_revision,
                data,
                extensions: ExtensionsUpdate::Keep,
                changed_by: RecordActor::Athlete,
                became_known_at: None,
                became_known_at_basis: BecameKnownAtBasis::LocalWrite,
                stale_style: StaleStyle::Revision,
            }],
            ..Changes::default()
        })
    })
    .await?;
    Ok(Json(result))
}

pub(crate) async fn delete_record(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<WriteResult>> {
    let (athlete, epoch) = owner_write(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    let request: shapes::DeletionRequest = body_json(&body)?;
    let receipt = receipt(&state, &caller, "delete_record", idempotency_key(&headers)?, &body);
    let result = write_with_receipt(&state, &id, Some(epoch), receipt, Vec::new(), move |_| {
        Ok(Changes {
            deletions: vec![Deletion {
                record_id: record_id.clone(),
                expected_revision: request.expected_revision,
                deleted_by: RecordActor::Athlete,
                deleted_at: None,
            }],
            ..Changes::default()
        })
    })
    .await?;
    Ok(Json(result))
}

/// Privacy erasure (D107), for a main app. The library's erasure runs on its own
/// transaction; it has no receipt, and a repeated request finds nothing left to
/// erase.
pub(crate) async fn erase(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<Json<shapes::DatabaseRevision>> {
    let (athlete, epoch) = owner_write(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    let request: shapes::ErasureRequest = body_json(&body)?;
    let erasure = Erasure {
        record_id,
        expected_revision: request.expected_revision,
        reason: request.reason_code,
        confirmed_list: None,
    };
    match erase_listed(&state, &id, epoch, erasure).await {
        Ok(erased) => Ok(Json(shapes::DatabaseRevision { database_revision: erased.database_revision })),
        Err(ErasureStopped::Library(error)) => Err(error.into()),
        Err(ErasureStopped::Host(error)) => Err(error),
    }
}

/// One erasure the host makes: the record, the revision the caller saw, and
/// why.
#[derive(Debug, Clone)]
pub struct Erasure {
    pub record_id: String,
    pub expected_revision: u64,
    pub reason: ErasureReasonCode,
    /// For a chat app's erase on a copy: the code of the list of records and
    /// files the athlete confirmed in the form (D403). `None` for the host
    /// API, which names only the record's revision.
    pub confirmed_list: Option<String>,
}

/// Why the host's erasure stopped.
#[derive(Debug)]
pub enum ErasureStopped {
    /// The library refused or failed, with its own words: a revision that is
    /// not current, a list that changed, a record that is gone, or a file it
    /// could not remove.
    Library(athleticstandard::Error),
    /// The host could not read or write the record or its directory.
    Host(ApiError),
}

/// The host's erasure of one record and every record that depends on it (D107,
/// D264, D427). The host API's erasure and a chat app's `erase` on
/// a copy both run it.
///
/// It lists what goes first. With `confirmed_list`, that list must be the one
/// the athlete confirmed. Then it notes an erasure intent in the directory for
/// each record on the list, so a host that starts finishes an erasure that
/// stopped, and `ath-host restore` erases each of them again after it restores
/// an older backup. A record that came to depend on the first one only after
/// that backup is erased again too, because it has its own note. The erasure
/// then runs in one write, under the access epoch, and erases only that list:
/// it erases nothing when the list changed. After it, each note of a record
/// that is gone is completed. An erasure that stopped takes back the note of
/// each record that is still there, so no later start or restore erases what
/// the athlete was told stays.
pub async fn erase_listed(
    state: &AppState,
    id: &str,
    epoch: u64,
    erasure: Erasure,
) -> Result<ErasureResult, ErasureStopped> {
    let Erasure { record_id, expected_revision, reason, confirmed_list } = erasure;
    let root = record_id.clone();
    let listed = state
        .storage
        .read(id, move |store| Ok(preview_erasure(store, &root, expected_revision)))
        .await
        .map_err(ErasureStopped::Host)?
        .map_err(ErasureStopped::Library)?;
    let code = erasure_code(&listed);
    let confirmed = confirmed_list.is_some();
    if confirmed_list.is_some_and(|confirmed| confirmed != code) {
        return Err(ErasureStopped::Library(list_changed(&listed, true)));
    }
    let records: Vec<String> = listed.records.iter().map(|record| record.record_id.clone()).collect();
    let intents = state
        .directory
        .record_erasure_intents(id, &records, reason.as_str())
        .await
        .map_err(|error| ErasureStopped::Host(ApiError::internal("directory", error)))?;
    let written = state
        .storage
        .write(id, Some(epoch), move |store, epoch| {
            let erased = (|| {
                same_epoch(store, epoch)?;
                let fresh = preview_erasure(store, &record_id, expected_revision)?;
                if erasure_code(&fresh) != code {
                    return Err(list_changed(&fresh, confirmed));
                }
                erase_record(store, &fresh, reason, None)
            })();
            // The library's own refusal goes back in its words. In remote
            // mode an erasure whose file removal failed still reaches the
            // server, because its records are erased.
            Ok(erased)
        })
        .await;
    match written {
        Ok(Ok(erased)) => {
            if let Err(error) = state.directory.complete_erasure_intents(&intents).await {
                // The record is erased. A host that starts completes the notes.
                crate::error::log("completing erasure notes", error);
            }
            Ok(erased)
        }
        Ok(Err(error)) => {
            settle_erasure(state, id, &records, &intents).await;
            Err(ErasureStopped::Library(error))
        }
        Err(error) => {
            settle_erasure(state, id, &records, &intents).await;
            Err(ErasureStopped::Host(error))
        }
    }
}

/// The code of what an erasure removes: each record with its revision, and
/// each attached file (D403), as the connector's form and `ath erase` make it.
pub fn erasure_code(preview: &ErasurePreview) -> String {
    athleticstandard::store::fingerprint::erasure(
        preview.records.iter().map(|record| (record.record_id.as_str(), record.current_revision)),
        preview.attachments.iter().map(|file| file.record_id.as_str()),
    )
}

/// The refusal when the list to erase is not the one the athlete confirmed,
/// or changed while the erasure waited. A confirmed list gets the words `ath
/// erase` uses.
fn list_changed(now: &ErasurePreview, confirmed: bool) -> athleticstandard::Error {
    let counts = athleticstandard::mcp::confirm::counted(now.records.len() as u64, now.attachments.len() as u64);
    athleticstandard::Error::stale(if confirmed {
        format!("the records and files to erase changed after the preview, so nothing was erased. It now lists {counts}. Preview it again, and confirm the new list")
    } else {
        format!("The records that depend on this record changed while it was being erased, so nothing was erased. It now lists {counts}. Try again")
    })
}

/// After an erasure that stopped: complete the note of each listed record that
/// is gone, and take back the note of each that is still there. When the
/// record cannot be read, the notes stay unfinished, and the next start
/// finishes them, as after a stop (D264).
async fn settle_erasure(state: &AppState, id: &str, records: &[String], intents: &[String]) {
    let wanted = records.to_vec();
    let present = state
        .storage
        .read(id, move |store| {
            wanted.iter().map(|record_id| Ok(store.get_record(record_id)?.is_some())).collect::<Result<Vec<_>, _>>()
        })
        .await;
    let Ok(present) = present else {
        crate::error::log("reading a record after an erasure stopped", "the erasure notes stay unfinished");
        return;
    };
    let (kept, gone): (Vec<_>, Vec<_>) = intents.iter().cloned().zip(present).partition(|(_, present)| *present);
    let kept: Vec<String> = kept.into_iter().map(|(intent, _)| intent).collect();
    let gone: Vec<String> = gone.into_iter().map(|(intent, _)| intent).collect();
    if let Err(error) = state.directory.withdraw_erasure_intents(&kept).await {
        crate::error::log("taking back erasure notes", error);
    }
    if let Err(error) = state.directory.complete_erasure_intents(&gone).await {
        crate::error::log("completing erasure notes", error);
    }
}

/// Apply an erasure again: after a failure, or after a restore from an older backup
/// (D264). It erases whatever revision the record has. `false` when the record is not
/// there any more.
pub async fn erase_again(state: &AppState, resource_id: &str, record_id: &str, reason_code: &str) -> ApiResult<bool> {
    let reason: ErasureReasonCode = serde_json::from_value(Value::String(reason_code.to_string()))
        .map_err(|_| ApiError::invalid(format!("Unknown erasure reason: {reason_code}")))?;
    let record_id = record_id.to_string();
    state
        .storage
        .write(resource_id, None, move |store, _| {
            let Some(current) = store.get_record(&record_id)? else {
                return Ok(false);
            };
            let preview = preview_erasure(store, &record_id, current.current_revision)?;
            erase_record(store, &preview, reason, None)?;
            Ok(true)
        })
        .await
}

pub(crate) async fn upload(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<shapes::Upload>)> {
    let athlete = owner(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    if body.is_empty() {
        return Err(ApiError::invalid("An upload needs a body"));
    }
    let media_type = athleticstandard::files::attachments::sniff_media_type(&body)
        .ok_or_else(|| ApiError::refused("An attachment must be a PNG, JPEG, WebP, or PDF file"))?;
    let upload_id = uuid::Uuid::new_v4().simple().to_string();
    let folder = state.storage.staging().join("uploads").join(&id);
    std::fs::create_dir_all(&folder).map_err(|e| ApiError::internal("staging an upload", e))?;
    std::fs::write(folder.join(&upload_id), &body).map_err(|e| ApiError::internal("staging an upload", e))?;
    Ok((
        StatusCode::CREATED,
        Json(shapes::Upload {
            upload_id,
            byte_count: body.len() as u64,
            sha256: hex(&Sha256::digest(&body)),
            media_type: media_type.to_string(),
        }),
    ))
}

// ---- Owner: staged writes (#62) -------------------------------------------------------

/// The most pieces one staged write takes.
const MAX_PIECES: u64 = 100_000;

/// A write ID this host issued: 32 lowercase hexadecimal digits, so it is never a path.
fn valid_write_id(write_id: &str) -> bool {
    write_id.len() == 32 && write_id.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn staged_folder(state: &AppState, id: &str, write_id: &str) -> ApiResult<PathBuf> {
    if !valid_write_id(write_id) {
        return Err(ApiError::not_found());
    }
    let folder = state.storage.staging().join("writes").join(id).join(write_id);
    if !folder.join("request.json").exists() {
        return Err(ApiError::not_found());
    }
    Ok(folder)
}

/// What a staged write has received, in record and piece order.
fn staged_view(folder: &std::path::Path, write_id: &str) -> ApiResult<shapes::StagedWrite> {
    let failed = |error: std::io::Error| ApiError::internal("reading a staged write", error);
    let request: shapes::StagedWriteRequest = body_json(&std::fs::read(folder.join("request.json")).map_err(failed)?)?;
    let mut pieces: Vec<(u64, u64)> = std::fs::read_dir(folder)
        .map_err(failed)?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix("piece-")?.strip_suffix(".json")?;
            let (record, piece) = rest.split_once('-')?;
            Some((record.parse().ok()?, piece.parse().ok()?))
        })
        .collect();
    pieces.sort_unstable();
    let modified =
        std::fs::metadata(folder.join("request.json")).and_then(|metadata| metadata.modified()).map_err(failed)?;
    let expires = chrono::DateTime::<chrono::Utc>::from(modified + crate::storage::STAGED_WRITE_LIFETIME);
    Ok(shapes::StagedWrite {
        write_id: write_id.to_string(),
        record_count: request.records.len() as u64,
        pieces: pieces.into_iter().map(|(record_index, piece)| shapes::PieceRef { record_index, piece }).collect(),
        expires_at: expires.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
    })
}

/// Start a staged write: the records, checked now; their readings follow in pieces.
pub(crate) async fn start_staged_write(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<shapes::StagedWrite>)> {
    let athlete = owner(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    let request: shapes::StagedWriteRequest = body_json(&body)?;
    if request.records.is_empty() {
        return Err(ApiError::invalid("A staged write names at least one record"));
    }
    for (index, record) in request.records.iter().enumerate() {
        let data = decode(record.record_type, &record.data)?;
        match (matches!(data, RecordData::DeviceRecording(_)), record.piece_count) {
            (true, None) => {
                return Err(ApiError::invalid(format!("record {index} is a device recording and needs piece_count")))
            }
            (false, Some(_)) => {
                return Err(ApiError::invalid(format!(
                    "record {index} is not a device recording, so it takes no pieces"
                )))
            }
            (_, Some(count)) if count > MAX_PIECES => {
                return Err(ApiError::limit(format!("a recording takes at most {MAX_PIECES} pieces")))
            }
            _ => {}
        }
    }
    let write_id = uuid::Uuid::new_v4().simple().to_string();
    let folder = state.storage.staging().join("writes").join(&id).join(&write_id);
    std::fs::create_dir_all(&folder).map_err(|e| ApiError::internal("staging a write", e))?;
    std::fs::write(folder.join("request.json"), &body).map_err(|e| ApiError::internal("staging a write", e))?;
    Ok((StatusCode::CREATED, Json(staged_view(&folder, &write_id)?)))
}

pub(crate) async fn staged_write(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, write_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::StagedWrite>> {
    owner(&state, &caller, &id).await?;
    let folder = staged_folder(&state, &id, &write_id)?;
    Ok(Json(staged_view(&folder, &write_id)?))
}

/// One piece of readings. The same piece again changes nothing; a different
/// piece under the same number is a conflict.
pub(crate) async fn put_piece(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, write_id, record_index, piece)): Path<(String, String, u64, u64)>,
    body: Bytes,
) -> ApiResult<Json<shapes::StagedWrite>> {
    owner(&state, &caller, &id).await?;
    let folder = staged_folder(&state, &id, &write_id)?;
    let view = staged_view(&folder, &write_id)?;
    if record_index >= view.record_count {
        return Err(ApiError::not_found());
    }
    let _: shapes::ReadingsPiece = body_json(&body)?;
    // Check the piece against its recording now, so a bad piece is refused
    // when it arrives rather than at the commit.
    let failed = |error: std::io::Error| ApiError::internal("reading a staged write", error);
    let request: shapes::StagedWriteRequest = body_json(&std::fs::read(folder.join("request.json")).map_err(failed)?)?;
    let record = &request.records[record_index as usize];
    let RecordData::DeviceRecording(recording) = decode(record.record_type, &record.data)? else {
        return Err(ApiError::refused(format!(
            "record {record_index} is not a device recording, so it takes no readings"
        )));
    };
    if piece >= record.piece_count.unwrap_or(0) {
        return Err(ApiError::not_found());
    }
    let block: athleticstandard::model::BlockReadings =
        serde_json::from_slice(&body).map_err(|error| ApiError::invalid(error.to_string()))?;
    block.readings(recording.quantity).map_err(ApiError::refused)?;
    let path = folder.join(format!("piece-{record_index}-{piece}.json"));
    match std::fs::read(&path) {
        Ok(existing) if canonical_body(&existing) == canonical_body(&body) => {}
        Ok(_) => return Err(ApiError::request_conflict()),
        Err(_) => {
            let partial = folder.join(format!(".piece-{record_index}-{piece}.partial"));
            std::fs::write(&partial, &body).map_err(|e| ApiError::internal("staging a piece", e))?;
            // A piece appears whole or not at all.
            std::fs::rename(&partial, &path).map_err(|e| ApiError::internal("staging a piece", e))?;
        }
    }
    Ok(Json(staged_view(&folder, &write_id)?))
}

/// Read a staged write's records with their readings joined from the pieces.
fn staged_changes(folder: &std::path::Path, actor: RecordActor) -> athleticstandard::Result<Changes> {
    let refuse = |message: String| athleticstandard::Error::refused(message);
    let read = |path: std::path::PathBuf| std::fs::read(&path).map_err(athleticstandard::Error::from);
    let request: Value = serde_json::from_slice(&read(folder.join("request.json"))?)
        .map_err(|error| refuse(format!("the staged write is unreadable: {error}")))?;
    let mut changes = Changes::default();
    for (index, record) in request["records"].as_array().into_iter().flatten().enumerate() {
        let record_type = record["record_type"]
            .as_str()
            .and_then(RecordType::parse)
            .ok_or_else(|| refuse("a staged record has no record type".into()))?;
        let data = RecordData::decode(record_type, &json::parse(&record["data"].to_string())?)?;
        let record_id =
            record["record_id"].as_str().map(str::to_string).unwrap_or_else(athleticstandard::ids::new_record_id);
        if let RecordData::DeviceRecording(recording) = &data {
            let piece_count = record["piece_count"].as_u64().unwrap_or(0);
            let mut readings: Vec<athleticstandard::model::Reading> = Vec::new();
            for piece in 0..piece_count {
                let path = folder.join(format!("piece-{index}-{piece}.json"));
                if !path.exists() {
                    return Err(refuse(format!(
                        "piece {piece} of record {index} is missing; send it before the commit"
                    )));
                }
                let block: athleticstandard::model::BlockReadings = serde_json::from_slice(&read(path)?)
                    .map_err(|error| refuse(format!("piece {piece} of record {index} is unreadable: {error}")))?;
                let more = block.readings(recording.quantity).map_err(refuse)?;
                if let (Some(last), Some(first)) = (readings.last(), more.first()) {
                    if first.offset_ms < last.offset_ms {
                        return Err(refuse(format!(
                            "piece {piece} of record {index} starts before piece {} ends",
                            piece - 1
                        )));
                    }
                }
                readings.extend(more);
            }
            if readings.is_empty() {
                return Err(refuse(format!("record {index} is a device recording with no readings")));
            }
            changes
                .recording_readings
                .push(athleticstandard::store::recording::RecordingReadings { record_id: record_id.clone(), readings });
        }
        changes.creates.push(NewRecord { record_id: Some(record_id), ..NewRecord::new(data, actor.clone()) });
    }
    Ok(changes)
}

/// Commit a staged write: every record and its readings in one change, once.
/// A repeat with the same key gets the first answer, even after the staged
/// pieces are gone.
pub(crate) async fn commit_staged_write(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, write_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<WriteResult>)> {
    let athlete = owner(&state, &caller, &id).await?;
    not_moving(&athlete)?;
    let key = idempotency_key(&headers)?;
    if !valid_write_id(&write_id) {
        return Err(ApiError::not_found());
    }
    let folder = state.storage.staging().join("writes").join(&id).join(&write_id);
    let receipt = receipt(&state, &caller, "commit_staged_write", key, write_id.as_bytes());
    let actor = RecordActor::Athlete;
    let staged = folder.clone();
    let result = write_with_receipt(&state, &id, None, receipt, Vec::new(), move |_| {
        if !staged.join("request.json").exists() {
            return Err(athleticstandard::Error::not_found("no such staged write"));
        }
        staged_changes(&staged, actor.clone())
    })
    .await?;
    let _ = std::fs::remove_dir_all(&folder);
    Ok((StatusCode::CREATED, Json(result)))
}

pub(crate) async fn download_attachment(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    owner(&state, &caller, &id).await?;
    let lookup = record_id.clone();
    let record =
        state.storage.read(&id, move |store| store.get_record(&lookup)).await?.ok_or_else(ApiError::not_found)?;
    let RecordData::Attachment(data) = &record.data else {
        return Err(ApiError::not_found());
    };
    let name = athleticstandard::files::attachments::stored_attachment_name(&record.record_id, data);
    let bytes = state.storage.attachment_bytes(&id, &name).await?;
    let mut response = (StatusCode::OK, bytes).into_response();
    if let Ok(value) = HeaderValue::from_str(&data.media_type.to_string()) {
        response.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    Ok(response)
}

// ---- Owner: grants (D262, D339) ---------------------------------------------------------

pub(crate) fn directory_error(error: crate::db::DbError) -> ApiError {
    ApiError::internal("directory", error)
}

/// Check an access description for a recipient and the athlete's confirmations
/// of every restricted category (D345).
pub(crate) fn check_access(
    kind: RecipientKind,
    access: &[CategoryPermission],
    ends_at: Option<&str>,
    confirmed: &[access_rules::Category],
) -> ApiResult<()> {
    let description = AccessDescription {
        recipient_kind: kind,
        permissions: access.to_vec(),
        ends_at: ends_at.map(str::to_string),
        full: None,
        author_id: None,
    };
    description.check().map_err(ApiError::refused)?;
    if let Some(missing) =
        description.restricted_categories().into_iter().find(|category| !confirmed.contains(category))
    {
        return Err(ApiError::refused(format!(
            "{missing} is restricted: {}. Confirm it by listing it in confirm_restricted",
            access_rules::category_info(missing).reveals.unwrap_or("it reveals more than training data")
        )));
    }
    if let Some(end) = ends_at {
        if end <= now().as_str() {
            return Err(ApiError::invalid("ends_at must be in the future"));
        }
    }
    Ok(())
}

/// A new grant's default window: the 90 days before it, plus everything new
/// (D345). An offer that names a window keeps it.
pub(crate) fn with_default_window(access: Vec<CategoryPermission>) -> Vec<CategoryPermission> {
    let start = (chrono::Utc::now() - chrono::Duration::days(90)).format("%Y-%m-%d").to_string();
    access
        .into_iter()
        .map(|mut permission| {
            if permission.window_start.is_none() && permission.window_end.is_none() {
                permission.window_start = Some(start.clone());
            }
            permission
        })
        .collect()
}

pub(crate) async fn create_grant_offer(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<shapes::GrantOffer>)> {
    let (_, actor) = controller(&state, &caller, &id).await?;
    let request: shapes::GrantOfferRequest = body_json(&body)?;
    let legacy = request.permissions.clone().unwrap_or_default();
    // A 3.0.0 offer keeps its all-history reach, as converted grants do (D348).
    let mut access = converted(&legacy);
    if let Some(from) = &request.copy_from_grant {
        let grants = state.directory.grants_for_athlete(&id).await.map_err(directory_error)?;
        let copied = grants
            .into_iter()
            .find(|grant| &grant.grant_id == from && grant.recipient_kind == RecipientKind::Person)
            .ok_or_else(|| ApiError::invalid(format!("There is no coach grant {from} on this record to copy")))?;
        access.extend(copied.access);
    }
    access.extend(with_default_window(request.access.clone().unwrap_or_default()));
    let access = access_rules::merge_permissions(access);
    if access.is_empty() {
        return Err(ApiError::invalid("Choose at least one category or permission"));
    }
    check_access(
        RecipientKind::Person,
        &access,
        request.ends_at.as_deref(),
        request.confirm_restricted.as_deref().unwrap_or_default(),
    )?;
    let offer = state
        .directory
        .create_grant_offer(
            &id,
            &access,
            request.ends_at.as_deref(),
            &request.client_id,
            request.coach_label.as_deref(),
            &actor,
            request.valid_seconds.unwrap_or(7 * 24 * 3600).clamp(60, 30 * 24 * 3600),
        )
        .await
        .map_err(directory_error)?;
    Ok((
        StatusCode::CREATED,
        Json(shapes::GrantOffer {
            code: offer.code,
            expires_at: offer.expires_at,
            permissions: crate::directory::legacy_names(&access),
            client_id: request.client_id,
            access: Some(access),
            ends_at: request.ends_at,
        }),
    ))
}

pub(crate) async fn pending_offers(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::PendingOffers>> {
    controller_reads(&state, &caller, &id).await?;
    let offers = state.directory.pending_offers(&id).await.map_err(directory_error)?;
    Ok(Json(shapes::PendingOffers { offers }))
}

pub(crate) async fn cancel_offer(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, offer_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::CancelledOffer>> {
    controller(&state, &caller, &id).await?;
    if !state.directory.cancel_offer(&id, &offer_id).await.map_err(directory_error)? {
        return Err(ApiError::not_found());
    }
    Ok(Json(shapes::CancelledOffer { cancelled: offer_id }))
}

pub(crate) async fn list_grants(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::GrantList>> {
    controller_reads(&state, &caller, &id).await?;
    let grants = state.directory.grants_for_athlete(&id).await.map_err(directory_error)?;
    Ok(Json(shapes::GrantList { grants: grants.iter().map(GrantView::from).collect() }))
}

/// Revoke a grant: mark it revoked, then raise the access epoch (D262). A coach write
/// that read the epoch before this point and commits after it fails.
pub(crate) async fn revoke_grant(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, grant_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::RevokedGrant>> {
    controller(&state, &caller, &id).await?;
    let revoked = state.directory.revoke(&id, &grant_id).await.map_err(directory_error)?;
    if !revoked {
        return Err(ApiError::not_found());
    }
    let epoch = state.storage.raise_access_epoch(&id).await?;
    Ok(Json(shapes::RevokedGrant { revoked: grant_id, access_epoch: epoch }))
}

async fn active_grant_of(state: &AppState, id: &str, grant_id: &str) -> ApiResult<Grant> {
    state
        .directory
        .grants_for_athlete(id)
        .await
        .map_err(directory_error)?
        .into_iter()
        .find(|grant| grant.grant_id == grant_id && grant.revoked_at.is_none())
        .ok_or_else(ApiError::not_found)
}

/// Switch 3.0.0 permissions off (D315, D348): keep only the categories the named
/// permissions cover. A permission the grant does not hold needs a new offer, so it
/// is refused. The access epoch rises, so a coach write that is already waiting
/// fails.
pub(crate) async fn narrow_grant(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, grant_id)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<Json<shapes::ChangedGrant>> {
    controller(&state, &caller, &id).await?;
    let request: shapes::GrantPermissionsRequest = body_json(&body)?;
    let grant = active_grant_of(&state, &id, &grant_id).await?;
    if let Some(added) = request.permissions.iter().find(|permission| !grant.permissions.contains(permission)) {
        return Err(ApiError::refused(format!(
            "The grant does not hold {}; adding a permission needs a new offer the athlete approves",
            added.as_str()
        )));
    }
    let wanted = converted(&request.permissions);
    let kept: Vec<CategoryPermission> = grant
        .access
        .iter()
        .filter_map(|have| {
            let want = wanted.iter().find(|want| want.category == have.category)?;
            let mut kept = have.clone();
            kept.detail = have.detail.min(want.detail);
            kept.operations.retain(|operation| want.operations.contains(operation));
            (!kept.operations.is_empty()).then_some(kept)
        })
        .collect();
    state.directory.set_access(&id, &grant_id, &kept, grant.ends_at.as_deref()).await.map_err(directory_error)?;
    let epoch = state.storage.raise_access_epoch(&id).await?;
    let changed = active_grant_of(&state, &id, &grant_id).await?;
    Ok(Json(shapes::ChangedGrant { grant: GrantView::from(&changed), access_epoch: epoch }))
}

/// Narrow a grant in the 3.2.0 shape: a level, an operation, a window, or an end
/// date. Nothing may widen; a wider grant needs a new offer (D348).
pub(crate) async fn set_grant_access(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, grant_id)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<Json<shapes::ChangedGrant>> {
    controller(&state, &caller, &id).await?;
    let request: shapes::GrantAccessRequest = body_json(&body)?;
    let grant = active_grant_of(&state, &id, &grant_id).await?;
    if !access_rules::holds(&grant.access, &request.access) {
        return Err(ApiError::refused(
            "This change widens the grant; a wider grant needs a new offer the athlete approves",
        ));
    }
    let ends_at = match (&grant.ends_at, &request.ends_at) {
        (Some(old), Some(new)) if new > old => {
            return Err(ApiError::refused("A later end date widens the grant; it needs a new offer"))
        }
        (Some(_), None) => {
            return Err(ApiError::refused("Removing the end date widens the grant; it needs a new offer"))
        }
        (_, new) => new.clone(),
    };
    check_access(grant.recipient_kind, &request.access, ends_at.as_deref(), &grant_restricted(&grant))?;
    state.directory.set_access(&id, &grant_id, &request.access, ends_at.as_deref()).await.map_err(directory_error)?;
    let epoch = state.storage.raise_access_epoch(&id).await?;
    let changed = active_grant_of(&state, &id, &grant_id).await?;
    Ok(Json(shapes::ChangedGrant { grant: GrantView::from(&changed), access_epoch: epoch }))
}

/// The restricted categories a grant already holds: confirmed when it was offered.
fn grant_restricted(grant: &Grant) -> Vec<access_rules::Category> {
    grant.description(None).restricted_categories()
}

// ---- Owner: apps (D270, D343) ------------------------------------------------------------

/// The apps on this record's list: each app the owner has used with it, and each
/// app approved ahead that has not used it yet. Coach apps are listed with grants.
pub(crate) async fn list_apps(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::AppList>> {
    controller_reads(&state, &caller, &id).await?;
    let apps = state.directory.apps(&id).await.map_err(directory_error)?;
    Ok(Json(shapes::AppList { apps: apps.iter().map(|app| AppView::new(app, &caller.client_id)).collect() }))
}

/// Disconnect one app: mark it, then raise the access epoch, so an owner write from
/// that app that is already waiting fails (D270). The last connected main app that
/// has used the record stays connected, so the owner keeps a way in.
pub(crate) async fn disconnect_app(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, client_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::DisconnectedApp>> {
    controller(&state, &caller, &id).await?;
    let app = match state.directory.disconnect_app(&id, &client_id).await.map_err(directory_error)? {
        Disconnection::Done(app) => app,
        Disconnection::LastApp => {
            return Err(ApiError::refused(
                "This is the only connected main app that has used this record. Make another app a main app, and use that app with this record once, before disconnecting this one",
            ))
        }
        Disconnection::Unknown => return Err(ApiError::not_found()),
    };
    let epoch = state.storage.raise_access_epoch(&id).await?;
    Ok(Json(shapes::DisconnectedApp { app: AppView::new(&app, &caller.client_id), access_epoch: epoch }))
}

/// Connect a disconnected app again, from a main app that is still connected.
pub(crate) async fn connect_app(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, client_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::ConnectedApp>> {
    controller(&state, &caller, &id).await?;
    let app = state
        .directory
        .reconnect_app(&id, &client_id)
        .await
        .map_err(directory_error)?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(shapes::ConnectedApp { app: AppView::new(&app, &caller.client_id) }))
}

// ---- Coach -------------------------------------------------------------------------

/// Current records read from a store by ID, for the filter's links and inputs.
pub(crate) struct StoreLookup<'a>(pub &'a Store);

impl RecordLookup for StoreLookup<'_> {
    fn current(&self, record_id: &str) -> Option<Value> {
        self.0.get_record(record_id).ok().flatten().map(|record| record.to_value())
    }
}

/// Current records of some types (every type when empty) as `description` may
/// see them, oldest first, with the categories of what was shown for the access
/// log (D345).
pub(crate) fn shown_records(
    store: &Store,
    description: &AccessDescription,
    types: &[RecordType],
) -> athleticstandard::Result<(Vec<Value>, Vec<access_rules::Category>)> {
    let now = now();
    let lookup = StoreLookup(store);
    let filter = Filter::new(description, &now, &lookup);
    let mut records = Vec::new();
    let types: Vec<RecordType> = if types.is_empty() { RecordType::ALL.to_vec() } else { types.to_vec() };
    for record_type in types {
        if record_type == RecordType::MeasurementSample && !description.is_full() {
            // Samples are read through the series routes, not record lists.
            continue;
        }
        for record in store.list_records(&ListOptions {
            record_type: Some(record_type),
            include_deleted: false,
            limit: 10_000,
        })? {
            records.push(record.to_value());
        }
    }
    records.sort_by(|left, right| {
        (left["created_at"].as_str(), left["record_id"].as_str())
            .cmp(&(right["created_at"].as_str(), right["record_id"].as_str()))
    });
    let mut shown = Vec::new();
    let mut categories = Vec::new();
    for record in &records {
        if let Some(filtered) = filter.record(record) {
            categories.extend(filter.categories_of(record));
            shown.push(filtered);
        }
    }
    categories.sort();
    categories.dedup();
    Ok((shown, categories))
}

/// Count a recipient's read in the access log. The owner's reads are not counted.
pub(crate) async fn log_reads(
    state: &AppState,
    caller: &Caller,
    relation: &Relation,
    id: &str,
    categories: &[access_rules::Category],
) -> ApiResult<()> {
    let kind = match relation {
        Relation::Owner(_) | Relation::Guardian(..) => return Ok(()),
        Relation::OwnerApp(..) => RecipientKind::App,
        Relation::Coach(..) => RecipientKind::Person,
        Relation::Service(..) => RecipientKind::Service,
    };
    if categories.is_empty() {
        return Ok(());
    }
    state
        .directory
        .log_reads(id, kind, &caller.principal.principal_id, &caller.client_id, categories)
        .await
        .map_err(directory_error)
}

pub(crate) async fn accept_grant_offer(
    State(state): State<Shared>,
    caller: Caller,
    body: Bytes,
) -> ApiResult<Json<shapes::AcceptedGrant>> {
    if caller.service {
        return Err(ApiError::permission_denied("A service is granted access by the athlete, not by an offer"));
    }
    let request: shapes::AcceptOfferRequest = body_json(&body)?;
    let grant = state
        .directory
        .accept_grant_offer(&request.code, &caller.principal, &caller.client_id)
        .await
        .map_err(directory_error)?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(shapes::AcceptedGrant { grant: GrantView::from(&grant) }))
}

pub(crate) async fn roster(State(state): State<Shared>, caller: Caller) -> ApiResult<Json<shapes::Roster>> {
    let roster =
        state.directory.roster(&caller.principal.principal_id, &caller.client_id).await.map_err(directory_error)?;
    Ok(Json(shapes::Roster {
        athletes: roster
            .into_iter()
            .filter(|(_, grant)| grant.recipient_kind == RecipientKind::Person)
            .map(|(athlete, grant)| shapes::RosterEntry {
                athlete_id: athlete.resource_id,
                display_name: athlete.display_name,
                permissions: grant.permissions.clone(),
                grant_id: grant.grant_id.clone(),
                access: Some(grant.access.clone()),
                ends_at: grant.ends_at.clone(),
            })
            .collect(),
    }))
}

/// Query parameters. Their names are listed in `operations.rs`; a test checks them.
#[derive(Deserialize, serde::Serialize, Default)]
pub(crate) struct WorkoutQuery {
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    after: Option<String>,
}

/// The coach's access, refused when it holds no read of `category` at all.
fn coach_reads(caller: &Caller, grant: &Grant, categories: &[access_rules::Category]) -> ApiResult<AccessDescription> {
    let description = grant.description(Some(&caller.principal.coach_id));
    let now = now();
    if !categories.iter().any(|category| description.reads(*category, access_rules::DetailLevel::Status, None, &now)) {
        return Err(ApiError::permission_denied("Your access to this athlete does not include this"));
    }
    Ok(description)
}

/// Workout summaries: record ID, revision, start, end, and activity type of each
/// workout the coach's `completed_workouts` permission shows (D262, D348).
pub(crate) async fn workout_summaries(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<WorkoutQuery>,
) -> ApiResult<Json<shapes::WorkoutPage>> {
    let (grant, _) = coach_grant(&state, &caller, &id).await?;
    let description = coach_reads(&caller, &grant, &[access_rules::Category::CompletedWorkouts])?;
    let limit = query.limit.unwrap_or(state.config.limits.page_size).clamp(1, state.config.limits.page_size) as usize;
    let (records, categories) =
        state.storage.read(&id, move |store| shown_records(store, &description, &[RecordType::WorkoutSession])).await?;
    let mut summaries: Vec<shapes::WorkoutSummary> = records
        .iter()
        .filter_map(|record| {
            let data = record.get("data")?;
            Some(shapes::WorkoutSummary {
                record_id: record["record_id"].as_str()?.to_string(),
                revision: record["current_revision"].as_u64()?,
                start_at: data["start_at"].as_str()?.to_string(),
                end_at: data["end_at"].as_str()?.to_string(),
                activity_type: data.get("activity_type").and_then(Value::as_str).map(str::to_string),
            })
        })
        .collect();
    summaries.sort_by(|left, right| (&right.start_at, &right.record_id).cmp(&(&left.start_at, &left.record_id)));
    // The cursor is the start time and record ID of the last workout shown, so a
    // workout deleted between pages does not end the listing early.
    let cursor = query.after.as_deref().and_then(|after| after.split_once('~'));
    let start = match (&query.after, cursor) {
        (Some(_), Some((start_at, record_id))) => summaries
            .iter()
            .position(|summary| (summary.start_at.as_str(), summary.record_id.as_str()) < (start_at, record_id))
            .unwrap_or(summaries.len()),
        (Some(_), None) => return Err(ApiError::invalid("`after` must be a `next` value from an earlier page")),
        (None, _) => 0,
    };
    let page: Vec<shapes::WorkoutSummary> = summaries.iter().skip(start).take(limit).cloned().collect();
    let next = if start + page.len() < summaries.len() {
        page.last().map(|last| format!("{}~{}", last.start_at, last.record_id))
    } else {
        None
    };
    let relation = Relation::Coach(
        state.directory.athlete(&id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?,
        grant,
    );
    if !page.is_empty() {
        log_reads(&state, &caller, &relation, &id, &categories).await?;
    }
    Ok(Json(shapes::WorkoutPage { workouts: page, next }))
}

/// A workout and its recordings, each as the coach's permission shows it (D340).
/// A route or a recording the coach may not see is left out.
pub(crate) async fn workout_detail(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::WorkoutDetail>> {
    let (grant, _) = coach_grant(&state, &caller, &id).await?;
    let description = coach_reads(&caller, &grant, &[access_rules::Category::CompletedWorkouts])?;
    let (detail, categories) = state
        .storage
        .read(&id, move |store| {
            let Some(record) = store.get_record(&record_id)? else { return Ok(None) };
            if record.is_deleted || record.record_type() != RecordType::WorkoutSession {
                return Ok(None);
            }
            let now = now();
            let lookup = StoreLookup(store);
            let filter = Filter::new(&description, &now, &lookup);
            let value = record.to_value();
            let Some(shown) = filter.record(&value) else { return Ok(None) };
            let mut categories = filter.categories_of(&value);
            let mut recordings = Vec::new();
            for recording in store.list_records(&ListOptions {
                record_type: Some(RecordType::DeviceRecording),
                include_deleted: false,
                limit: 10_000,
            })? {
                let RecordData::DeviceRecording(data) = &recording.data else { continue };
                if data.workout_session_id.as_deref() != Some(record_id.as_str()) {
                    continue;
                }
                let value = recording.to_value();
                if filter.record(&value).is_none() {
                    continue;
                }
                categories.extend(filter.categories_of(&value));
                recordings.push(shapes::RecordingSummary {
                    record_id: recording.record_id.clone(),
                    revision: recording.current_revision,
                    quantity: data.quantity.as_str().to_string(),
                    unit: data.unit.clone(),
                    start_at: data.start_at.clone(),
                    end_at: data.end_at.clone(),
                    reading_count: data.reading_count,
                });
            }
            categories.sort();
            categories.dedup();
            Ok(Some((shapes::WorkoutDetail { record: shown, recordings }, categories)))
        })
        .await?
        .ok_or_else(ApiError::not_found)?;
    let athlete = state.directory.athlete(&id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?;
    log_reads(&state, &caller, &Relation::Coach(athlete, grant), &id, &categories).await?;
    Ok(Json(detail))
}

/// A recording's current readings, when the coach's permission shows the
/// recording (D340). Gap 1 of issue 76: a recording outside a workout needs its
/// own category.
pub(crate) async fn recording_readings(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::RecordingReadings>> {
    let (grant, _) = coach_grant(&state, &caller, &id).await?;
    let description = grant.description(Some(&caller.principal.coach_id));
    let found = state
        .storage
        .read(&id, move |store| {
            let Some(record) = store.get_record(&record_id)? else { return Ok(None) };
            let RecordData::DeviceRecording(data) = &record.data else { return Ok(None) };
            if record.is_deleted {
                return Ok(None);
            }
            let now = now();
            let lookup = StoreLookup(store);
            let filter = Filter::new(&description, &now, &lookup);
            let value = record.to_value();
            if filter.record(&value).is_none() {
                return Ok(Some(Err(())));
            }
            let categories = filter.categories_of(&value);
            let readings = store.recording_readings(&record_id, None)?;
            let blocks = athleticstandard::model::BlockReadings::from_readings(&readings);
            Ok(Some(Ok((
                shapes::RecordingReadings {
                    record_id: record.record_id.clone(),
                    revision: record.current_revision,
                    start_at: data.start_at.clone(),
                    offsets_ms: blocks.offsets_ms,
                    values: blocks.values,
                },
                categories,
            ))))
        })
        .await?
        .ok_or_else(ApiError::not_found)?;
    let (readings, categories) = found
        .map_err(|_| ApiError::permission_denied("Your access to this athlete does not include this recording"))?;
    let athlete = state.directory.athlete(&id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?;
    log_reads(&state, &caller, &Relation::Coach(athlete, grant), &id, &categories).await?;
    Ok(Json(readings))
}

/// Records of some types the coach may see, for the 3.0.0 list routes.
async fn coach_list(
    state: &Shared,
    caller: &Caller,
    id: &str,
    categories: &[access_rules::Category],
    types: &'static [RecordType],
    keep: fn(&Value) -> bool,
) -> ApiResult<shapes::FilteredRecordList> {
    let (grant, _) = coach_grant(state, caller, id).await?;
    let description = coach_reads(caller, &grant, categories)?;
    let (records, logged) = state.storage.read(id, move |store| shown_records(store, &description, types)).await?;
    let records: Vec<Value> = records.into_iter().filter(keep).collect();
    let athlete = state.directory.athlete(id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?;
    if !records.is_empty() {
        log_reads(state, caller, &Relation::Coach(athlete, grant), id, &logged).await?;
    }
    Ok(shapes::FilteredRecordList { records })
}

/// Injury and illness reports the coach may see (D315, D348).
pub(crate) async fn problem_reports(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::FilteredRecordList>> {
    let keep = |record: &Value| {
        matches!(record.pointer("/data/report_type").and_then(Value::as_str), Some("injury" | "illness"))
    };
    Ok(Json(
        coach_list(&state, &caller, &id, &[access_rules::Category::InjuryIllness], &[RecordType::AthleteReport], keep)
            .await?,
    ))
}

/// The training setup the coach may see: goals, events, intensity references,
/// plans, planned sessions, and saved calculations (D315, D348). A saved
/// calculation shows only when the coach may see every input (D341).
pub(crate) async fn training_setup(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::FilteredRecordList>> {
    const TYPES: &[RecordType] = &[
        RecordType::Goal,
        RecordType::Event,
        RecordType::IntensityReference,
        RecordType::TrainingPlan,
        RecordType::PlannedSession,
        RecordType::CalculationResult,
    ];
    let categories = [
        access_rules::Category::PlannedWorkouts,
        access_rules::Category::GoalsAndEvents,
        access_rules::Category::TrainingPerformance,
    ];
    Ok(Json(coach_list(&state, &caller, &id, &categories, TYPES, |_| true).await?))
}

/// The authorship the host writes for a coach (D255).
pub(crate) fn coach_authorship(
    caller: &Caller,
    grant: &Grant,
    evidence: Value,
    content_version: u64,
    status: &str,
) -> Value {
    j!({ "author": coach_author(caller, grant), "authored_at": now(), "evidence": evidence, "content_version": content_version, "status": status })
}

/// Check a coach's write against the grant (D347).
fn check_coach_write(
    caller: &Caller,
    grant: &Grant,
    operation: AccessOperation,
    record: &RecordData,
    existing: Option<&RecordData>,
) -> ApiResult<()> {
    let description = grant.description(Some(&caller.principal.coach_id));
    access_rules::check_write(
        &description,
        operation,
        record.record_type(),
        &record.to_value(),
        existing.map(RecordData::to_value).as_ref(),
        &now(),
    )
    .map_err(ApiError::permission_denied)
}

/// An intensity reference, an event, or an approval of a plan or planned
/// session, under `add` on its category (D315, D347). The host writes the coach
/// author. An approval may name only plans and planned sessions.
pub(crate) async fn add_programming(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<WriteResult>)> {
    let (grant, epoch) = coach_grant(&state, &caller, &id).await?;
    let athlete = state.directory.athlete(&id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?;
    not_moving(&athlete)?;
    let request: shapes::ProgrammingRequest = body_json(&body)?;
    let record_type =
        RecordType::parse(&request.record_type).ok_or_else(|| ApiError::invalid("unknown record_type"))?;
    let mut data = request.data.as_object().cloned().ok_or_else(|| ApiError::invalid("data must be an object"))?;
    if data.contains_key("authorship") {
        return Err(ApiError::invalid("The host writes the authorship"));
    }
    let subjects: Vec<String> = if record_type == RecordType::Approval {
        data.get("subjects")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(|item| item.get("record_id")?.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let evidence =
        if record_type == RecordType::Approval { data.get("subjects").cloned().unwrap_or(j!([])) } else { j!([]) };
    data.insert("authorship".into(), coach_authorship(&caller, &grant, evidence, 1, "active"));
    let record = decode(record_type, &Value::Object(data))?;
    check_coach_write(&caller, &grant, AccessOperation::Add, &record, None)?;
    let actor = coach_actor(&caller, &grant)?;
    let receipt = receipt(&state, &caller, "add_programming", idempotency_key(&headers)?, &body);
    let result = write_with_receipt(&state, &id, Some(epoch), receipt, Vec::new(), move |store| {
        for subject in &subjects {
            let is_plan = store.get_record(subject)?.is_some_and(|record| {
                !record.is_deleted
                    && matches!(record.record_type(), RecordType::TrainingPlan | RecordType::PlannedSession)
            });
            if !is_plan {
                return Err(athleticstandard::Error::refused(format!(
                    "A coach approves plans and planned sessions only; {subject} is not one"
                )));
            }
        }
        Ok(Changes { creates: vec![NewRecord::new(record.clone(), actor.clone())], ..Changes::default() })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

pub(crate) async fn add_note(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<WriteResult>)> {
    let (grant, epoch) = coach_grant(&state, &caller, &id).await?;
    let athlete = state.directory.athlete(&id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?;
    not_moving(&athlete)?;
    let request: shapes::NoteRequest = body_json(&body)?;
    let evidence = request.evidence.clone().unwrap_or_default();
    let mut data = j!({
        "authorship": coach_authorship(&caller, &grant, Value::Array(evidence.iter().map(|e| j!({ "record_id": e.record_id, "revision": e.revision })).collect()), 1, "active"),
        "note": request.note,
    });
    for (field, value) in
        [("title", &request.title), ("applies_from", &request.applies_from), ("applies_to", &request.applies_to)]
    {
        if let Some(value) = value {
            data[field] = j!(value);
        }
    }
    let record = decode(RecordType::CoachingNote, &data)?;
    check_coach_write(&caller, &grant, AccessOperation::Add, &record, None)?;
    let actor = coach_actor(&caller, &grant)?;
    let description = grant.description(Some(&caller.principal.coach_id));
    let receipt = receipt(&state, &caller, "add_note", idempotency_key(&headers)?, &body);
    let result = write_with_receipt(&state, &id, Some(epoch), receipt, Vec::new(), move |store| {
        check_evidence(store, &description, &evidence)?;
        Ok(Changes { creates: vec![NewRecord::new(record.clone(), actor.clone())], ..Changes::default() })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

/// Evidence must name the current revision of a workout the coach may see.
fn check_evidence(
    store: &Store,
    description: &AccessDescription,
    evidence: &[shapes::Evidence],
) -> athleticstandard::Result<()> {
    let now = now();
    let lookup = StoreLookup(store);
    let filter = Filter::new(description, &now, &lookup);
    for reference in evidence {
        let visible = store.get_record(&reference.record_id)?.is_some_and(|record| {
            !record.is_deleted
                && record.record_type() == RecordType::WorkoutSession
                && record.current_revision == reference.revision
                && filter.sees(&record.record_id)
        });
        if !visible {
            return Err(athleticstandard::Error::refused(format!(
                "Evidence {} at revision {} is not a current workout you can read",
                reference.record_id, reference.revision
            )));
        }
    }
    Ok(())
}

/// A training plan and its planned sessions, created together (D262). Sessions start
/// as planned; the coach cannot mark one completed or link a completed workout.
pub(crate) async fn add_program(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<WriteResult>)> {
    let (grant, epoch) = coach_grant(&state, &caller, &id).await?;
    let athlete = state.directory.athlete(&id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?;
    not_moving(&athlete)?;
    let request: shapes::ProgramRequest = body_json(&body)?;
    let authorship = coach_authorship(&caller, &grant, j!([]), 1, "active");
    let mut plan = request.plan.as_object().cloned().ok_or_else(|| ApiError::invalid("plan must be an object"))?;
    if plan.contains_key("authorship") {
        return Err(ApiError::invalid("The host writes the authorship"));
    }
    plan.insert("authorship".into(), authorship.clone());
    let plan_id = athleticstandard::ids::new_record_id();
    let plan_data = decode(RecordType::TrainingPlan, &Value::Object(plan))?;
    check_coach_write(&caller, &grant, AccessOperation::Add, &plan_data, None)?;
    let mut sessions = Vec::new();
    for session in request.sessions.iter().flatten() {
        let mut session =
            session.as_object().cloned().ok_or_else(|| ApiError::invalid("each session must be an object"))?;
        for forbidden in ["authorship", "training_plan_id", "completion_status", "completed_workout_session_id"] {
            if session.contains_key(forbidden) {
                return Err(ApiError::invalid(format!("A coach cannot set {forbidden}")));
            }
        }
        session.insert("authorship".into(), authorship.clone());
        session.insert("training_plan_id".into(), j!(plan_id));
        session.insert("completion_status".into(), j!("planned"));
        sessions.push(decode(RecordType::PlannedSession, &Value::Object(session))?);
    }
    let actor = coach_actor(&caller, &grant)?;
    let receipt = receipt(&state, &caller, "add_program", idempotency_key(&headers)?, &body);
    let result = write_with_receipt(&state, &id, Some(epoch), receipt, Vec::new(), move |_| {
        let mut creates =
            vec![NewRecord { record_id: Some(plan_id.clone()), ..NewRecord::new(plan_data.clone(), actor.clone()) }];
        creates.extend(sessions.iter().map(|session| NewRecord::new(session.clone(), actor.clone())));
        Ok(Changes { creates, ..Changes::default() })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names<T: serde::Serialize + Default>() -> Vec<String> {
        let value = serde_json::to_value(T::default()).unwrap();
        value.as_object().unwrap().keys().cloned().collect()
    }

    fn listed(path: &str) -> Vec<String> {
        crate::operations::routes()
            .into_iter()
            .find(|route| route.operation.method == "GET" && route.operation.path == path)
            .unwrap()
            .operation
            .query
            .iter()
            .map(|query| query.name.to_string())
            .collect()
    }

    #[test]
    fn the_retry_rule_matches_the_operation_table() {
        // The rule applies only to writes; reads change nothing.
        for route in crate::operations::routes().into_iter().filter(|route| route.operation.method != "GET") {
            let operation = route.operation;
            let example = operation.path.replace("{id}", "ath_00000000000000000000000000000000");
            assert_eq!(
                not_remembered(&example),
                operation.key == crate::operations::Key::NotRemembered,
                "{} {}",
                operation.method,
                operation.path
            );
        }
    }

    #[test]
    fn the_described_query_parameters_are_the_ones_read() {
        assert_eq!(names::<Since>(), listed("/v1/athletes/{id}/changes"));
        assert_eq!(names::<ListQuery>(), listed("/v1/athletes/{id}/records"));
        assert_eq!(names::<WorkoutQuery>(), listed("/v1/athletes/{id}/workouts"));
        assert_eq!(names::<crate::access_routes::SharedQuery>(), listed("/v1/athletes/{id}/shared/records"));
        assert_eq!(names::<crate::access_routes::LogQuery>(), listed("/v1/athletes/{id}/access-log"));
    }
}
