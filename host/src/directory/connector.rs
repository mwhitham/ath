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

/// A computer that links its record to this host (spec section 15.2). A
/// person has one row for each record: the computer that last ran `ath mcp
/// link` for it holds it (D407).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComputerLink {
    pub link_id: String,
    pub principal_id: String,
    /// The database ID of the record on the computer.
    pub database_id: String,
    pub ath_version: String,
    pub linked_at: String,
    pub last_seen_at: String,
    /// Set when the athlete unlinked the computer on the account page, or
    /// deleted its record there. The host then refuses it until the athlete
    /// allows it again there (D408).
    pub unlinked_at: Option<String>,
    /// The link identity of the computer that holds the link: a random ID that
    /// `ath mcp link` made. `None` for a computer that sent none.
    pub computer_id: Option<String>,
    /// Why the link is unlinked: `page` when the athlete unlinked it on the
    /// account page, `deletion` when the athlete deleted its record there.
    pub unlinked_by: Option<String>,
}

impl ComputerLink {
    /// True when the athlete deleted this link's record on the account page.
    pub fn record_deleted(&self) -> bool {
        self.unlinked_by.as_deref() == Some(UNLINKED_BY_DELETION)
    }
}

/// The answer to a computer that asks to link.
pub enum LinkStanding {
    Linked(Box<ComputerLink>),
    /// The athlete unlinked this computer on the account page, or deleted its
    /// record there.
    Unlinked {
        record_deleted: bool,
    },
    /// Another computer holds the record's link: one that ran `ath mcp link`
    /// after this one.
    OtherComputer,
}

/// What the host did with a computer's goodbye from `ath mcp unlink`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Farewell {
    /// The host forgot this computer's link.
    Forgot,
    /// The link is unlinked, and stays so until the athlete allows it again.
    Unlinked { record_deleted: bool },
    /// Another computer holds the record's link, and keeps it.
    OtherComputer,
    /// The host has no link of this record for this person.
    NoLink,
}

/// The `unlinked_by` of a link whose record the athlete deleted.
const UNLINKED_BY_DELETION: &str = "deletion";

/// Unlink every computer link of one record, because the athlete deleted the
/// record on the account page: `?1` the person, `?2` the database ID, `?3`
/// the time. The rows stay, so a computer that was asleep is refused when it
/// wakes until the athlete allows it again (D408).
pub(super) const UNLINK_DELETED_RECORD: &str = "UPDATE computer_links
   SET unlinked_at = coalesce(unlinked_at, ?3), unlinked_by = 'deletion'
   WHERE principal_id = ?1 AND database_id = ?2";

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

const LINK_COLUMNS: &str =
    "link_id, principal_id, database_id, ath_version, linked_at, last_seen_at, unlinked_at, computer_id, unlinked_by";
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
        computer_id: get_opt(row, 7),
        unlinked_by: get_opt(row, 8),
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

    /// The person that a computer's sign-in names, for `/v1/links`, created on
    /// first sight as [`Directory::principal`] does. `None` for a person whose
    /// account was deleted on the account page and who has not signed in to
    /// the host since: a computer that wakes then cannot make the person and
    /// its link again by itself (D408).
    pub async fn linking_principal(
        &self,
        issuer: &str,
        subject: &str,
        display_name: Option<&str>,
    ) -> DbResult<Option<Principal>> {
        let principal_id = super::principal_id_for(issuer, subject);
        if self.principal_by_id(&principal_id).await?.is_none() {
            let rows = self
                .db
                .query(
                    "SELECT EXISTS (SELECT 1 FROM deletions WHERE kind = 'account' AND principal_id = ?1)",
                    vec![t(&principal_id)],
                )
                .await?;
            if crate::db::first_integer(&rows).unwrap_or(0) != 0 {
                return Ok(None);
            }
        }
        self.principal(issuer, subject, display_name).await.map(Some)
    }

    /// Record that a computer links the record `database_id`, or that it linked
    /// again (D407). `computer_id` is the computer's link identity, and
    /// `new_link` is true for the check `ath mcp link` makes. A new link takes
    /// the record's row for this computer, or makes it. A hello from `ath mcp
    /// link --run` links only while the row names this computer, so an old
    /// computer that wakes does not take the link back. It never makes a row:
    /// `None` when there is none, as after the computer that held the link said
    /// goodbye. A computer with no identity makes the row as before. A computer
    /// the athlete unlinked, or whose record the athlete deleted, stays
    /// unlinked.
    pub async fn link_computer(
        &self,
        principal_id: &str,
        database_id: &str,
        ath_version: &str,
        computer_id: Option<&str>,
        new_link: bool,
    ) -> DbResult<Option<LinkStanding>> {
        let now = now();
        // The SELECT gives no row for a `--run` hello with an identity when the
        // record has no row, so nothing is inserted. With a row, it gives one,
        // and the conflict updates the row on the conditions below.
        self.db
            .execute(
                "INSERT INTO computer_links
                   (link_id, principal_id, database_id, ath_version, linked_at, last_seen_at, computer_id)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?5, ?6
                 WHERE ?7 = 1 OR ?6 IS NULL
                    OR EXISTS (SELECT 1 FROM computer_links WHERE principal_id = ?2 AND database_id = ?3)
                 ON CONFLICT (principal_id, database_id) DO UPDATE
                   SET ath_version = excluded.ath_version, last_seen_at = excluded.last_seen_at,
                       computer_id = excluded.computer_id,
                       linked_at = CASE WHEN ?7 = 1 THEN excluded.linked_at ELSE computer_links.linked_at END
                   WHERE computer_links.unlinked_at IS NULL
                     AND (?7 = 1 OR computer_links.computer_id IS excluded.computer_id)",
                vec![
                    t(&format!("link_{}", uuid::Uuid::new_v4().simple())),
                    t(principal_id),
                    t(database_id),
                    t(ath_version),
                    t(&now),
                    super::opt(computer_id),
                    athleticstandard::store::replica::SqlValue::Integer(i64::from(new_link)),
                ],
            )
            .await?;
        self.link_standing(principal_id, database_id, computer_id).await
    }

    /// How a link's row stands for the computer with `computer_id`.
    fn standing(found: ComputerLink, computer_id: Option<&str>) -> LinkStanding {
        if found.unlinked_at.is_some() {
            LinkStanding::Unlinked { record_deleted: found.record_deleted() }
        } else if found.computer_id.as_deref() != computer_id {
            LinkStanding::OtherComputer
        } else {
            LinkStanding::Linked(Box::new(found))
        }
    }

    /// How the row of this person's record stands now for the computer with
    /// `computer_id`, without changing it. `None` when there is no row.
    pub async fn link_standing(
        &self,
        principal_id: &str,
        database_id: &str,
        computer_id: Option<&str>,
    ) -> DbResult<Option<LinkStanding>> {
        Ok(self.computer_link_of(principal_id, database_id).await?.map(|found| Self::standing(found, computer_id)))
    }

    /// This person's link row for one record, if any.
    pub async fn computer_link_of(&self, principal_id: &str, database_id: &str) -> DbResult<Option<ComputerLink>> {
        let rows = self
            .db
            .query(
                &format!("SELECT {LINK_COLUMNS} FROM computer_links WHERE principal_id = ?1 AND database_id = ?2"),
                vec![t(principal_id), t(database_id)],
            )
            .await?;
        Ok(rows.first().map(link))
    }

    /// Note that a linked computer was seen now. A computer whose link another
    /// computer took leaves the row as it is.
    pub async fn computer_seen(&self, link_id: &str, computer_id: Option<&str>) -> DbResult<()> {
        self.db
            .execute(
                "UPDATE computer_links SET last_seen_at = ?2 WHERE link_id = ?1 AND computer_id IS ?3",
                vec![t(link_id), t(&now()), super::opt(computer_id)],
            )
            .await?;
        Ok(())
    }

    /// Forget a link the computer with `computer_id` ended with `ath mcp
    /// unlink`. Unlike an unlink on the account page, this does not refuse the
    /// computer later. Only a row that names this computer and is not unlinked
    /// goes, so a goodbye from an old computer never ends the link of the
    /// computer that holds the record now (D407).
    pub async fn forget_computer(
        &self,
        principal_id: &str,
        database_id: &str,
        computer_id: Option<&str>,
    ) -> DbResult<Farewell> {
        let removed = self
            .db
            .execute(
                "DELETE FROM computer_links
                 WHERE principal_id = ?1 AND database_id = ?2 AND computer_id IS ?3 AND unlinked_at IS NULL",
                vec![t(principal_id), t(database_id), super::opt(computer_id)],
            )
            .await?;
        if removed == 1 {
            return Ok(Farewell::Forgot);
        }
        Ok(match self.link_standing(principal_id, database_id, computer_id).await? {
            None | Some(LinkStanding::Linked(_)) => Farewell::NoLink,
            Some(LinkStanding::Unlinked { record_deleted }) => Farewell::Unlinked { record_deleted },
            Some(LinkStanding::OtherComputer) => Farewell::OtherComputer,
        })
    }

    /// Unlink every computer link of one record, because the athlete is
    /// deleting the record on the account page. The host does this before it
    /// ends the record's live links, so a computer that links again meanwhile
    /// is refused. The deletion's last step does it again in its transaction.
    pub async fn unlink_deleted_record(&self, principal_id: &str, database_id: &str) -> DbResult<()> {
        self.db.execute(UNLINK_DELETED_RECORD, vec![t(principal_id), t(database_id), t(&now())]).await?;
        Ok(())
    }

    /// Every computer this person linked, unlinked ones too, oldest first.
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
                "UPDATE computer_links SET unlinked_at = ?3, unlinked_by = 'page'
                 WHERE principal_id = ?1 AND link_id = ?2 AND unlinked_at IS NULL",
                vec![t(principal_id), t(link_id), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }

    /// Allow an unlinked computer to link again, also one whose record the
    /// athlete deleted.
    pub async fn relink_computer(&self, principal_id: &str, link_id: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE computer_links SET unlinked_at = NULL, unlinked_by = NULL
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
