//! The hosted connector's rows in the directory (spec sections 13.2, 15.2, 15.5,
//! and 16): linked computers, chat app approval requests, approvals, consents,
//! and the sign-in sessions of the host's pages.
//!
//! Codes and session keys are stored only as hashes. A record is named by its
//! database ID.

use athleticstandard::mcp::settings::Access;
use serde::Serialize;

use super::{get_opt, get_text, hash_code, later, new_code, now, t, Directory, Principal};
use crate::db::{DbError, DbResult, Row};

/// How long a link to the approval page works.
pub const REQUEST_SECONDS: i64 = 24 * 3600;

/// How many approval links one person's chat app may have at once.
pub const LIVE_REQUESTS: i64 = 10;
/// How long a page sign-in may take, from the redirect to the provider until
/// the athlete comes back.
pub const SIGN_IN_SECONDS: i64 = 600;
/// How long a page session lasts. It is short, because the pages change what
/// chat apps may read.
pub const SESSION_SECONDS: i64 = 30 * 60;

/// A computer that links its record to this host (spec section 15.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComputerLink {
    pub link_id: String,
    pub principal_id: String,
    /// The database ID of the record on the computer.
    pub database_id: String,
    pub ath_version: String,
    pub linked_at: String,
    pub last_seen_at: String,
    /// Set when the athlete unlinked the computer on the account page. The host
    /// then refuses it until the athlete allows it again there.
    pub unlinked_at: Option<String>,
}

/// The answer to a computer that asks to link.
pub enum LinkStanding {
    Linked(ComputerLink),
    /// The athlete unlinked this computer on the account page.
    Unlinked,
}

/// A chat app's first call, waiting for the athlete on the approval page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatAppRequest {
    pub principal_id: String,
    pub client_id: String,
    /// The name the app gave for itself in MCP.
    pub app_name: Option<String>,
    pub expires_at: String,
}

/// What the athlete approved for one chat app and one record (spec section 13.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatAppApproval {
    pub principal_id: String,
    pub client_id: String,
    pub database_id: String,
    pub app_name: Option<String>,
    pub access: Access,
    pub approved_at: String,
    pub withdrawn_at: Option<String>,
}

/// One consent the athlete gave on the approval page: which text, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Consent {
    pub consent_id: String,
    pub client_id: String,
    pub database_id: String,
    pub app_name: Option<String>,
    /// The version of the consent page's wording.
    pub version: String,
    /// The SHA-256 of the exact text the athlete agreed to.
    pub text_sha256: String,
    /// The operator's disclosure as it was shown: name, contact, and services.
    pub disclosure: String,
    pub given_at: String,
    pub withdrawn_at: Option<String>,
}

/// A page sign-in the host started, read back once at the callback.
pub struct PendingSignIn {
    /// The hash of the cookie that binds the sign-in to one browser.
    pub browser_hash: String,
    /// The PKCE verifier, sent to the provider with the code.
    pub verifier: String,
    /// The page to go to after the sign-in.
    pub next: String,
}

/// A signed-in page session.
pub struct PageSession {
    pub principal_id: String,
    /// The form token every form of this session carries.
    pub csrf: String,
}

const LINK_COLUMNS: &str = "link_id, principal_id, database_id, ath_version, linked_at, last_seen_at, unlinked_at";
const APPROVAL_COLUMNS: &str = "principal_id, client_id, database_id, app_name, access, approved_at, withdrawn_at";
const CONSENT_COLUMNS: &str =
    "consent_id, client_id, database_id, app_name, version, text_sha256, disclosure, given_at, withdrawn_at";

fn link(row: &Row) -> ComputerLink {
    ComputerLink {
        link_id: get_text(row, 0),
        principal_id: get_text(row, 1),
        database_id: get_text(row, 2),
        ath_version: get_text(row, 3),
        linked_at: get_text(row, 4),
        last_seen_at: get_text(row, 5),
        unlinked_at: get_opt(row, 6),
    }
}

fn approval(row: &Row) -> DbResult<ChatAppApproval> {
    let access = serde_json::from_str(&get_text(row, 4))
        .map_err(|error| DbError(format!("a stored chat app approval is not readable: {error}")))?;
    Ok(ChatAppApproval {
        principal_id: get_text(row, 0),
        client_id: get_text(row, 1),
        database_id: get_text(row, 2),
        app_name: get_opt(row, 3),
        access,
        approved_at: get_text(row, 5),
        withdrawn_at: get_opt(row, 6),
    })
}

fn consent(row: &Row) -> Consent {
    Consent {
        consent_id: get_text(row, 0),
        client_id: get_text(row, 1),
        database_id: get_text(row, 2),
        app_name: get_opt(row, 3),
        version: get_text(row, 4),
        text_sha256: get_text(row, 5),
        disclosure: get_text(row, 6),
        given_at: get_text(row, 7),
        withdrawn_at: get_opt(row, 8),
    }
}

impl Directory {
    /// The person with this ID.
    pub async fn principal_by_id(&self, principal_id: &str) -> DbResult<Option<Principal>> {
        let rows = self
            .db
            .query(
                "SELECT principal_id, issuer, subject, display_name, coach_id FROM principals WHERE principal_id = ?1",
                vec![t(principal_id)],
            )
            .await?;
        Ok(rows.first().map(|row| Principal {
            principal_id: get_text(row, 0),
            issuer: get_text(row, 1),
            subject: get_text(row, 2),
            display_name: get_opt(row, 3),
            coach_id: get_text(row, 4),
        }))
    }

    // ---- Computer links ---------------------------------------------------------

    /// Record that a computer links the record `database_id`, or that it linked
    /// again. A computer the athlete unlinked stays unlinked.
    pub async fn link_computer(
        &self,
        principal_id: &str,
        database_id: &str,
        ath_version: &str,
    ) -> DbResult<LinkStanding> {
        let now = now();
        self.db
            .execute(
                "INSERT INTO computer_links (link_id, principal_id, database_id, ath_version, linked_at, last_seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 ON CONFLICT (principal_id, database_id) DO UPDATE
                   SET ath_version = excluded.ath_version, last_seen_at = excluded.last_seen_at
                   WHERE computer_links.unlinked_at IS NULL",
                vec![
                    t(&format!("link_{}", uuid::Uuid::new_v4().simple())),
                    t(principal_id),
                    t(database_id),
                    t(ath_version),
                    t(&now),
                ],
            )
            .await?;
        let rows = self
            .db
            .query(
                &format!("SELECT {LINK_COLUMNS} FROM computer_links WHERE principal_id = ?1 AND database_id = ?2"),
                vec![t(principal_id), t(database_id)],
            )
            .await?;
        let found = rows.first().map(link).ok_or_else(|| DbError("the computer link was not stored".into()))?;
        Ok(if found.unlinked_at.is_some() { LinkStanding::Unlinked } else { LinkStanding::Linked(found) })
    }

    /// Note that a linked computer was seen now.
    pub async fn computer_seen(&self, link_id: &str) -> DbResult<()> {
        self.db
            .execute("UPDATE computer_links SET last_seen_at = ?2 WHERE link_id = ?1", vec![t(link_id), t(&now())])
            .await?;
        Ok(())
    }

    /// Every computer this person linked, unlinked ones too, oldest first.
    /// Forget a link the computer ended with `ath mcp unlink`. Unlike an
    /// unlink on the account page, this does not refuse the computer later.
    pub async fn forget_computer(&self, link_id: &str) -> DbResult<()> {
        self.db.execute("DELETE FROM computer_links WHERE link_id = ?1", vec![t(link_id)]).await?;
        Ok(())
    }

    pub async fn computer_links(&self, principal_id: &str) -> DbResult<Vec<ComputerLink>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {LINK_COLUMNS} FROM computer_links WHERE principal_id = ?1 ORDER BY linked_at, link_id"
                ),
                vec![t(principal_id)],
            )
            .await?;
        Ok(rows.iter().map(link).collect())
    }

    /// Unlink one of this person's computers. False for a link that is not theirs.
    pub async fn unlink_computer(&self, principal_id: &str, link_id: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE computer_links SET unlinked_at = ?3
                 WHERE principal_id = ?1 AND link_id = ?2 AND unlinked_at IS NULL",
                vec![t(principal_id), t(link_id), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }

    /// Allow an unlinked computer to link again.
    pub async fn relink_computer(&self, principal_id: &str, link_id: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE computer_links SET unlinked_at = NULL
                 WHERE principal_id = ?1 AND link_id = ?2 AND unlinked_at IS NOT NULL",
                vec![t(principal_id), t(link_id)],
            )
            .await?;
        Ok(changed == 1)
    }

    // ---- Chat app approvals -------------------------------------------------------

    /// A new link code for a chat app the athlete has not approved. Earlier
    /// codes for the same person and app keep working until one is used, because
    /// the app may call again while the athlete is on the page of an earlier one.
    /// Only the newest [`LIVE_REQUESTS`] are kept.
    pub async fn request_chat_app(
        &self,
        principal_id: &str,
        client_id: &str,
        app_name: Option<&str>,
    ) -> DbResult<String> {
        let code = new_code();
        let now = now();
        let mut transaction = self.db.transaction().await?;
        transaction.execute("DELETE FROM chat_app_requests WHERE expires_at < ?1", vec![t(&now)]).await?;
        transaction
            .execute(
                "DELETE FROM chat_app_requests WHERE principal_id = ?1 AND client_id = ?2 AND code_hash NOT IN (
                   SELECT code_hash FROM chat_app_requests WHERE principal_id = ?1 AND client_id = ?2
                   ORDER BY created_at DESC LIMIT ?3)",
                vec![
                    t(principal_id),
                    t(client_id),
                    athleticstandard::store::replica::SqlValue::Integer(LIVE_REQUESTS - 1),
                ],
            )
            .await?;
        transaction
            .execute(
                "INSERT INTO chat_app_requests (code_hash, principal_id, client_id, app_name, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                vec![
                    t(&hash_code(&code)),
                    t(principal_id),
                    t(client_id),
                    super::opt(app_name),
                    t(&now),
                    t(&later(REQUEST_SECONDS)),
                ],
            )
            .await?;
        transaction.commit().await?;
        Ok(code)
    }

    /// The request a link code names, while it works.
    pub async fn chat_app_request(&self, code: &str) -> DbResult<Option<ChatAppRequest>> {
        let rows = self
            .db
            .query(
                "SELECT principal_id, client_id, app_name, expires_at FROM chat_app_requests
                 WHERE code_hash = ?1 AND expires_at > ?2",
                vec![t(&hash_code(code)), t(&now())],
            )
            .await?;
        Ok(rows.first().map(|row| ChatAppRequest {
            principal_id: get_text(row, 0),
            client_id: get_text(row, 1),
            app_name: get_opt(row, 2),
            expires_at: get_text(row, 3),
        }))
    }

    /// Approve a chat app for one record and keep the consent, in one
    /// transaction. The request's code stops working. An earlier approval for
    /// the same app and record is replaced. The consent names the app as
    /// `consent_name`, the name the sign-in provider knows; the approval keeps
    /// the name the app gave itself.
    #[allow(clippy::too_many_arguments)]
    pub async fn approve_chat_app(
        &self,
        code: &str,
        request: &ChatAppRequest,
        consent_name: &str,
        database_id: &str,
        access: &Access,
        version: &str,
        text_sha256: &str,
        disclosure: &str,
    ) -> DbResult<ChatAppApproval> {
        let now = now();
        let access_text = serde_json::to_string(access).map_err(|error| DbError(error.to_string()))?;
        let mut transaction = self.db.transaction().await?;
        let removed = transaction
            .execute(
                "DELETE FROM chat_app_requests WHERE code_hash = ?1 AND expires_at > ?2",
                vec![t(&hash_code(code)), t(&now)],
            )
            .await?;
        if removed != 1 {
            return Err(DbError("the approval link was already used or has expired".into()));
        }
        // The app's other links end with this one.
        transaction
            .execute(
                "DELETE FROM chat_app_requests WHERE principal_id = ?1 AND client_id = ?2",
                vec![t(&request.principal_id), t(&request.client_id)],
            )
            .await?;
        // An earlier consent for this app and record ends with the new one.
        transaction
            .execute(
                "UPDATE consents SET withdrawn_at = ?4
                 WHERE principal_id = ?1 AND client_id = ?2 AND database_id = ?3 AND withdrawn_at IS NULL",
                vec![t(&request.principal_id), t(&request.client_id), t(database_id), t(&now)],
            )
            .await?;
        transaction
            .execute(
                &format!(
                    "INSERT INTO chat_app_approvals ({APPROVAL_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL)
                     ON CONFLICT (principal_id, client_id, database_id) DO UPDATE
                       SET app_name = excluded.app_name, access = excluded.access,
                           approved_at = excluded.approved_at, withdrawn_at = NULL"
                ),
                vec![
                    t(&request.principal_id),
                    t(&request.client_id),
                    t(database_id),
                    super::opt(request.app_name.as_deref()),
                    t(&access_text),
                    t(&now),
                ],
            )
            .await?;
        transaction
            .execute(
                &format!("INSERT INTO consents ({CONSENT_COLUMNS}, principal_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9)"),
                vec![
                    t(&format!("consent_{}", uuid::Uuid::new_v4().simple())),
                    t(&request.client_id),
                    t(database_id),
                    t(consent_name),
                    t(version),
                    t(text_sha256),
                    t(disclosure),
                    t(&now),
                    t(&request.principal_id),
                ],
            )
            .await?;
        transaction.commit().await?;
        Ok(ChatAppApproval {
            principal_id: request.principal_id.clone(),
            client_id: request.client_id.clone(),
            database_id: database_id.to_string(),
            app_name: request.app_name.clone(),
            access: access.clone(),
            approved_at: now,
            withdrawn_at: None,
        })
    }

    /// This person's approvals, withdrawn ones too, newest first.
    pub async fn chat_app_approvals(&self, principal_id: &str) -> DbResult<Vec<ChatAppApproval>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {APPROVAL_COLUMNS} FROM chat_app_approvals WHERE principal_id = ?1
                     ORDER BY approved_at DESC, client_id, database_id"
                ),
                vec![t(principal_id)],
            )
            .await?;
        rows.iter().map(approval).collect()
    }

    /// The approvals in force for one chat app, newest first.
    pub async fn chat_app_approvals_for(&self, principal_id: &str, client_id: &str) -> DbResult<Vec<ChatAppApproval>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {APPROVAL_COLUMNS} FROM chat_app_approvals
                     WHERE principal_id = ?1 AND client_id = ?2 AND withdrawn_at IS NULL
                     ORDER BY approved_at DESC, database_id"
                ),
                vec![t(principal_id), t(client_id)],
            )
            .await?;
        rows.iter().map(approval).collect()
    }

    /// Withdraw a chat app's approval for one record, and its consent. False
    /// when nothing was in force.
    pub async fn withdraw_chat_app(&self, principal_id: &str, client_id: &str, database_id: &str) -> DbResult<bool> {
        let now = now();
        let mut transaction = self.db.transaction().await?;
        let changed = transaction
            .execute(
                "UPDATE chat_app_approvals SET withdrawn_at = ?4
                 WHERE principal_id = ?1 AND client_id = ?2 AND database_id = ?3 AND withdrawn_at IS NULL",
                vec![t(principal_id), t(client_id), t(database_id), t(&now)],
            )
            .await?;
        transaction
            .execute(
                "UPDATE consents SET withdrawn_at = ?4
                 WHERE principal_id = ?1 AND client_id = ?2 AND database_id = ?3 AND withdrawn_at IS NULL",
                vec![t(principal_id), t(client_id), t(database_id), t(&now)],
            )
            .await?;
        transaction.commit().await?;
        Ok(changed == 1)
    }

    /// Every consent this person gave, newest first.
    pub async fn consents(&self, principal_id: &str) -> DbResult<Vec<Consent>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {CONSENT_COLUMNS} FROM consents WHERE principal_id = ?1 ORDER BY given_at DESC, consent_id"
                ),
                vec![t(principal_id)],
            )
            .await?;
        Ok(rows.iter().map(consent).collect())
    }

    // ---- Page sign-ins and sessions ---------------------------------------------------

    /// Keep a page sign-in until the athlete comes back from the provider.
    pub async fn start_page_sign_in(&self, state: &str, browser: &str, verifier: &str, next: &str) -> DbResult<()> {
        let now = now();
        self.db.execute("DELETE FROM page_sign_ins WHERE expires_at < ?1", vec![t(&now)]).await?;
        self.db
            .execute(
                "INSERT INTO page_sign_ins (state_hash, browser_hash, verifier, next, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                vec![t(&hash_code(state)), t(&hash_code(browser)), t(verifier), t(next), t(&later(SIGN_IN_SECONDS))],
            )
            .await?;
        Ok(())
    }

    /// Read a page sign-in once. It is removed, so a code works only once.
    pub async fn take_page_sign_in(&self, state: &str) -> DbResult<Option<PendingSignIn>> {
        let state_hash = hash_code(state);
        let rows = self
            .db
            .query(
                "SELECT browser_hash, verifier, next FROM page_sign_ins WHERE state_hash = ?1 AND expires_at > ?2",
                vec![t(&state_hash), t(&now())],
            )
            .await?;
        self.db.execute("DELETE FROM page_sign_ins WHERE state_hash = ?1", vec![t(&state_hash)]).await?;
        Ok(rows.first().map(|row| PendingSignIn {
            browser_hash: get_text(row, 0),
            verifier: get_text(row, 1),
            next: get_text(row, 2),
        }))
    }

    /// A new page session for this person: the session key for the cookie.
    pub async fn create_page_session(&self, principal_id: &str) -> DbResult<String> {
        let key = new_code();
        let now = now();
        self.db.execute("DELETE FROM page_sessions WHERE expires_at < ?1", vec![t(&now)]).await?;
        self.db
            .execute(
                "INSERT INTO page_sessions (session_hash, principal_id, csrf, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                vec![t(&hash_code(&key)), t(principal_id), t(&new_code()), t(&now), t(&later(SESSION_SECONDS))],
            )
            .await?;
        Ok(key)
    }

    /// The session a cookie names, while it lasts.
    pub async fn page_session(&self, key: &str) -> DbResult<Option<PageSession>> {
        let rows = self
            .db
            .query(
                "SELECT principal_id, csrf FROM page_sessions WHERE session_hash = ?1 AND expires_at > ?2",
                vec![t(&hash_code(key)), t(&now())],
            )
            .await?;
        Ok(rows.first().map(|row| PageSession { principal_id: get_text(row, 0), csrf: get_text(row, 1) }))
    }

    /// End a page session.
    pub async fn end_page_session(&self, key: &str) -> DbResult<()> {
        self.db.execute("DELETE FROM page_sessions WHERE session_hash = ?1", vec![t(&hash_code(key))]).await?;
        Ok(())
    }
}
