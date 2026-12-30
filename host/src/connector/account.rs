//! The athlete's own data on the account page (spec section 15.4): a download
//! of everything the host holds about them, and deleting one record or the
//! whole account.
//!
//! Deleting a record removes its photos, its storage, its directory rows, the
//! copies a restore, a migration, or a move kept, and its chat app approvals
//! and consents. Its computer link stays, marked unlinked, so a computer that
//! was asleep cannot link the record again until the athlete chooses Allow
//! again (D408). Deleting the account removes every link.
//! Its backups go when they are older than the
//! retention setting. A deletion record keeps what was deleted and when, and
//! no health data. The record on the athlete's own computer stays theirs.
//!
//! The host saves a deletion request before it deletes anything, and marks
//! each step as it goes (D401). When the record's approvals and computer link
//! go with the deletion, the host ends them before it deletes any part of the
//! record, so a deletion that stops partway leaves nothing that a chat app can
//! reach through the host (D421). An account deletion, and a host start, end
//! them for every record before any record's parts go. When that fails for
//! one record, the others are still deleted, and nothing more of that one is
//! (D424).
//! A deletion that stops partway stays on the account
//! page as one to finish, and the host finishes it when it starts. The page
//! then says what was deleted and what is left, never that nothing was
//! changed.
//!
//! The account page lists, downloads, and deletes each copy on the host by
//! its athlete ID, so two copies of one record are two entries (D402).

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::SecondsFormat;
use serde_json::{json, Value};

use super::pages::{
    checked_form, escape, failed, message, page, see_other, session, set_cookie, sign_in_address, Form,
};
use super::{links, not_running, owned_copies, OwnedCopy};
use crate::api::{AppState, Shared};
use crate::directory::{ComputerLink, DeletionRequest, DeletionStep, DeletionTarget};
use crate::error::{ApiError, ApiResult};

/// Why a copy is not in the download, in plain words. A reason never names a
/// path, because the library's own errors do.
const UNREADABLE: &str = "The host could not open this copy, so it is not in this download.";
const UNPACKABLE: &str =
    "The host could not pack this copy, so it is not in this download. A file the copy names may be missing.";
const BEING_DELETED: &str = "This copy is being deleted, so it is not in this download.";

/// When a record deleted now has no backup left.
fn backups_expire_at(state: &AppState) -> String {
    let days = chrono::Duration::days(i64::from(state.config.backup_retention_days));
    (chrono::Utc::now() + days).to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    ApiError::internal("deleting a record", error)
}

// ---- Deleting ---------------------------------------------------------------------------

/// What a deletion did, for the page that answers it.
#[derive(Debug, Default)]
pub struct Deleted {
    /// What was deleted now, as the page names it.
    pub deleted: Vec<String>,
    /// What is not deleted yet, as the page names it.
    pub left: Vec<String>,
    /// The whole account is deleted.
    pub account: bool,
    /// A copy was deleted whose deletion left the approvals and links of its
    /// record as they were, because another copy used them when the deletion
    /// began. Whether one still does is read after the deletion.
    pub kept_shared: bool,
    /// A copy was deleted that the host could not read, so it did not know
    /// which record's approvals and links to delete.
    pub unknown_record: bool,
}

/// Wait for this person's other deletions to finish, so two of them never
/// run at once: such as one the host finishes after it starts, and one the
/// athlete sends from the page. Hold the answer while deciding what to delete
/// and while deleting it, so nothing is decided from a list that a deletion
/// running at the same time made old.
async fn person_lock(principal_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
    static LOCKS: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::LazyLock::new(Default::default);
    let lock = LOCKS.lock().expect("deletion locks").entry(principal_id.to_string()).or_default().clone();
    lock.lock_owned().await
}

/// How the pages name what a request deletes.
fn label(request: &DeletionRequest) -> String {
    match (&request.athlete_id, &request.database_id) {
        _ if request.kind == "account" => "your account".to_string(),
        (Some(athlete), Some(database)) => format!("the copy {athlete} of record {database} on this host"),
        (Some(athlete), None) => format!("the copy {athlete} on this host"),
        (None, Some(database)) => {
            format!("the approvals of record {database} on your computer, and the link of that computer")
        }
        (None, None) => "a record".to_string(),
    }
}

/// The person's computer links that no copy that stays on this host shares a
/// database ID with: records only on a linked computer. A link the athlete
/// unlinked is left out; the account's deletion removes it. So is a link that
/// an unfinished deletion removes already, because it names the link's
/// database ID and deletes that record's approvals and links. A copy whose
/// deletion keeps them, because another copy used them when it began, does
/// not hide the link.
async fn link_only(state: &AppState, principal_id: &str, copies: &[OwnedCopy]) -> ApiResult<Vec<ComputerLink>> {
    let links = state.directory.computer_links(principal_id).await.map_err(internal)?;
    let open = state.directory.open_deletions(Some(principal_id)).await.map_err(internal)?;
    let taken = |database_id: &str| {
        open.iter().any(|request| {
            request.kind == "record" && request.shared_rows && request.database_id.as_deref() == Some(database_id)
        })
    };
    Ok(links
        .into_iter()
        .filter(|link| link.unlinked_at.is_none())
        .filter(|link| {
            !copies.iter().any(|copy| !copy.deleting && copy.database_id.as_deref() == Some(link.database_id.as_str()))
        })
        .filter(|link| !taken(&link.database_id))
        .collect())
}

/// The deletion of one copy. The chat app approvals, consents, and computer
/// link of its database ID go with it only when no other copy that stays on
/// this host has the same database ID, because that copy still uses them. A
/// copy that is being deleted does not stay.
fn copy_target(copy: &OwnedCopy, copies: &[OwnedCopy]) -> DeletionTarget {
    let shared = copies.iter().any(|other| {
        other.athlete.resource_id != copy.athlete.resource_id
            && !other.deleting
            && other.database_id.is_some()
            && other.database_id == copy.database_id
    });
    DeletionTarget {
        athlete_id: Some(copy.athlete.resource_id.clone()),
        database_id: copy.database_id.clone(),
        shared_rows: copy.database_id.is_some() && !shared,
    }
}

fn link_target(link: &ComputerLink) -> DeletionTarget {
    DeletionTarget { athlete_id: None, database_id: Some(link.database_id.clone()), shared_rows: true }
}

/// Finish one record deletion. A step marked done is skipped, and a part that
/// is gone already counts as deleted, so this can run again after any fault.
/// When the record's approvals and link go too, the host first ends them, so
/// no chat app reaches the record while the rest waits (D421).
/// The photos go before the database, which lists them. The last step
/// deletes the rows, keeps the deletion record, and removes the request in
/// one transaction.
async fn finish_record(state: &AppState, request: &DeletionRequest) -> ApiResult<()> {
    let deleting = match &request.athlete_id {
        Some(athlete_id) => Some(state.storage.deleting(athlete_id).await?),
        None => None,
    };
    // Another request may have finished it while this one waited for the
    // lock. The steps it marked are read again too.
    let Some(request) = state.directory.deletion_request(&request.request_id).await.map_err(internal)? else {
        return Ok(());
    };
    if let (true, Some(database_id)) = (request.shared_rows, &request.database_id) {
        end_shared_rows(state, &request.principal_id, database_id).await?;
    }
    if let Some(deleting) = deleting {
        if request.photos_deleted_at.is_none() {
            deleting.delete_photos().await?;
            state.directory.deletion_step_done(&request.request_id, DeletionStep::Photos).await.map_err(internal)?;
        }
        if request.storage_deleted_at.is_none() {
            deleting.delete_storage().await?;
            state.directory.deletion_step_done(&request.request_id, DeletionStep::Storage).await.map_err(internal)?;
        }
    }
    state.directory.finish_record_deletion(&request, &backups_expire_at(state)).await.map_err(internal)
}

/// End what lets anyone reach one record through the host, before any part of
/// it is deleted: unlink its computer link, close the live link, and withdraw
/// every chat app approval and consent of its database ID. A deletion that
/// stops later then leaves nothing that works. The request keeps the database
/// ID, so the last step still finds these rows and deletes the approvals and
/// consents (D421). Each part can run again.
async fn end_shared_rows(state: &AppState, principal_id: &str, database_id: &str) -> ApiResult<()> {
    // The row is unlinked before the live link ends, so a computer that
    // links again meanwhile is refused (D408).
    state.directory.unlink_deleted_record(principal_id, database_id).await.map_err(internal)?;
    let open = state.directory.open_deletions(Some(principal_id)).await.map_err(internal)?;
    let reason =
        if open.iter().any(|open| open.kind == "account") { links::ACCOUNT_DELETING } else { links::RECORD_DELETED };
    for link in state.directory.computer_links(principal_id).await.map_err(internal)? {
        if link.database_id == database_id {
            state.connector.links.close(&link.link_id, links::CLOSE_UNLINKED, reason);
        }
    }
    for approval in state.directory.chat_app_approvals(principal_id).await.map_err(internal)? {
        if approval.database_id == database_id && approval.withdrawn_at.is_none() {
            state
                .directory
                .withdraw_chat_app(principal_id, &approval.client_id, database_id)
                .await
                .map_err(internal)?;
        }
    }
    Ok(())
}

/// End the approvals, consents, and computer link of every record that these
/// requests delete them with, before any part of any of the records is
/// deleted. So no record waits for its turn while a chat app can still reach
/// it, and the photos of the others go meanwhile (D424). A
/// failure is logged, and the host goes on, as it does when a record fails
/// (D401). That record's own deletion tries again, and it stops before any
/// part of the record when it fails.
async fn end_requested_rows(state: &AppState, requests: &[DeletionRequest]) {
    for request in requests.iter().filter(|request| request.kind == "record" && request.shared_rows) {
        if let Some(database_id) = &request.database_id {
            if let Err(error) = end_shared_rows(state, &request.principal_id, database_id).await {
                crate::error::log("ending a deleted record's approvals and link", &error);
            }
        }
    }
}

/// Finish one record deletion and note the outcome.
async fn run_record(state: &AppState, request: &DeletionRequest, outcome: &mut Deleted) {
    match finish_record(state, request).await {
        Ok(()) => {
            outcome.deleted.push(label(request));
            outcome.kept_shared |= request.database_id.is_some() && !request.shared_rows;
            outcome.unknown_record |= request.athlete_id.is_some() && request.database_id.is_none();
        }
        Err(error) => {
            crate::error::log("deleting a record", &error);
            outcome.left.push(label(request));
        }
    }
}

/// Finish an account deletion: every unfinished record deletion of the person
/// first, then the person's remaining rows. A copy or a link that has no
/// request yet, such as one made since, gets one first. Then the approvals and
/// links of every record end, before any record's parts are deleted. When a
/// record is left, the account stays too, so the athlete can sign in to
/// finish. The caller holds [`person_lock`].
async fn finish_account(state: &AppState, request: &DeletionRequest) -> Deleted {
    let mut outcome = Deleted::default();
    let principal_id = &request.principal_id;
    let added = async {
        let copies = owned_copies(state, principal_id).await?;
        let mut targets: Vec<DeletionTarget> = copies
            .iter()
            .filter(|copy| !copy.deleting)
            .map(|copy| DeletionTarget {
                athlete_id: Some(copy.athlete.resource_id.clone()),
                database_id: copy.database_id.clone(),
                shared_rows: true,
            })
            .collect();
        targets.extend(link_only(state, principal_id, &copies).await?.iter().map(link_target));
        state.directory.request_deletions(principal_id, &targets, false).await.map_err(internal)?;
        state.directory.open_deletions(Some(principal_id)).await.map_err(internal)
    }
    .await;
    let open = match added {
        Ok(open) => open,
        Err(error) => {
            crate::error::log("deleting an account", &error);
            outcome.left.push(label(request));
            return outcome;
        }
    };
    end_requested_rows(state, &open).await;
    for record in open.iter().filter(|record| record.kind == "record") {
        run_record(state, record, &mut outcome).await;
    }
    if !outcome.left.is_empty() {
        outcome.left.push(label(request));
        return outcome;
    }
    match state.directory.finish_account_deletion(request, &backups_expire_at(state)).await {
        Ok(()) => outcome.account = true,
        Err(error) => {
            crate::error::log("deleting an account", error);
            outcome.left.push(label(request));
        }
    }
    outcome
}

/// Delete what `targets` name for this person, and the whole account too
/// when `account` is true. The requests are saved first. A failure before
/// that changes nothing and comes back as an error. After that, each record
/// is deleted as far as it can be, and the answer says what is left. The
/// caller holds [`person_lock`], and chose `targets` while holding it.
async fn delete(state: &AppState, principal_id: &str, targets: &[DeletionTarget], account: bool) -> ApiResult<Deleted> {
    let requests = state.directory.request_deletions(principal_id, targets, account).await.map_err(internal)?;
    if account {
        let request = requests.last().ok_or_else(|| internal("the account's deletion request was not saved"))?;
        return Ok(finish_account(state, request).await);
    }
    let mut outcome = Deleted::default();
    for request in &requests {
        run_record(state, request, &mut outcome).await;
    }
    Ok(outcome)
}

/// Delete every copy, every linked record, and the account of this person.
async fn delete_all(state: &AppState, principal_id: &str) -> ApiResult<Deleted> {
    let _person = person_lock(principal_id).await;
    let copies = owned_copies(state, principal_id).await?;
    let mut targets: Vec<DeletionTarget> = copies
        .iter()
        .filter(|copy| !copy.deleting)
        .map(|copy| DeletionTarget {
            athlete_id: Some(copy.athlete.resource_id.clone()),
            database_id: copy.database_id.clone(),
            shared_rows: true,
        })
        .collect();
    targets.extend(link_only(state, principal_id, &copies).await?.iter().map(link_target));
    delete(state, principal_id, &targets, true).await
}

/// Finish every unfinished deletion, as the host does after it starts. A
/// deletion that fails again stays unfinished, and the host serves anyway:
/// the answer counts the finished ones and names the others, and the athlete
/// can finish them on the account page (D401). Each one waits for the
/// person's deletions that the page runs at the same time. Before any of them
/// deletes a part of a record, the approvals and links of every one end, so
/// no deletion waits behind another person's photos while a chat app can
/// still reach its record (D424).
pub async fn finish_deletions(state: &AppState) -> (usize, Vec<String>) {
    let open = match state.directory.open_deletions(None).await {
        Ok(open) => open,
        Err(error) => return (0, vec![format!("the list of deletions could not be read: {error}")]),
    };
    let people: std::collections::BTreeSet<&str> = open.iter().map(|request| request.principal_id.as_str()).collect();
    for principal_id in people {
        let _person = person_lock(principal_id).await;
        // Read again with the lock: a deletion the page finished meanwhile
        // is gone, and its rows are the athlete's again.
        match state.directory.open_deletions(Some(principal_id)).await {
            Ok(requests) => end_requested_rows(state, &requests).await,
            Err(error) => crate::error::log("ending deleted records' approvals and links", error),
        }
    }
    let accounts: Vec<&DeletionRequest> = open.iter().filter(|request| request.kind == "account").collect();
    let mut finished = 0;
    let mut left = Vec::new();
    // A record of a person whose account is being deleted is finished with
    // the account.
    for request in open.iter().filter(|request| {
        request.kind == "record" && !accounts.iter().any(|account| account.principal_id == request.principal_id)
    }) {
        let _person = person_lock(&request.principal_id).await;
        match finish_record(state, request).await {
            Ok(()) => finished += 1,
            Err(error) => left.push(format!("{}: {}", request.request_id, error.message)),
        }
    }
    for request in accounts {
        let _person = person_lock(&request.principal_id).await;
        let outcome = finish_account(state, request).await;
        finished += outcome.deleted.len() + usize::from(outcome.account);
        if !outcome.account {
            left.push(format!("{}: {} not deleted", request.request_id, outcome.left.len()));
        }
    }
    (finished, left)
}

// ---- The account page ------------------------------------------------------------------

fn state_note(state: &str) -> &'static str {
    match state {
        "frozen" => " (moving to another host)",
        "retired" => " (moved to another host)",
        "staged" => " (arriving from another host)",
        _ => "",
    }
}

/// The account page's part for the athlete's own data: the download, the
/// deletions to finish, and a button to delete each copy, each record on a
/// linked computer, and the whole account.
pub(crate) async fn data_section(state: &AppState, principal_id: &str, csrf: &str) -> String {
    let csrf = escape(csrf);
    let mut body = String::new();
    if !state.config.open_enrollment {
        body.push_str(&format!(
            "<h2>Use an invitation</h2><p>This host takes people by invitation. Enter the code you were given, so you can link a computer and approve chat apps here.</p><form method=\"post\" action=\"/account/invitation\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><label>Invitation code <input type=\"text\" name=\"code\" required autocomplete=\"off\"></label><button type=\"submit\">Use the invitation</button></form>"
        ));
    }
    body.push_str(
        "<h2>Your data</h2><p><a href=\"/account/export\">Download everything this host holds about you</a>: each copy of a record on this host as a package, and the host's own rows about you.</p>",
    );
    let listed = async {
        let copies = owned_copies(state, principal_id).await?;
        let links = link_only(state, principal_id, &copies).await?;
        let open = state.directory.open_deletions(Some(principal_id)).await.map_err(internal)?;
        Ok::<_, ApiError>((copies, links, open))
    }
    .await;
    let (copies, links, open) = match listed {
        Ok(listed) => listed,
        Err(error) => {
            crate::error::log("listing records on the account page", &error);
            body.push_str("<p class=\"note\">The host could not list your records just now, so this page shows none of them. Reload the page to try again.</p>");
            (Vec::new(), Vec::new(), Vec::new())
        }
    };
    for copy in copies.iter().filter(|copy| !copy.deleting && copy.database_id.is_none()) {
        body.push_str(&format!(
            "<p class=\"note\">The host could not read the copy <code>{}</code>, so the download leaves it out. Ask the person who runs this host about it. You can still delete it below.</p>",
            escape(&copy.athlete.resource_id)
        ));
    }
    if !open.is_empty() {
        body.push_str("<h2>Deletions not finished</h2><p>These deletions stopped partway. The host no longer lets anyone read or change what they name, and it finishes them the next time it starts. You can also finish them now.</p>");
        let mut ordered: Vec<&DeletionRequest> = open.iter().filter(|request| request.kind == "account").collect();
        ordered.extend(open.iter().filter(|request| request.kind == "record"));
        for request in ordered {
            let (action, fields) = if request.kind == "account" {
                ("/account/delete", String::new())
            } else {
                let mut fields = String::new();
                if let Some(athlete) = &request.athlete_id {
                    fields.push_str(&format!("<input type=\"hidden\" name=\"athlete\" value=\"{}\">", escape(athlete)));
                }
                if let Some(record) = &request.database_id {
                    fields.push_str(&format!("<input type=\"hidden\" name=\"record\" value=\"{}\">", escape(record)));
                }
                ("/account/records/delete", fields)
            };
            let mut what = label(request);
            if let Some(first) = what.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            body.push_str(&format!(
                "<form method=\"post\" action=\"{action}\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\">{fields}<input type=\"hidden\" name=\"confirm\" value=\"yes\"><p>{}: the deletion did not finish.</p><button type=\"submit\">Finish deleting</button></form>",
                escape(&what)
            ));
        }
    }
    body.push_str("<h2>Delete</h2><p class=\"note\">Deleting cannot be undone. The record on your computer stays yours. Backups that hold a deleted record are deleted when they reach the age the operator keeps backups for.</p>");
    for copy in copies.iter().filter(|copy| !copy.deleting) {
        let id = escape(&copy.athlete.resource_id);
        let target = copy_target(copy, &copies);
        let (named, record_field) = match &copy.database_id {
            Some(database) => (
                format!("Copy <code>{id}</code> of record <code>{}</code>", escape(database)),
                format!("<input type=\"hidden\" name=\"record\" value=\"{}\">", escape(database)),
            ),
            None => (format!("Copy <code>{id}</code>, which the host could not read"), String::new()),
        };
        let what = if target.shared_rows {
            "delete the copy on this host and its approvals, and unlink any computer that links the record"
        } else if copy.database_id.is_some() {
            "delete this copy. Its approvals and links stay, because another copy of the same record is on this host"
        } else {
            "delete this copy"
        };
        body.push_str(&format!(
            "<form method=\"post\" action=\"/account/records/delete\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><input type=\"hidden\" name=\"athlete\" value=\"{id}\">{record_field}<p>{named}{}: {what}.</p><label><input type=\"checkbox\" name=\"confirm\" value=\"yes\" required> I understand this cannot be undone.</label><button type=\"submit\">Delete this copy</button></form>",
            state_note(&copy.athlete.state),
        ));
    }
    for link in &links {
        body.push_str(&format!(
            "<form method=\"post\" action=\"/account/records/delete\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><input type=\"hidden\" name=\"record\" value=\"{id}\"><p>Record <code>{id}</code> on your computer: delete its approvals, and unlink the computer. The computer stays unlinked until you choose Allow again above.</p><label><input type=\"checkbox\" name=\"confirm\" value=\"yes\" required> I understand this cannot be undone.</label><button type=\"submit\">Delete this record</button></form>",
            id = escape(&link.database_id),
        ));
    }
    body.push_str(&format!(
        "<form method=\"post\" action=\"/account/delete\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><p>Delete your account: every record above, and everything this host holds about you.</p><label><input type=\"checkbox\" name=\"confirm\" value=\"yes\" required> I understand this cannot be undone.</label><button type=\"submit\">Delete my account</button></form>"
    ));
    body
}

fn left_note(state: &AppState) -> &'static str {
    if state.storage.leaves_databases_on_server() {
        " The database on the operator's libSQL server was set up by the operator, who deletes it there."
    } else {
        ""
    }
}

/// The page after a deletion that did not finish: what was deleted, what is
/// left, and how to go on.
fn unfinished(outcome: &Deleted) -> Response {
    let list = |items: &[String]| items.iter().map(|item| format!("<li>{}</li>", escape(item))).collect::<String>();
    let mut body = String::from("<p>The host could not finish deleting. It keeps a note of what is left, and finishes it the next time it starts.</p>");
    if !outcome.deleted.is_empty() {
        body.push_str(&format!("<p>Deleted:</p><ul>{}</ul>", list(&outcome.deleted)));
    }
    body.push_str(&format!("<p>Not finished:</p><ul>{}</ul>", list(&outcome.left)));
    body.push_str("<p>Part of a record whose deletion did not finish may be gone already, such as its photos. The host no longer lets anyone read or change it. To finish now, open <a href=\"/account\">your account page</a> and choose Finish deleting. If that fails too, the person who runs this host can see why in its log.</p>");
    page(StatusCode::INTERNAL_SERVER_ERROR, "The deletion did not finish", &body)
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

fn not_yours() -> Box<Response> {
    Box::new(message(StatusCode::NOT_FOUND, "Nothing was deleted", "That record is not one of yours on this host."))
}

/// What a form names on the account page as it is now: a copy that stays, by
/// its athlete ID, or by a database ID the one copy that stays with it, or
/// else the record on a linked computer that the page lists. `None` when the
/// form names nothing the page lists. A database ID that two copies share
/// names neither.
async fn chosen(
    state: &AppState,
    principal_id: &str,
    athlete: &str,
    record: &str,
) -> Result<Option<DeletionTarget>, Box<Response>> {
    let copies = owned_copies(state, principal_id).await.map_err(|error| Box::new(failed(error.message)))?;
    let staying: Vec<&OwnedCopy> = copies.iter().filter(|copy| !copy.deleting).collect();
    if !athlete.is_empty() {
        let copy = staying.iter().find(|copy| copy.athlete.resource_id == athlete);
        return Ok(copy.map(|copy| copy_target(copy, &copies)));
    }
    let matching: Vec<&&OwnedCopy> =
        staying.iter().filter(|copy| copy.database_id.as_deref() == Some(record)).collect();
    match matching.as_slice() {
        [copy] => Ok(Some(copy_target(copy, &copies))),
        [] => {
            let links = link_only(state, principal_id, &copies).await.map_err(|error| Box::new(failed(error.message)))?;
            Ok(links.iter().find(|link| link.database_id == record).map(link_target))
        }
        _ => Err(Box::new(message(
            StatusCode::BAD_REQUEST,
            "Choose a copy",
            "This host has more than one copy of that record, so nothing was deleted. Delete each copy with its own button on the account page.",
        ))),
    }
}

/// The unfinished deletion a form names by itself: the copy's by its athlete
/// ID, or, with only a database ID, the record's on a linked computer. So
/// sending the delete form again finishes the deletion it began (D401).
fn unfinished_named<'a>(open: &'a [DeletionRequest], athlete: &str, record: &str) -> Option<&'a DeletionRequest> {
    let mut records = open.iter().filter(|request| request.kind == "record");
    if athlete.is_empty() {
        records.find(|request| request.athlete_id.is_none() && request.database_id.as_deref() == Some(record))
    } else {
        records.find(|request| request.athlete_id.as_deref() == Some(athlete))
    }
}

/// With only a database ID, and nothing on the account page that it names,
/// the one unfinished copy deletion that names it, as older pages and clients
/// send it (D421). The page is read first, because a record it lists, such as
/// one on a linked computer, is what the athlete chose (D424).
/// When two unfinished copy deletions name the database ID, the form names
/// neither, and the answer points to Finish deleting.
fn unfinished_copy_named<'a>(
    open: &'a [DeletionRequest],
    record: &str,
) -> Result<Option<&'a DeletionRequest>, Box<Response>> {
    let copies: Vec<&DeletionRequest> = open
        .iter()
        .filter(|request| request.kind == "record" && request.athlete_id.is_some())
        .filter(|request| request.database_id.as_deref() == Some(record))
        .collect();
    match copies.as_slice() {
        [] => Ok(None),
        [copy] => Ok(Some(*copy)),
        _ => Err(Box::new(message(
            StatusCode::BAD_REQUEST,
            "Choose a deletion to finish",
            "More than one deletion of that record did not finish, so nothing more was deleted. Open your account page and choose Finish deleting for each one.",
        ))),
    }
}

/// The deletion a saved request names, to go on with it.
fn requested(request: &DeletionRequest) -> DeletionTarget {
    DeletionTarget {
        athlete_id: request.athlete_id.clone(),
        database_id: request.database_id.clone(),
        shared_rows: request.shared_rows,
    }
}

/// True when a copy that stays on this host has this database ID, read now.
/// A copy that cannot be listed counts as not staying, so the answer then
/// claims nothing.
async fn still_shared(state: &AppState, principal_id: &str, database_id: Option<&str>) -> bool {
    let Some(database_id) = database_id else { return false };
    match owned_copies(state, principal_id).await {
        Ok(copies) => copies.iter().any(|copy| !copy.deleting && copy.database_id.as_deref() == Some(database_id)),
        Err(error) => {
            crate::error::log("listing the copies after a deletion", &error);
            false
        }
    }
}

/// `POST /account/records/delete`: delete one copy, or one record on a linked
/// computer, or finish its deletion.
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
    let principal_id = &session.principal_id;
    let (athlete, record) = (form.one("athlete"), form.one("record"));
    if athlete.is_empty() && record.is_empty() {
        return message(StatusCode::BAD_REQUEST, "Nothing was deleted", "Choose a record on the account page.");
    }
    let _person = person_lock(principal_id).await;
    // A deletion that did not finish goes on from where it stopped. With only
    // a database ID, the account page as it is now comes before an
    // unfinished copy deletion (D424).
    let open = match state.directory.open_deletions(Some(principal_id)).await {
        Ok(open) => open,
        Err(error) => return failed(error),
    };
    let target = match unfinished_named(&open, athlete, record) {
        Some(request) => requested(request),
        None => match chosen(&state, principal_id, athlete, record).await {
            Ok(Some(target)) => target,
            Ok(None) if !athlete.is_empty() => return *not_yours(),
            Ok(None) => match unfinished_copy_named(&open, record) {
                Ok(Some(request)) => requested(request),
                Ok(None) => return *not_yours(),
                Err(response) => return *response,
            },
            Err(response) => return *response,
        },
    };
    let database_id = target.database_id.clone();
    match delete(&state, principal_id, &[target], false).await {
        Ok(outcome) if outcome.left.is_empty() && outcome.unknown_record => message(
            StatusCode::OK,
            "The copy is deleted",
            &format!("This host no longer holds this copy. The host could not read which record it was, so the approvals and links of that record stay. Your account page lists them, and you can withdraw or delete them there.{}", left_note(&state)),
        ),
        // The answer reads the host after the deletion: the copy that kept
        // the approvals and links may be gone since the deletion began.
        Ok(outcome) if outcome.left.is_empty() && outcome.kept_shared => {
            let why = if still_shared(&state, principal_id, database_id.as_deref()).await {
                "Its approvals and links stay, because another copy of the same record is still on this host."
            } else {
                "When its deletion began, another copy of the same record used the record's approvals and links, so this deletion left them as they were. Your account page lists any that are left."
            };
            message(
                StatusCode::OK,
                "The copy is deleted",
                &format!("This host no longer holds this copy. {why}{}", left_note(&state)),
            )
        }
        Ok(outcome) if outcome.left.is_empty() => message(
            StatusCode::OK,
            "The record is deleted",
            &format!("This host no longer holds the record or its approvals. A computer that linked the record stays unlinked until you choose Allow again on your account page.{}", left_note(&state)),
        ),
        Ok(outcome) => unfinished(&outcome),
        // The request was not saved, so nothing was deleted.
        Err(error) => failed(error.message),
    }
}

/// `POST /account/delete`: delete the whole account, or finish its deletion.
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
        Ok(outcome) if outcome.account => {
            let mut response = message(
                StatusCode::OK,
                "Your account is deleted",
                &format!("This host no longer holds your records or your account.{}", left_note(&state)),
            );
            set_cookie(&mut response, super::pages::SESSION_COOKIE, "", 0);
            response
        }
        Ok(outcome) => unfinished(&outcome),
        // The requests were not saved, so nothing was deleted.
        Err(error) => failed(error.message),
    }
}

// ---- The download ------------------------------------------------------------------------

/// `GET /account/export`: a zip of everything the host holds about the person:
/// each copy on this host as a package, `directory.json` with the host's own
/// rows about them, and `INCOMPLETE.txt` when a copy could not be included.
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

/// One copy in the download, and why it is left out when it is.
type Packed<'a> = (&'a OwnedCopy, Option<&'static str>);

/// The host's own rows about one person, as JSON: one entry for each copy,
/// with its state and its package or why it is left out, one for each record
/// only on a linked computer, and every other row about them.
async fn directory_data(state: &AppState, principal_id: &str, packed: &[Packed<'_>]) -> ApiResult<Value> {
    let directory = &state.directory;
    let failed = |error: crate::db::DbError| ApiError::internal("directory", error);
    let links = directory.computer_links(principal_id).await.map_err(failed)?;
    let live = |database_id: &str| {
        links.iter().find(|link| link.unlinked_at.is_none() && link.database_id == database_id).cloned()
    };
    let mut grants = Vec::new();
    let mut reads = Vec::new();
    let mut records = Vec::new();
    for (copy, left_out) in packed {
        let athlete_id = &copy.athlete.resource_id;
        for grant in directory.grants_for_athlete(athlete_id).await.map_err(failed)? {
            grants.push(json!({ "athlete_id": athlete_id, "grant": grant }));
        }
        for entry in directory.access_log(athlete_id, "0000-01-01", "9999-12-31").await.map_err(failed)? {
            reads.push(json!({ "athlete_id": athlete_id, "read": entry }));
        }
        records.push(json!({
            "athlete_id": athlete_id,
            "database_id": copy.database_id,
            "state": copy.athlete.state,
            "on_this_host": true,
            "package": left_out.is_none().then(|| format!("records/{athlete_id}.zip")),
            "not_included": left_out,
            "deletion_unfinished": copy.deleting,
            "linked_computer": copy.database_id.as_deref().and_then(live),
        }));
    }
    // The host keeps the read counts of a record the person deleted
    // (D413), so the download lists them too.
    for (athlete_id, entry) in directory.reads_of_deleted_records(principal_id).await.map_err(failed)? {
        reads.push(json!({ "athlete_id": athlete_id, "record_deleted": true, "read": entry }));
    }
    for link in links.iter().filter(|link| link.unlinked_at.is_none()) {
        if packed.iter().any(|(copy, _)| copy.database_id.as_deref() == Some(link.database_id.as_str())) {
            continue;
        }
        records.push(json!({
            "athlete_id": null,
            "database_id": link.database_id,
            "on_this_host": false,
            "package": null,
            "not_included": null,
            "deletion_unfinished": false,
            "linked_computer": link,
        }));
    }
    let athlete_ids: Vec<String> = packed.iter().map(|(copy, _)| copy.athlete.resource_id.clone()).collect();
    Ok(json!({
        "exported_at": crate::directory::now(),
        "complete": packed.iter().all(|(_, left_out)| left_out.is_none()),
        "person": directory.principal_by_id(principal_id).await.map_err(failed)?,
        "records": records,
        "grants": grants,
        "reads": reads,
        "chat_app_approvals": directory.chat_app_approvals(principal_id).await.map_err(failed)?,
        "consents": directory.consents(principal_id).await.map_err(failed)?,
        "computer_links": links,
        "audit_log": directory.audit_of(principal_id).await.map_err(failed)?,
        "rows": directory.rows_about(principal_id, &athlete_ids).await.map_err(failed)?,
    }))
}

/// The notice at the top of a download that leaves a copy out.
fn incomplete_notice(packed: &[Packed<'_>]) -> String {
    let mut text =
        String::from("This download is not complete.\n\nThese copies of your records on this host are not in it:\n\n");
    for (copy, left_out) in packed {
        if let Some(reason) = left_out {
            text.push_str(&format!("- {}: {reason}\n", copy.athlete.resource_id));
        }
    }
    text.push_str("\ndirectory.json lists every copy, with the reason for each one that is left out. Ask the person who runs this host about the copies that are missing. Your account page says who that is.\n");
    text
}

async fn export_zip(state: &AppState, principal_id: &str) -> ApiResult<Vec<u8>> {
    let copies = owned_copies(state, principal_id).await?;
    let folder = state.storage.staging().join("account-exports").join(uuid::Uuid::new_v4().simple().to_string());
    let work = async {
        let write = |path: std::path::PathBuf, bytes: &[u8]| -> ApiResult<()> {
            std::fs::create_dir_all(path.parent().expect("a folder"))
                .and_then(|()| std::fs::write(&path, bytes))
                .map_err(|error| ApiError::internal("writing an export", error))
        };
        let mut packed: Vec<Packed<'_>> = Vec::new();
        for copy in &copies {
            let id = &copy.athlete.resource_id;
            let left_out = if copy.deleting {
                Some(BEING_DELETED)
            } else if copy.database_id.is_none() {
                Some(UNREADABLE)
            } else {
                match crate::api::export_zip(state, id).await {
                    Ok((bytes, _)) => {
                        write(folder.join("records").join(format!("{id}.zip")), &bytes)?;
                        None
                    }
                    Err(error) => {
                        crate::error::log("packing a copy for an account download", &error);
                        Some(UNPACKABLE)
                    }
                }
            };
            packed.push((copy, left_out));
        }
        let data = directory_data(state, principal_id, &packed).await?;
        write(folder.join("directory.json"), serde_json::to_string_pretty(&data).unwrap_or_default().as_bytes())?;
        if packed.iter().any(|(_, left_out)| left_out.is_some()) {
            write(folder.join("INCOMPLETE.txt"), incomplete_notice(&packed).as_bytes())?;
        }
        crate::package_zip::pack(&folder).map_err(|error| ApiError::internal("packing an export", error))
    };
    let packed = work.await;
    let _ = std::fs::remove_dir_all(&folder);
    packed
}
