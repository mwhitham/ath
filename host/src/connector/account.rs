//! The athlete's own data on the account page (spec section 15.4): a download
//! of everything the host holds about them, and deleting one record or the
//! whole account.
//!
//! Deleting a record removes its storage, its directory rows, the copies a
//! restore, a migration, or a move kept, and its chat app approvals, consents,
//! and computer links. Its backups go when they are older than the retention
//! setting. A deletion record keeps what was deleted and when, and no health
//! data. The record on the athlete's own computer stays theirs.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::SecondsFormat;
use serde_json::{json, Value};

use super::pages::{checked_form, escape, failed, message, see_other, session, set_cookie, sign_in_address, Form};
use super::{known_records, links, not_running, KnownRecord};
use crate::api::{AppState, Shared};
use crate::directory::Deletion;
use crate::error::{ApiError, ApiResult};

/// When a record deleted now has no backup left.
fn backups_expire_at(state: &AppState) -> String {
    let days = chrono::Duration::days(i64::from(state.config.backup_retention_days));
    (chrono::Utc::now() + days).to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    ApiError::internal("deleting a record", error)
}

/// Delete one record of this person, and keep a deletion record.
pub async fn delete_one(state: &AppState, principal_id: &str, record: &KnownRecord) -> ApiResult<(Deletion, bool)> {
    let athlete_id = record.copy.as_ref().map(|athlete| athlete.resource_id.clone());
    let mut left_on_server = false;
    if let Some(id) = &athlete_id {
        left_on_server = state.storage.delete_record(id).await?.left_on_server;
    }
    if let Some(link) = &record.link {
        let reason = "This record was deleted on the host's account page, so the host links it no more.";
        state.connector.links.close(&link.link_id, links::CLOSE_UNLINKED, reason);
    }
    state
        .directory
        .delete_record_rows(principal_id, athlete_id.as_deref(), Some(&record.database_id))
        .await
        .map_err(internal)?;
    let deletion = state
        .directory
        .record_deletion(
            "record",
            principal_id,
            athlete_id.as_deref(),
            Some(&record.database_id),
            &backups_expire_at(state),
        )
        .await
        .map_err(internal)?;
    Ok((deletion, left_on_server))
}

/// Delete every record of this person, the copies a move kept, and the
/// account, and keep a deletion record.
pub async fn delete_all(state: &AppState, principal_id: &str) -> ApiResult<(Deletion, bool)> {
    let mut left_on_server = false;
    for record in known_records(state, principal_id).await? {
        left_on_server |= delete_one(state, principal_id, &record).await?.1;
    }
    // Records that moved away or are arriving still have a copy and rows here.
    for athlete in state.directory.all_athletes_of(principal_id).await.map_err(internal)? {
        left_on_server |= state.storage.delete_record(&athlete.resource_id).await?.left_on_server;
        state.directory.delete_record_rows(principal_id, Some(&athlete.resource_id), None).await.map_err(internal)?;
    }
    state.directory.delete_account_rows(principal_id).await.map_err(internal)?;
    let deletion = state
        .directory
        .record_deletion("account", principal_id, None, None, &backups_expire_at(state))
        .await
        .map_err(internal)?;
    Ok((deletion, left_on_server))
}

/// The account page's part for the athlete's own data: the download, and a
/// button to delete each record and the whole account.
pub(crate) async fn data_section(state: &AppState, principal_id: &str, csrf: &str) -> String {
    let records = known_records(state, principal_id).await.unwrap_or_default();
    let mut body = String::new();
    if !state.config.open_enrollment {
        body.push_str(&format!(
            "<h2>Use an invitation</h2><p>This host takes people by invitation. Enter the code you were given, so you can link a computer and approve chat apps here.</p><form method=\"post\" action=\"/account/invitation\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><label>Invitation code <input type=\"text\" name=\"code\" required autocomplete=\"off\"></label><button type=\"submit\">Use the invitation</button></form>",
            escape(csrf)
        ));
    }
    body.push_str(
        "<h2>Your data</h2><p><a href=\"/account/export\">Download everything this host holds about you</a>: each record on this host as a package, and the host's own rows about you.</p>",
    );
    body.push_str("<h2>Delete</h2><p class=\"note\">Deleting cannot be undone. The record on your computer stays yours. Backups that hold a deleted record are deleted when they reach the age the operator keeps backups for.</p>");
    for record in &records {
        let what = match &record.copy {
            Some(_) => "the copy on this host, and its approvals and links",
            None => "the approvals and the link of the record on your computer",
        };
        body.push_str(&format!(
            "<form method=\"post\" action=\"/account/records/delete\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><input type=\"hidden\" name=\"record\" value=\"{id}\"><p>Record <code>{id}</code>: delete {what}.</p><label><input type=\"checkbox\" name=\"confirm\" value=\"yes\" required> I understand this cannot be undone.</label><button type=\"submit\">Delete this record</button></form>",
            csrf = escape(csrf),
            id = escape(&record.database_id),
        ));
    }
    body.push_str(&format!(
        "<form method=\"post\" action=\"/account/delete\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><p>Delete your account: every record above, and everything this host holds about you.</p><label><input type=\"checkbox\" name=\"confirm\" value=\"yes\" required> I understand this cannot be undone.</label><button type=\"submit\">Delete my account</button></form>",
        escape(csrf)
    ));
    body
}

fn left_note(left_on_server: bool) -> &'static str {
    if left_on_server {
        " The database on the operator's libSQL server was set up by the operator, who deletes it there."
    } else {
        ""
    }
}

/// `POST /account/invitation`: use an invitation code, on a host that takes
/// people by invitation. The host then knows the person, as when they create
/// a record with it, and the code is used up the same way.
pub(crate) async fn use_invitation(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    let session = match checked_form(&state, &headers, &form).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    match state.directory.use_athlete_invitation(form.one("code").trim(), &session.principal_id).await {
        Ok(true) => message(
            StatusCode::OK,
            "The invitation is used",
            "This host knows you now. Link a computer with ath mcp link, and approve chat apps when they ask.",
        ),
        Ok(false) => message(
            StatusCode::BAD_REQUEST,
            "This invitation code does not work",
            "It was used already, it has expired, or it is not a code from this host. Ask the person who runs the host for a new one.",
        ),
        Err(error) => failed(error),
    }
}

/// `POST /account/records/delete`: delete one record.
pub(crate) async fn delete_record(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    let session = match checked_form(&state, &headers, &form).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    if form.one("confirm") != "yes" {
        return message(
            StatusCode::BAD_REQUEST,
            "Nothing was deleted",
            "Tick the box to say you understand, then delete again.",
        );
    }
    let records = match known_records(&state, &session.principal_id).await {
        Ok(records) => records,
        Err(error) => return failed(error.message),
    };
    let Some(record) = records.iter().find(|record| record.database_id == form.one("record")) else {
        return message(StatusCode::NOT_FOUND, "Nothing was deleted", "That record is not one of yours on this host.");
    };
    match delete_one(&state, &session.principal_id, record).await {
        Ok((_, left)) => message(
            StatusCode::OK,
            "The record is deleted",
            &format!("This host no longer holds the record, its approvals, or its links.{}", left_note(left)),
        ),
        Err(error) => failed(error.message),
    }
}

/// `POST /account/delete`: delete the whole account.
pub(crate) async fn delete_account(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    let session = match checked_form(&state, &headers, &form).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    if form.one("confirm") != "yes" {
        return message(
            StatusCode::BAD_REQUEST,
            "Nothing was deleted",
            "Tick the box to say you understand, then delete again.",
        );
    }
    match delete_all(&state, &session.principal_id).await {
        Ok((_, left)) => {
            let mut response = message(
                StatusCode::OK,
                "Your account is deleted",
                &format!("This host no longer holds your records or your account.{}", left_note(left)),
            );
            set_cookie(&mut response, super::pages::SESSION_COOKIE, "", 0);
            response
        }
        Err(error) => failed(error.message),
    }
}

/// `GET /account/export`: a zip of everything the host holds about the person:
/// each record on this host as a package, and `directory.json` with the host's
/// own rows about them.
pub(crate) async fn export(State(state): State<Shared>, headers: HeaderMap) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let Some((_, session)) = session(&state, &headers).await else {
        return see_other(&sign_in_address("/account/export"));
    };
    match export_zip(&state, &session.principal_id).await {
        Ok(bytes) => {
            let mut response = (StatusCode::OK, bytes).into_response();
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
            headers.insert(
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"athletic-standard-account.zip\""),
            );
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        Err(error) => failed(error.message),
    }
}

/// The host's own rows about one person, as JSON.
async fn directory_data(state: &AppState, principal_id: &str, records: &[KnownRecord]) -> ApiResult<Value> {
    let directory = &state.directory;
    let failed = |error: crate::db::DbError| ApiError::internal("directory", error);
    let mut grants = Vec::new();
    let mut reads = Vec::new();
    for athlete in records.iter().filter_map(|record| record.copy.as_ref()) {
        for grant in directory.grants_for_athlete(&athlete.resource_id).await.map_err(failed)? {
            grants.push(json!({ "athlete_id": athlete.resource_id, "grant": grant }));
        }
        for entry in directory.access_log(&athlete.resource_id, "0000-01-01", "9999-12-31").await.map_err(failed)? {
            reads.push(json!({ "athlete_id": athlete.resource_id, "read": entry }));
        }
    }
    let shown: Vec<Value> = records
        .iter()
        .map(|record| {
            json!({
                "database_id": record.database_id,
                "athlete_id": record.copy.as_ref().map(|athlete| &athlete.resource_id),
                "on_this_host": record.copy.is_some(),
                "linked_computer": record.link,
            })
        })
        .collect();
    Ok(json!({
        "exported_at": crate::directory::now(),
        "person": directory.principal_by_id(principal_id).await.map_err(failed)?,
        "records": shown,
        "grants": grants,
        "reads": reads,
        "chat_app_approvals": directory.chat_app_approvals(principal_id).await.map_err(failed)?,
        "consents": directory.consents(principal_id).await.map_err(failed)?,
        "audit_log": directory.audit_of(principal_id).await.map_err(failed)?,
    }))
}

async fn export_zip(state: &AppState, principal_id: &str) -> ApiResult<Vec<u8>> {
    let records = known_records(state, principal_id).await?;
    let folder = state.storage.staging().join("account-exports").join(uuid::Uuid::new_v4().simple().to_string());
    let work = async {
        let write = |path: std::path::PathBuf, bytes: &[u8]| -> ApiResult<()> {
            std::fs::create_dir_all(path.parent().expect("a folder"))
                .and_then(|()| std::fs::write(&path, bytes))
                .map_err(|error| ApiError::internal("writing an export", error))
        };
        let data = directory_data(state, principal_id, &records).await?;
        write(folder.join("directory.json"), serde_json::to_string_pretty(&data).unwrap_or_default().as_bytes())?;
        for athlete in records.iter().filter_map(|record| record.copy.as_ref()) {
            let (bytes, _) = crate::api::export_zip(state, &athlete.resource_id).await?;
            write(folder.join("records").join(format!("{}.zip", athlete.resource_id)), &bytes)?;
        }
        crate::package_zip::pack(&folder).map_err(|error| ApiError::internal("packing an export", error))
    };
    let packed = work.await;
    let _ = std::fs::remove_dir_all(&folder);
    packed
}
