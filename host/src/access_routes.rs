//! The 3.2.0 access routes (D339–D348): what a coach, an app, or a service reads
//! and writes through the core filter, data freshness, service grants, app
//! approvals, the yearly review, the access log, notices, and guardians.

use athleticstandard::access::{
    self as access_rules, AccessOperation, Category, CategoryPermission, DetailLevel, Filter, RecipientKind,
};
use athleticstandard::json;
use athleticstandard::model::BecameKnownAtBasis;
use athleticstandard::model::{RecordActor, RecordData, RecordType};
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::write::StaleStyle;
use athleticstandard::store::{Changes, Correction, Deletion, ExtensionsUpdate, NewRecord};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use serde_json::{json as j, Value};

use crate::api::{
    body_json, check_access, coach_actor, coach_authorship, controller, controller_reads, directory_error,
    idempotency_key, log_reads, not_moving, owner, receipt, relation, shown_records, with_default_window,
    write_with_receipt, AppState, Caller, Relation, Shared, StoreLookup,
};
use crate::directory::{now, valid_client_id, Approval, Grant, MainChange, CLIENT_ID_LIMIT, UNUSED_APPS_PER_RECORD};
use crate::error::{ApiError, ApiResult};
use crate::shapes::{self, AppView, GrantView, WriteResult};

// ---- Guardians and reviews ----------------------------------------------------------

/// End every guardianship whose day of control has come, and tell the athlete
/// what was set up (D346). Every route that changes or reads sharing settings
/// calls it first.
pub async fn pass_control(state: &AppState, id: &str) -> ApiResult<()> {
    let today = now()[..10].to_string();
    let passed = state.directory.end_passed_guardianships(id, &today).await.map_err(directory_error)?;
    if passed.is_empty() {
        return Ok(());
    }
    let grants = state.directory.grants_for_athlete(id).await.map_err(directory_error)?;
    let apps = state.directory.apps(id).await.map_err(directory_error)?;
    let mut lines: Vec<String> = grants
        .iter()
        .filter(|grant| grant.revoked_at.is_none())
        .map(|grant| {
            let who = grant.coach_label.clone().unwrap_or_else(|| grant.client_id.clone());
            let categories: Vec<&str> = grant.access.iter().map(|permission| permission.category.as_str()).collect();
            format!("{} {who} can see {}", grant.recipient_kind.as_str(), categories.join(", "))
        })
        .collect();
    lines.extend(apps.iter().filter(|app| app.disconnected_at.is_none()).map(|app| {
        if app.main {
            format!("app {} has the whole record", app.client_id)
        } else {
            let categories: Vec<&str> =
                app.access.iter().flatten().map(|permission| permission.category.as_str()).collect();
            format!("app {} can see {}", app.client_id, categories.join(", "))
        }
    }));
    let detail = if lines.is_empty() {
        "Control of who can see your record passed to you. Nobody else can see it.".to_string()
    } else {
        format!("Control of who can see your record passed to you. Set up so far: {}.", lines.join("; "))
    };
    state.directory.add_notice(id, "guardian_control_passed", "host", None, &detail).await.map_err(directory_error)
}

/// When the yearly access review is due: one year after the last review, or after
/// the oldest access still in force (D345).
pub async fn review_due_at(state: &AppState, id: &str) -> ApiResult<String> {
    let last = state.directory.last_review(id).await.map_err(directory_error)?;
    let base = match last {
        Some(last) => last,
        None => {
            let grants = state.directory.grants_for_athlete(id).await.map_err(directory_error)?;
            let apps = state.directory.apps(id).await.map_err(directory_error)?;
            let athlete =
                state.directory.athlete(id).await.map_err(directory_error)?.ok_or_else(ApiError::not_found)?;
            grants
                .iter()
                .filter(|grant| grant.revoked_at.is_none())
                .map(|grant| grant.created_at.clone())
                .chain(
                    apps.iter()
                        .filter(|app| !app.main && app.access.is_some())
                        .filter_map(|app| app.approved_at.clone()),
                )
                .min()
                .unwrap_or(athlete.created_at)
        }
    };
    let base = chrono::DateTime::parse_from_rfc3339(&base)
        .map(|time| time.with_timezone(&chrono::Utc))
        .unwrap_or_else(|_| chrono::Utc::now());
    Ok((base + chrono::Duration::days(365)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

pub(crate) async fn access_review(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::AccessReview>> {
    controller_reads(&state, &caller, &id).await?;
    let grants = state.directory.grants_for_athlete(&id).await.map_err(directory_error)?;
    let apps = state.directory.apps(&id).await.map_err(directory_error)?;
    Ok(Json(shapes::AccessReview {
        due_at: review_due_at(&state, &id).await?,
        reviewed_at: state.directory.last_review(&id).await.map_err(directory_error)?,
        grants: grants.iter().filter(|grant| grant.revoked_at.is_none()).map(GrantView::from).collect(),
        apps: apps
            .iter()
            .filter(|app| app.disconnected_at.is_none())
            .map(|app| AppView::new(app, &caller.client_id))
            .collect(),
    }))
}

/// Mark the yearly review done, removing anyone named in the same request (D345).
pub(crate) async fn complete_review(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Json<shapes::AccessReview>> {
    controller(&state, &caller, &id).await?;
    let request: shapes::AccessReviewRequest = if body.is_empty() {
        shapes::AccessReviewRequest { revoke_grants: None, disconnect_apps: None }
    } else {
        body_json(&body)?
    };
    let mut changed = false;
    for grant_id in request.revoke_grants.iter().flatten() {
        changed |= state.directory.revoke(&id, grant_id).await.map_err(directory_error)?;
    }
    for client_id in request.disconnect_apps.iter().flatten() {
        if let crate::directory::Disconnection::LastApp =
            state.directory.disconnect_app(&id, client_id).await.map_err(directory_error)?
        {
            return Err(ApiError::refused(format!(
                "{client_id} is the only connected main app that has used this record, so it stays connected"
            )));
        }
        changed = true;
    }
    if changed {
        state.storage.raise_access_epoch(&id).await?;
    }
    state.directory.mark_reviewed(&id).await.map_err(directory_error)?;
    access_review(State(state), caller, Path(id)).await
}

/// Query parameters. Their names are listed in `operations.rs`; a test checks them.
#[derive(Deserialize, serde::Serialize, Default)]
pub(crate) struct LogQuery {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
}

pub(crate) async fn access_log(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<LogQuery>,
) -> ApiResult<Json<shapes::AccessLog>> {
    controller_reads(&state, &caller, &id).await?;
    let to = query.to.unwrap_or_else(|| now()[..10].to_string());
    let from =
        query.from.unwrap_or_else(|| (chrono::Utc::now() - chrono::Duration::days(90)).format("%Y-%m-%d").to_string());
    let entries = state.directory.access_log(&id, &from, &to).await.map_err(directory_error)?;
    Ok(Json(shapes::AccessLog {
        entries: entries
            .into_iter()
            .map(|entry| shapes::AccessLogEntryView {
                recipient_kind: entry.recipient_kind,
                recipient_id: entry.recipient_id,
                client_id: entry.client_id,
                category: entry.category,
                day: entry.day,
                reads: entry.reads.max(0) as u64,
                last_read_at: entry.last_read_at,
            })
            .collect(),
    }))
}

pub(crate) async fn notices(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::Notices>> {
    controller_reads(&state, &caller, &id).await?;
    let notices = state.directory.notices(&id).await.map_err(directory_error)?;
    Ok(Json(shapes::Notices {
        notices: notices
            .into_iter()
            .map(|notice| shapes::NoticeView {
                notice_id: notice.notice_id,
                kind: notice.kind,
                actor: notice.actor,
                record_id: notice.record_id,
                revision: notice.revision.map(|revision| revision.max(0) as u64),
                detail: notice.detail,
                created_at: notice.created_at,
            })
            .collect(),
    }))
}

/// Invite a guardian (D346). The birth date is used once, to work out the day
/// control passes to the athlete.
pub(crate) async fn create_guardian_invitation(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<shapes::GuardianInvitation>)> {
    owner(&state, &caller, &id).await?;
    let request: shapes::GuardianInvitationRequest = body_json(&body)?;
    let birth = chrono::NaiveDate::parse_from_str(&request.birth_date, "%Y-%m-%d")
        .map_err(|_| ApiError::invalid("birth_date must be a calendar day, YYYY-MM-DD"))?;
    let passes = birth
        .checked_add_months(chrono::Months::new(state.config.guardian_age * 12))
        .ok_or_else(|| ApiError::invalid("birth_date is out of range"))?
        .format("%Y-%m-%d")
        .to_string();
    if passes.as_str() <= &now()[..10] {
        return Err(ApiError::refused(format!(
            "The athlete has reached this host's age of control ({}), so a guardian cannot be named",
            state.config.guardian_age
        )));
    }
    let offer = state
        .directory
        .create_guardian_invitation(
            &id,
            &passes,
            &caller.principal.principal_id,
            request.valid_seconds.unwrap_or(7 * 24 * 3600).clamp(60, 30 * 24 * 3600),
        )
        .await
        .map_err(directory_error)?;
    Ok((
        StatusCode::CREATED,
        Json(shapes::GuardianInvitation { code: offer.code, expires_at: offer.expires_at, control_passes_on: passes }),
    ))
}

fn guardian_view(guardian: &crate::directory::Guardian) -> shapes::GuardianView {
    shapes::GuardianView {
        athlete_id: guardian.resource_id.clone(),
        guardian_principal_id: guardian.guardian_principal_id.clone(),
        control_passes_on: guardian.control_passes_on.clone(),
        created_at: guardian.created_at.clone(),
        ended_at: guardian.ended_at.clone(),
    }
}

pub(crate) async fn accept_guardian_invitation(
    State(state): State<Shared>,
    caller: Caller,
    body: Bytes,
) -> ApiResult<Json<shapes::GuardianView>> {
    if caller.service {
        return Err(ApiError::permission_denied("A service cannot be a guardian"));
    }
    let request: shapes::AcceptOfferRequest = body_json(&body)?;
    let guardian = state
        .directory
        .accept_guardian_invitation(&request.code, &caller.principal.principal_id)
        .await
        .map_err(directory_error)?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(guardian_view(&guardian)))
}

pub(crate) async fn list_guardians(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::GuardianList>> {
    controller_reads(&state, &caller, &id).await?;
    let guardians = state.directory.guardians(&id).await.map_err(directory_error)?;
    Ok(Json(shapes::GuardianList { guardians: guardians.iter().map(guardian_view).collect() }))
}

// ---- Apps (D343) -----------------------------------------------------------------------

/// The calling app asks for categories. The athlete approves or trims the list
/// from a main app. Private categories are never offered to an app.
pub(crate) async fn request_app_access(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Json<AppView>> {
    match relation(&state, &caller, &id).await? {
        Relation::Owner(_) | Relation::OwnerApp(..) => {}
        _ => return Err(ApiError::permission_denied("Only the athlete's own app can ask for access")),
    }
    let request: shapes::AppAccessRequest = body_json(&body)?;
    for permission in &request.access {
        access_rules::check_permission(RecipientKind::App, permission).map_err(ApiError::refused)?;
    }
    let app = state
        .directory
        .request_app_access(&id, &caller.client_id, &request.access)
        .await
        .map_err(directory_error)?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(AppView::new(&app, &caller.client_id)))
}

/// The checks for an app the record does not list yet, before the athlete
/// approves it ahead of its first use. No sign-in has shown that the app exists,
/// so the host refuses what it never treats as one of the athlete's apps.
///
/// Text that cannot be a client ID, and a client ID this host does not accept,
/// get `404 not_found`. Every app route already answers 404 for an app the host
/// cannot know, as it does for a malformed athlete ID. A client the host knows to
/// be something else, a service or its own pages, gets `422 refused`, because a
/// rule refuses it.
async fn check_app_ahead(state: &AppState, id: &str, client_id: &str) -> ApiResult<()> {
    if state.directory.app(id, client_id).await.map_err(directory_error)?.is_some() {
        return Ok(());
    }
    if !valid_client_id(client_id) {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            format!(
                "No app can have this client ID. A client ID is 1 to {CLIENT_ID_LIMIT} characters, with no control characters and no spaces at either end"
            ),
        ));
    }
    let sign_in = &state.config.sign_in;
    // A service is never an owner (D344), so it is never one of the athlete's apps.
    if sign_in.service_clients.iter().any(|service| service == client_id) {
        return Err(ApiError::refused(format!(
            "{client_id} is a service. A service adds data with a service grant, and is never one of the athlete's apps"
        )));
    }
    // The host's own pages sign the athlete in to approve chat apps, and never
    // open a record as an app.
    if state.config.connector.as_ref().is_some_and(|connector| connector.pages_client_id == client_id) {
        return Err(ApiError::refused(format!(
            "{client_id} is the client ID of this host's own sign-in pages. The pages never open a record as an app"
        )));
    }
    if !sign_in.allowed_clients.is_empty() && !sign_in.allowed_clients.iter().any(|allowed| allowed == client_id) {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            format!(
                "This host does not accept sign-ins from {client_id}, so it cannot be approved. The host's operator lists the apps it accepts"
            ),
        ));
    }
    Ok(())
}

fn too_many_unused() -> ApiError {
    ApiError::refused(format!(
        "This record already lists {UNUSED_APPS_PER_RECORD} apps that have never used it, the most it can hold. Open the record in the new app first, then approve the app"
    ))
}

/// Approve what an app may see and do (D343). The app may not have used the
/// record yet: the athlete can approve it ahead, so its first use reads what the
/// athlete chose.
pub(crate) async fn approve_app(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, client_id)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<Json<AppView>> {
    controller(&state, &caller, &id).await?;
    let request: shapes::AppApprovalRequest = body_json(&body)?;
    let access = access_rules::merge_permissions(with_default_window(request.access.clone()));
    check_access(RecipientKind::App, &access, None, request.confirm_restricted.as_deref().unwrap_or_default())?;
    check_app_ahead(&state, &id, &client_id).await?;
    let app = match state.directory.approve_app(&id, &client_id, &access).await.map_err(directory_error)? {
        Approval::Done(app) => app,
        Approval::TooManyUnused => return Err(too_many_unused()),
    };
    state.storage.raise_access_epoch(&id).await?;
    Ok(Json(AppView::new(&app, &caller.client_id)))
}

/// Mark an app as a main app, or remove the mark (D343). Marking works ahead
/// too, for an app that has not used the record yet, so its first use gets the
/// whole record.
async fn set_main(state: &AppState, caller: &Caller, id: &str, client_id: &str, main: bool) -> ApiResult<AppView> {
    controller(state, caller, id).await?;
    if main {
        check_app_ahead(state, id, client_id).await?;
    }
    let app = match state.directory.set_app_main(id, client_id, main).await.map_err(directory_error)? {
        MainChange::Done(app) => app,
        MainChange::Unknown => return Err(ApiError::not_found()),
        MainChange::LastApp => {
            return Err(ApiError::refused(
                "This is the only connected main app that has used this record. Make another app a main app, and use that app with this record once, before removing this mark",
            ))
        }
        MainChange::Disconnected => {
            return Err(ApiError::refused(
                "This app is disconnected from this record. Connect it again first, then make it a main app",
            ))
        }
        MainChange::TooManyUnused => return Err(too_many_unused()),
    };
    if !main {
        state.storage.raise_access_epoch(id).await?;
    }
    Ok(AppView::new(&app, &caller.client_id))
}

pub(crate) async fn make_main(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, client_id)): Path<(String, String)>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(set_main(&state, &caller, &id, &client_id, true).await?))
}

pub(crate) async fn unmake_main(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, client_id)): Path<(String, String)>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(set_main(&state, &caller, &id, &client_id, false).await?))
}

// ---- Services (D344) ---------------------------------------------------------------------

/// Grant a service: add measured data in some categories, for the providers it
/// names. Garmin needs a service that serves this athlete only (D354).
pub(crate) async fn create_service_grant(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<GrantView>)> {
    let (_, actor) = controller(&state, &caller, &id).await?;
    let request: shapes::ServiceGrantRequest = body_json(&body)?;
    if !state.config.sign_in.service_clients.contains(&request.client_id) {
        return Err(ApiError::invalid(format!("{} is not a service this host knows", request.client_id)));
    }
    if request.providers.is_empty() {
        return Err(ApiError::invalid("Name at least one provider the service fetches"));
    }
    if request.providers.iter().any(|provider| provider == "garmin") && request.single_athlete != Some(true) {
        return Err(ApiError::refused(
            "Garmin's personal-key terms allow a service only when it serves this athlete alone; set single_athlete",
        ));
    }
    for permission in &request.access {
        if permission.operations.contains(&AccessOperation::Read) {
            return Err(ApiError::refused("A service reads only data freshness, so it is not given read"));
        }
    }
    let mut access = request.access.clone();
    access.push(CategoryPermission {
        category: Category::DataFreshness,
        detail: DetailLevel::Status,
        operations: vec![AccessOperation::Read],
        window_start: None,
        window_end: None,
        ends_at: None,
    });
    let access = access_rules::merge_permissions(access);
    // A service adds data and reads none of it, so a restricted category needs
    // no separate confirmation.
    check_access(RecipientKind::Service, &access, None, Category::ALL)?;
    let issuer = state.verifier.issuer().to_string();
    let service = state
        .directory
        .principal(&issuer, &request.client_id, request.label.as_deref())
        .await
        .map_err(directory_error)?;
    let grant = state
        .directory
        .create_service_grant(
            &id,
            &service,
            &request.client_id,
            &access,
            &request.providers,
            request.single_athlete.unwrap_or(false),
            request.label.as_deref(),
            &actor,
        )
        .await
        .map_err(directory_error)?;
    Ok((StatusCode::CREATED, Json(GrantView::from(&grant))))
}

pub(crate) async fn list_service_grants(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::ServiceGrantList>> {
    controller_reads(&state, &caller, &id).await?;
    let grants = state.directory.service_grants(&id).await.map_err(directory_error)?;
    Ok(Json(shapes::ServiceGrantList { grants: grants.iter().map(GrantView::from).collect() }))
}

/// A service says how one provider connection stands (D344).
pub(crate) async fn set_connection(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, provider)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<Json<shapes::ConnectionView>> {
    let Relation::Service(_, grant) = relation(&state, &caller, &id).await? else {
        return Err(ApiError::permission_denied("Only a service reports its connections"));
    };
    if !grant.providers.contains(&provider) {
        return Err(ApiError::refused(format!("This service's grant does not name {provider}")));
    }
    let request: shapes::ConnectionStatusRequest = body_json(&body)?;
    state
        .directory
        .set_connection_status(&id, &grant.grant_id, &provider, &request.state, request.reason.as_deref())
        .await
        .map_err(directory_error)?;
    Ok(Json(shapes::ConnectionView { provider, state: request.state, reason: request.reason, updated_at: now() }))
}

// ---- What the caller may see -------------------------------------------------------------

pub(crate) async fn my_access(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::MyAccess>> {
    let relation = relation(&state, &caller, &id).await?;
    let description = relation.description(&caller);
    Ok(Json(shapes::MyAccess {
        role: relation.role().to_string(),
        recipient_kind: (!description.is_full()).then_some(description.recipient_kind),
        full: description.is_full(),
        permissions: description.permissions.clone(),
        ends_at: description.ends_at.clone(),
    }))
}

/// `data_freshness`: when each category the caller may see last arrived, and how
/// each provider connection stands. No device names (D339, D343, D344).
pub(crate) async fn freshness(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<shapes::Freshness>> {
    let relation = relation(&state, &caller, &id).await?;
    if let Relation::Guardian(..) = relation {
        return Err(ApiError::permission_denied("A guardian manages who can see the record and reads none of it"));
    }
    let description = relation.description(&caller);
    let now_text = now();
    let held: Vec<Category> = Category::ALL
        .iter()
        .copied()
        .filter(|category| {
            description.is_full()
                || description.reads(*category, DetailLevel::Status, None, &now_text)
                || description.allows(*category, AccessOperation::Add, &now_text)
        })
        .filter(|category| *category != Category::DataFreshness)
        .collect();
    let connections_shown = description.is_full()
        || matches!(relation, Relation::OwnerApp(..) | Relation::Service(..))
        || description.reads(Category::DataFreshness, DetailLevel::Status, None, &now_text);
    let wanted = held.clone();
    let arrivals = state
        .storage
        .read(&id, move |store| {
            let mut latest: std::collections::BTreeMap<Category, String> = std::collections::BTreeMap::new();
            for record_type in RecordType::ALL {
                if *record_type == RecordType::MeasurementSample {
                    continue;
                }
                for record in store.list_records(&ListOptions {
                    record_type: Some(*record_type),
                    include_deleted: false,
                    limit: 10_000,
                })? {
                    let value = record.to_value();
                    let Some(category) = access_rules::record_class(*record_type, &value["data"]).category() else {
                        continue;
                    };
                    if !wanted.contains(&category) {
                        continue;
                    }
                    if let Some(arrival) = access_rules::record_arrival(&value) {
                        let entry = latest.entry(category).or_default();
                        if arrival > *entry {
                            *entry = arrival;
                        }
                    }
                }
            }
            Ok(latest)
        })
        .await?;
    let connections = if connections_shown {
        state
            .directory
            .connection_statuses(&id)
            .await
            .map_err(directory_error)?
            .into_iter()
            .map(|status| shapes::ConnectionView {
                provider: status.provider,
                state: status.state,
                reason: status.reason,
                updated_at: status.updated_at,
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(Json(shapes::Freshness {
        categories: held
            .into_iter()
            .map(|category| shapes::CategoryFreshness { category, last_arrived_at: arrivals.get(&category).cloned() })
            .collect(),
        connections,
    }))
}

// ---- Shared reads ------------------------------------------------------------------------

/// Query parameters. Their names are listed in `operations.rs`; a test checks them.
#[derive(Deserialize, serde::Serialize, Default)]
pub(crate) struct SharedQuery {
    #[serde(default)]
    record_type: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    after: Option<String>,
}

/// The records the caller may see, filtered by the core (D340), oldest first.
pub(crate) async fn shared_records(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<SharedQuery>,
) -> ApiResult<Json<shapes::SharedRecordList>> {
    let relation = relation(&state, &caller, &id).await?;
    let description = relation.description(&caller);
    let types: Vec<RecordType> = match &query.record_type {
        Some(name) => {
            vec![RecordType::parse(name).ok_or_else(|| ApiError::invalid(format!("Unknown record type: {name}")))?]
        }
        None => Vec::new(),
    };
    let limit = query.limit.unwrap_or(state.config.limits.page_size).clamp(1, state.config.limits.page_size) as usize;
    let (records, categories) =
        state.storage.read(&id, move |store| shown_records(store, &description, &types)).await?;
    let key = |record: &Value| {
        format!(
            "{}~{}",
            record["created_at"].as_str().unwrap_or_default(),
            record["record_id"].as_str().unwrap_or_default()
        )
    };
    let start = match &query.after {
        None => 0,
        Some(after) => {
            if !after.contains('~') {
                return Err(ApiError::invalid("`after` must be a `next` value from an earlier page"));
            }
            records.iter().position(|record| key(record).as_str() > after.as_str()).unwrap_or(records.len())
        }
    };
    let page: Vec<Value> = records.iter().skip(start).take(limit).cloned().collect();
    let next = (start + page.len() < records.len()).then(|| page.last().map(key)).flatten();
    if !page.is_empty() {
        log_reads(&state, &caller, &relation, &id, &categories).await?;
    }
    Ok(Json(shapes::SharedRecordList { records: page, next }))
}

/// One record the caller may see, with its revisions, each filtered.
pub(crate) async fn shared_record(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::SharedRecord>> {
    let relation = relation(&state, &caller, &id).await?;
    let description = relation.description(&caller);
    let found = state
        .storage
        .read(&id, move |store| {
            let Some(record) = store.get_record(&record_id)? else { return Ok(None) };
            let now = now();
            let lookup = StoreLookup(store);
            let filter = Filter::new(&description, &now, &lookup);
            let value = record.to_value();
            let Some(shown) = filter.record(&value) else { return Ok(None) };
            let categories = filter.categories_of(&value);
            let revisions: Vec<Value> = store
                .revisions(&record_id)?
                .iter()
                .filter_map(|revision| filter.record(&revision.to_value()))
                .collect();
            Ok(Some((shown, revisions, categories)))
        })
        .await?;
    let (record, revisions, categories) = found.ok_or_else(ApiError::not_found)?;
    log_reads(&state, &caller, &relation, &id, &categories).await?;
    Ok(Json(shapes::SharedRecord { record, revisions }))
}

/// A recording's readings, when the caller may see the recording (D340).
pub(crate) async fn shared_recording(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
) -> ApiResult<Json<shapes::RecordingReadings>> {
    let relation = relation(&state, &caller, &id).await?;
    let description = relation.description(&caller);
    let found = state
        .storage
        .read(&id, move |store| {
            let Some(record) = store.get_record(&record_id)? else { return Ok(None) };
            let RecordData::DeviceRecording(data) = &record.data else { return Ok(None) };
            let now = now();
            let lookup = StoreLookup(store);
            let filter = Filter::new(&description, &now, &lookup);
            let value = record.to_value();
            if filter.record(&value).is_none() {
                return Ok(None);
            }
            let categories = filter.categories_of(&value);
            let readings = store.recording_readings(&record_id, None)?;
            let blocks = athleticstandard::model::BlockReadings::from_readings(&readings);
            Ok(Some((
                shapes::RecordingReadings {
                    record_id: record.record_id.clone(),
                    revision: record.current_revision,
                    start_at: data.start_at.clone(),
                    offsets_ms: blocks.offsets_ms,
                    values: blocks.values,
                },
                categories,
            )))
        })
        .await?;
    let (readings, categories) = found.ok_or_else(ApiError::not_found)?;
    log_reads(&state, &caller, &relation, &id, &categories).await?;
    Ok(Json(readings))
}

// ---- Shared writes -----------------------------------------------------------------------

/// Who a write is recorded as, and the data with the host's authorship for a
/// coach (D255, D347).
struct Writer {
    relation: Relation,
    actor: RecordActor,
    epoch: u64,
}

async fn writer(state: &AppState, caller: &Caller, id: &str, tool_version: Option<&str>) -> ApiResult<Writer> {
    relation(state, caller, id).await?;
    // Read the epoch before the check that decides (D262).
    let epoch = state.storage.access_epoch(id).await?;
    let relation = relation(state, caller, id).await?;
    not_moving(relation.athlete())?;
    let actor = match &relation {
        Relation::Owner(_) | Relation::OwnerApp(..) => RecordActor::Athlete,
        Relation::Coach(_, grant) => coach_actor(caller, grant)?,
        Relation::Service(..) => {
            let version =
                tool_version.ok_or_else(|| ApiError::invalid("A service names its program version in tool_version"))?;
            serde_json::from_value(j!({ "author_type": "tool", "tool": caller.client_id, "tool_version": version }))
                .map_err(|error| ApiError::invalid(format!("tool_version is not usable: {error}")))?
        }
        Relation::Guardian(..) => {
            return Err(ApiError::permission_denied("A guardian manages who can see the record and writes none of it"))
        }
    };
    Ok(Writer { relation, actor, epoch })
}

/// The coach's data with the authorship the host writes. A coach may give only
/// `authorship.evidence`.
fn with_coach_authorship(
    caller: &Caller,
    grant: &Grant,
    data: &Value,
    content_version: u64,
    status: &str,
) -> ApiResult<Value> {
    let mut data = data.as_object().cloned().ok_or_else(|| ApiError::invalid("data must be an object"))?;
    let evidence = match data.remove("authorship") {
        None => j!([]),
        Some(Value::Object(given)) => {
            if given.keys().any(|key| key != "evidence") {
                return Err(ApiError::invalid("The host writes the authorship; give only authorship.evidence"));
            }
            given.get("evidence").cloned().unwrap_or(j!([]))
        }
        Some(_) => return Err(ApiError::invalid("authorship must be an object")),
    };
    data.insert("authorship".into(), coach_authorship(caller, grant, evidence, content_version, status));
    Ok(Value::Object(data))
}

/// A coach writes only the record types D255 lists.
fn coach_writes(record_type: RecordType) -> ApiResult<()> {
    if access_rules::COACH_RECORD_TYPES.contains(&record_type) {
        Ok(())
    } else {
        Err(ApiError::permission_denied(format!(
            "a coach writes coaching notes, plans, sessions, approvals, events, intensity references, and nutrition targets, not a {record_type}"
        )))
    }
}

fn decode_data(record_type: RecordType, data: &Value) -> ApiResult<RecordData> {
    let parsed = json::parse(&data.to_string()).map_err(|error| ApiError::invalid(error.to_string()))?;
    RecordData::decode(record_type, &parsed).map_err(|error| ApiError::invalid(error.to_string()))
}

fn check(
    writer: &Writer,
    caller: &Caller,
    operation: AccessOperation,
    data: &RecordData,
    existing: Option<&RecordData>,
) -> ApiResult<()> {
    let description = writer.relation.description(caller);
    access_rules::check_write(
        &description,
        operation,
        data.record_type(),
        &data.to_value(),
        existing.map(RecordData::to_value).as_ref(),
        &now(),
    )
    .map_err(ApiError::permission_denied)
}

/// Add a record as a coach, an app, or a service (D343, D344, D347).
pub(crate) async fn add_shared(
    State(state): State<Shared>,
    caller: Caller,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<WriteResult>)> {
    let request: shapes::SharedRecordRequest = body_json(&body)?;
    let writer = writer(&state, &caller, &id, request.tool_version.as_deref()).await?;
    let data = match &writer.relation {
        Relation::Coach(_, grant) => {
            coach_writes(request.record_type)?;
            with_coach_authorship(&caller, grant, &request.data, 1, "active")?
        }
        _ => request.data.clone(),
    };
    let record = decode_data(request.record_type, &data)?;
    check(&writer, &caller, AccessOperation::Add, &record, None)?;
    // An app links what it adds only to records it can see, so the answer
    // never says whether a hidden record exists (D409).
    if let Relation::OwnerApp(..) = &writer.relation {
        let description = writer.relation.description(&caller);
        let (record_type, value, at) = (record.record_type(), record.to_value(), now());
        state
            .storage
            .read(&id, move |store| {
                Ok(access_rules::check_added_links(&description, record_type, &value, &at, &StoreLookup(store)))
            })
            .await?
            .map_err(ApiError::permission_denied)?;
    }
    let receipt = receipt(&state, &caller, "add_shared_record", idempotency_key(&headers)?, &body);
    let actor = writer.actor.clone();
    let record_id = request.record_id.clone();
    let result = write_with_receipt(&state, &id, Some(writer.epoch), receipt, Vec::new(), move |_| {
        Ok(Changes {
            creates: vec![NewRecord { record_id: record_id.clone(), ..NewRecord::new(record.clone(), actor.clone()) }],
            ..Changes::default()
        })
    })
    .await?;
    if let Relation::Service(_, grant) = &writer.relation {
        let ids: Vec<String> = result.records.iter().map(|written| written.record_id.clone()).collect();
        state.directory.note_service_records(&id, &grant.grant_id, &ids).await.map_err(directory_error)?;
    }
    Ok((StatusCode::CREATED, Json(result)))
}

/// The current record a recipient names, if it exists and is not deleted.
async fn existing(state: &AppState, id: &str, record_id: &str) -> ApiResult<athleticstandard::model::CurrentRecord> {
    let lookup = record_id.to_string();
    state
        .storage
        .read(id, move |store| store.get_record(&lookup))
        .await?
        .filter(|record| !record.is_deleted)
        .ok_or_else(ApiError::not_found)
}

/// A service changes or deletes only records it added (D344).
async fn service_owns(state: &AppState, writer: &Writer, id: &str, record_id: &str) -> ApiResult<()> {
    if let Relation::Service(_, grant) = &writer.relation {
        if !state.directory.service_added(id, &grant.grant_id, record_id).await.map_err(directory_error)? {
            return Err(ApiError::permission_denied("A service changes or deletes only records it added"));
        }
    }
    Ok(())
}

/// Tell the owner a coach changed or withdrew a record (D347).
async fn tell_owner(
    state: &AppState,
    writer: &Writer,
    id: &str,
    kind: &str,
    record_id: &str,
    result: &WriteResult,
) -> ApiResult<()> {
    if let (Relation::Coach(_, grant), RecordActor::Coach { coach, .. }) = (&writer.relation, &writer.actor) {
        let revision =
            result.records.iter().find(|written| written.record_id == record_id).map_or(0, |written| written.revision);
        let detail = match kind {
            "coach_withdrew" => format!("{coach} withdrew a record they wrote. Every version is kept."),
            _ => format!("{coach} changed a record they wrote. Every version is kept."),
        };
        let _ = grant;
        state
            .directory
            .add_notice(id, kind, coach, Some((record_id, revision)), &detail)
            .await
            .map_err(directory_error)?;
    }
    Ok(())
}

/// Change a record: a coach changes only what they wrote; a service only what it
/// added; an app within its categories, keeping what it cannot read (D343, D344,
/// D347, D374).
pub(crate) async fn change_shared(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<WriteResult>> {
    let request: shapes::SharedCorrectionRequest = body_json(&body)?;
    let writer = writer(&state, &caller, &id, request.tool_version.as_deref()).await?;
    let current = existing(&state, &id, &record_id).await?;
    service_owns(&state, &writer, &id, &record_id).await?;
    let description = writer.relation.description(&caller);
    // An app changes only a record it can see. Any other gets the answer a
    // missing record gets, before the data is checked, so a refused body does
    // not tell the app the record exists (D409).
    if matches!(writer.relation, Relation::OwnerApp(..)) {
        let (shown_to, seen, at) = (description.clone(), current.to_value(), now());
        let shown = state
            .storage
            .read(&id, move |store| Ok(Filter::new(&shown_to, &at, &StoreLookup(store)).shows_record(&seen)))
            .await?;
        if !shown {
            return Err(ApiError::not_found());
        }
    }
    let data = match &writer.relation {
        Relation::Coach(_, grant) => {
            coach_writes(current.record_type())?;
            let version = current.data.authorship().map_or(1, |authorship| authorship.content_version + 1);
            with_coach_authorship(&caller, grant, &request.data, version, "active")?
        }
        _ => request.data.clone(),
    };
    // Any other value would be merged as an empty record, and the change would
    // erase every part the app can see.
    if !data.is_object() {
        return Err(ApiError::invalid("data must be a complete record data object"));
    }
    // An app's change keeps the parts the app cannot read, including links to
    // records it cannot see (D374). They go back before the data is read as a
    // record, because an app cannot send a required part it cannot read, such
    // as a meal's description. The lookup reads the linked records from the
    // same store.
    let record_type = current.record_type();
    // A misspelled name, or a value of the wrong kind, is invalid data. It is
    // refused here, in the decoder's words, so the merge does not report it as
    // a part the app cannot read.
    access_rules::check_sent_shape(&description, record_type, &data).map_err(ApiError::invalid)?;
    let stored = current.data.to_value();
    let at = now();
    let kept = state
        .storage
        .read(&id, move |store| {
            Ok(access_rules::keep_unread_parts(&description, record_type, &data, &stored, &at, &StoreLookup(store)))
        })
        .await?
        .map_err(ApiError::permission_denied)?;
    let record = decode_data(record_type, &kept)?;
    check(&writer, &caller, AccessOperation::Change, &record, Some(&current.data))?;
    let receipt = receipt(&state, &caller, "change_shared_record", idempotency_key(&headers)?, &body);
    let actor = writer.actor.clone();
    let target = record_id.clone();
    let expected = request.expected_revision;
    let result = write_with_receipt(&state, &id, Some(writer.epoch), receipt, Vec::new(), move |_| {
        Ok(Changes {
            corrections: vec![Correction {
                record_id: target.clone(),
                expected_revision: expected,
                data: record.clone(),
                extensions: ExtensionsUpdate::Keep,
                changed_by: actor.clone(),
                became_known_at: None,
                became_known_at_basis: BecameKnownAtBasis::LocalWrite,
                stale_style: StaleStyle::Revision,
            }],
            ..Changes::default()
        })
    })
    .await?;
    tell_owner(&state, &writer, &id, "coach_changed", &record_id, &result).await?;
    Ok(Json(result))
}

/// A coach withdraws a record they wrote: a new revision with status
/// `cancelled`. Every version is kept, and the owner is told (D347).
pub(crate) async fn withdraw_shared(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<WriteResult>> {
    let request: shapes::WithdrawalRequest = body_json(&body)?;
    let writer = writer(&state, &caller, &id, None).await?;
    let Relation::Coach(_, grant) = &writer.relation else {
        return Err(ApiError::permission_denied("Only a coach withdraws a record; others correct or delete it"));
    };
    let current = existing(&state, &id, &record_id).await?;
    let mut data = current.data.to_value();
    let authorship =
        current.data.authorship().ok_or_else(|| ApiError::refused("Only an authored record can be withdrawn"))?;
    let evidence = json::to_value(&authorship.evidence);
    data["authorship"] = coach_authorship(&caller, grant, evidence, authorship.content_version + 1, "cancelled");
    let record = decode_data(current.record_type(), &data)?;
    check(&writer, &caller, AccessOperation::Change, &record, Some(&current.data))?;
    let receipt = receipt(&state, &caller, "withdraw_shared_record", idempotency_key(&headers)?, &body);
    let actor = writer.actor.clone();
    let target = record_id.clone();
    let expected = request.expected_revision;
    let result = write_with_receipt(&state, &id, Some(writer.epoch), receipt, Vec::new(), move |_| {
        Ok(Changes {
            corrections: vec![Correction {
                record_id: target.clone(),
                expected_revision: expected,
                data: record.clone(),
                extensions: ExtensionsUpdate::Keep,
                changed_by: actor.clone(),
                became_known_at: None,
                became_known_at_basis: BecameKnownAtBasis::LocalWrite,
                stale_style: StaleStyle::Revision,
            }],
            ..Changes::default()
        })
    })
    .await?;
    tell_owner(&state, &writer, &id, "coach_withdrew", &record_id, &result).await?;
    Ok(Json(result))
}

/// Delete a record: a service deletes only what it added when the provider sends
/// a deletion; an app within its categories. A coach withdraws instead.
pub(crate) async fn delete_shared(
    State(state): State<Shared>,
    caller: Caller,
    Path((id, record_id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<WriteResult>> {
    let request: shapes::SharedDeletionRequest = body_json(&body)?;
    let writer = writer(&state, &caller, &id, request.tool_version.as_deref()).await?;
    let current = existing(&state, &id, &record_id).await?;
    service_owns(&state, &writer, &id, &record_id).await?;
    if let Relation::OwnerApp(..) = &writer.relation {
        // An app deletes only a record it can see, and a deletion takes every
        // part of it, extensions too, so each must be one the app can read
        // and delete (D409).
        let description = writer.relation.description(&caller);
        let (seen, at) = (current.to_value(), now());
        let checked = state
            .storage
            .read(&id, move |store| {
                if !Filter::new(&description, &at, &StoreLookup(store)).shows_record(&seen) {
                    return Ok(None);
                }
                Ok(Some(access_rules::check_deletion(&description, &seen, &at)))
            })
            .await?;
        checked.ok_or_else(ApiError::not_found)?.map_err(ApiError::permission_denied)?;
    } else {
        check(&writer, &caller, AccessOperation::Delete, &current.data, Some(&current.data))?;
    }
    let receipt = receipt(&state, &caller, "delete_shared_record", idempotency_key(&headers)?, &body);
    let actor = writer.actor.clone();
    let target = record_id.clone();
    let result = write_with_receipt(&state, &id, Some(writer.epoch), receipt, Vec::new(), move |_| {
        Ok(Changes {
            deletions: vec![Deletion {
                record_id: target.clone(),
                expected_revision: request.expected_revision,
                deleted_by: actor.clone(),
                deleted_at: None,
            }],
            ..Changes::default()
        })
    })
    .await?;
    Ok(Json(result))
}
