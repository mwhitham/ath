//! The operator's rows in the directory (spec sections 15.4 and 16): the audit
//! log and deletion records.
//!
//! The audit log keeps what each chat app read and changed, and every operator
//! command, with its time and the data categories it touched. It never keeps a
//! value, an input, or a record entry's ID. A deletion record says that a record
//! or an account was deleted, and when its backups expire. It holds no health
//! data.

use serde::Serialize;

use super::{get_opt, get_text, now, opt, t, AccessLogEntry, Directory};
use crate::db::{integer, DbResult, Row};

/// Who did what an audit row records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    /// A chat app through the hosted connector.
    ChatApp,
    /// The operator, with an `ath-host` command.
    Operator,
}

impl Actor {
    pub fn as_str(self) -> &'static str {
        match self {
            Actor::ChatApp => "chat_app",
            Actor::Operator => "operator",
        }
    }
}

/// One row of the audit log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditEvent {
    pub at: String,
    pub actor: String,
    /// The person whose record it was, when there is one.
    pub principal_id: Option<String>,
    /// The chat app, for a chat app's call.
    pub client_id: Option<String>,
    /// The athlete ID of the copy on this host, when the call or command used one.
    pub athlete_id: Option<String>,
    /// The record's database ID.
    pub database_id: Option<String>,
    /// `read` or `change` for a chat app; the command's name for the operator.
    pub action: String,
    /// The tool a chat app called.
    pub tool: Option<String>,
    /// `computer` or `copy`: where a chat app's call ran.
    pub home: Option<String>,
    /// The data categories it touched, never their values.
    pub categories: Vec<String>,
}

/// A deletion record: what was deleted and when, without health data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Deletion {
    pub deletion_id: String,
    /// `record` or `account`.
    pub kind: String,
    pub principal_id: String,
    pub athlete_id: Option<String>,
    pub database_id: Option<String>,
    pub deleted_at: String,
    /// When the last backup that holds it expires under the retention setting.
    pub backups_expire_at: String,
}

const AUDIT_COLUMNS: &str =
    "at, actor, principal_id, client_id, athlete_id, database_id, action, tool, home, categories";

fn audit_event(row: &Row) -> AuditEvent {
    AuditEvent {
        at: get_text(row, 0),
        actor: get_text(row, 1),
        principal_id: get_opt(row, 2),
        client_id: get_opt(row, 3),
        athlete_id: get_opt(row, 4),
        database_id: get_opt(row, 5),
        action: get_text(row, 6),
        tool: get_opt(row, 7),
        home: get_opt(row, 8),
        categories: serde_json::from_str(&get_text(row, 9)).unwrap_or_default(),
    }
}

fn deletion(row: &Row) -> Deletion {
    Deletion {
        deletion_id: get_text(row, 0),
        kind: get_text(row, 1),
        principal_id: get_text(row, 2),
        athlete_id: get_opt(row, 3),
        database_id: get_opt(row, 4),
        deleted_at: get_text(row, 5),
        backups_expire_at: get_text(row, 6),
    }
}

impl Directory {
    /// Add one row to the audit log, at the time now. `at` is ignored.
    pub async fn audit(&self, event: &AuditEvent) -> DbResult<()> {
        let mut categories = event.categories.clone();
        categories.sort();
        categories.dedup();
        self.db
            .execute(
                &format!(
                    "INSERT INTO audit_log (event_id, {AUDIT_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
                ),
                vec![
                    t(&format!("audit_{}", uuid::Uuid::now_v7().simple())),
                    t(&now()),
                    t(&event.actor),
                    opt(event.principal_id.as_deref()),
                    opt(event.client_id.as_deref()),
                    opt(event.athlete_id.as_deref()),
                    opt(event.database_id.as_deref()),
                    t(&event.action),
                    opt(event.tool.as_deref()),
                    opt(event.home.as_deref()),
                    t(&serde_json::to_string(&categories).unwrap_or_else(|_| "[]".to_string())),
                ],
            )
            .await?;
        Ok(())
    }

    /// The audit rows from `from` to `to`, both included, oldest first.
    pub async fn audit_between(&self, from: &str, to: &str) -> DbResult<Vec<AuditEvent>> {
        let rows = self
            .db
            .query(
                &format!("SELECT {AUDIT_COLUMNS} FROM audit_log WHERE at >= ?1 AND at <= ?2 ORDER BY at, event_id"),
                vec![t(from), t(to)],
            )
            .await?;
        Ok(rows.iter().map(audit_event).collect())
    }

    /// The audit rows about this person's records, oldest first.
    pub async fn audit_of(&self, principal_id: &str) -> DbResult<Vec<AuditEvent>> {
        let rows = self
            .db
            .query(
                &format!("SELECT {AUDIT_COLUMNS} FROM audit_log WHERE principal_id = ?1 ORDER BY at, event_id"),
                vec![t(principal_id)],
            )
            .await?;
        Ok(rows.iter().map(audit_event).collect())
    }

    /// Every access log row from `from_day` to `to_day`, both included, with
    /// the athlete it is about.
    pub async fn access_log_days(&self, from_day: &str, to_day: &str) -> DbResult<Vec<(String, AccessLogEntry)>> {
        let rows = self
            .db
            .query(
                "SELECT resource_id, recipient_kind, recipient_id, client_id, category, day, reads, last_read_at
                 FROM access_log WHERE day >= ?1 AND day <= ?2 ORDER BY resource_id, day",
                vec![t(from_day), t(to_day)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|row| {
                let entry = AccessLogEntry {
                    recipient_kind: get_text(row, 1),
                    recipient_id: get_text(row, 2),
                    client_id: get_text(row, 3),
                    category: get_text(row, 4),
                    day: get_text(row, 5),
                    reads: row.get(6).and_then(integer).unwrap_or(0),
                    last_read_at: get_text(row, 7),
                };
                (get_text(row, 0), entry)
            })
            .collect())
    }

    /// Keep a deletion record.
    pub async fn record_deletion(
        &self,
        kind: &str,
        principal_id: &str,
        athlete_id: Option<&str>,
        database_id: Option<&str>,
        backups_expire_at: &str,
    ) -> DbResult<Deletion> {
        let deleted = Deletion {
            deletion_id: format!("deletion_{}", uuid::Uuid::now_v7().simple()),
            kind: kind.to_string(),
            principal_id: principal_id.to_string(),
            athlete_id: athlete_id.map(str::to_string),
            database_id: database_id.map(str::to_string),
            deleted_at: now(),
            backups_expire_at: backups_expire_at.to_string(),
        };
        self.db
            .execute(
                "INSERT INTO deletions (deletion_id, kind, principal_id, athlete_id, database_id, deleted_at, backups_expire_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                vec![
                    t(&deleted.deletion_id),
                    t(&deleted.kind),
                    t(&deleted.principal_id),
                    opt(deleted.athlete_id.as_deref()),
                    opt(deleted.database_id.as_deref()),
                    t(&deleted.deleted_at),
                    t(&deleted.backups_expire_at),
                ],
            )
            .await?;
        Ok(deleted)
    }

    /// Delete every directory row about one record (spec section 15.4): for a
    /// copy on this host, its athlete row, grants, app connections, invitations,
    /// read counts, notices, guardians, moves, erasure notes, and remembered
    /// answers; and the chat app approvals, consents, and computer links of its
    /// database ID. The audit log stays: it holds no values, and an operator
    /// needs it for a breach notice.
    pub async fn delete_record_rows(
        &self,
        owner: &str,
        athlete_id: Option<&str>,
        database_id: Option<&str>,
    ) -> DbResult<()> {
        let mut transaction = self.db.transaction().await?;
        if let Some(athlete_id) = athlete_id {
            for table in [
                "grants",
                "app_connections",
                "invitations",
                "erasure_intents",
                "transfers",
                "service_records",
                "access_log",
                "guardian_invitations",
                "guardians",
                "notices",
                "access_reviews",
                "connection_status",
            ] {
                transaction
                    .execute(&format!("DELETE FROM {table} WHERE resource_id = ?1"), vec![t(athlete_id)])
                    .await?;
            }
            transaction
                .execute(
                    "DELETE FROM host_requests WHERE principal_id = ?1 AND instr(result_json, ?2) > 0",
                    vec![t(owner), t(athlete_id)],
                )
                .await?;
            transaction.execute("DELETE FROM athletes WHERE resource_id = ?1", vec![t(athlete_id)]).await?;
        }
        if let Some(database_id) = database_id {
            for table in ["chat_app_approvals", "consents", "computer_links"] {
                transaction
                    .execute(
                        &format!("DELETE FROM {table} WHERE principal_id = ?1 AND database_id = ?2"),
                        vec![t(owner), t(database_id)],
                    )
                    .await?;
            }
        }
        transaction.commit().await
    }

    /// Delete a person's remaining directory rows, and the person, once each of
    /// their records is deleted: the grants and guardianships they hold for
    /// other people's records, their invitations, remembered answers, chat app
    /// requests, approvals, consents, computer links, page sessions, and the
    /// reads counted for them as a coach.
    pub async fn delete_account_rows(&self, principal_id: &str) -> DbResult<()> {
        let coach_id = self
            .db
            .query("SELECT coach_id FROM principals WHERE principal_id = ?1", vec![t(principal_id)])
            .await?
            .first()
            .map(|row| get_text(row, 0));
        let mut transaction = self.db.transaction().await?;
        let person = vec![t(principal_id)];
        for statement in [
            "DELETE FROM grants WHERE coach_principal_id = ?1",
            "DELETE FROM guardians WHERE guardian_principal_id = ?1",
            "DELETE FROM invitations WHERE created_by = ?1 OR used_by = ?1",
            "DELETE FROM guardian_invitations WHERE created_by = ?1 OR used_by = ?1",
            "DELETE FROM host_requests WHERE principal_id = ?1",
            "DELETE FROM chat_app_requests WHERE principal_id = ?1",
            "DELETE FROM chat_app_approvals WHERE principal_id = ?1",
            "DELETE FROM consents WHERE principal_id = ?1",
            "DELETE FROM computer_links WHERE principal_id = ?1",
            "DELETE FROM page_sessions WHERE principal_id = ?1",
            "DELETE FROM access_log WHERE recipient_id = ?1",
        ] {
            transaction.execute(statement, person.clone()).await?;
        }
        if let Some(coach_id) = coach_id {
            transaction.execute("DELETE FROM access_log WHERE recipient_id = ?1", vec![t(&coach_id)]).await?;
        }
        transaction.execute("DELETE FROM principals WHERE principal_id = ?1", person).await?;
        transaction.commit().await
    }

    /// Every athlete row this person owns, in any state, retired ones too.
    pub async fn all_athletes_of(&self, principal_id: &str) -> DbResult<Vec<super::Athlete>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {} FROM athletes WHERE owner_principal_id = ?1 ORDER BY resource_id",
                    super::ATHLETE_COLUMNS
                ),
                vec![t(principal_id)],
            )
            .await?;
        Ok(rows.iter().map(super::athlete).collect())
    }

    /// True when the host knows this person: they own a record here, used an
    /// invitation, or have a linked computer or an approved chat app.
    pub async fn knows(&self, principal_id: &str) -> DbResult<bool> {
        let rows = self
            .db
            .query(
                "SELECT EXISTS (SELECT 1 FROM athletes WHERE owner_principal_id = ?1 AND state <> 'staged')
                     OR EXISTS (SELECT 1 FROM invitations WHERE used_by = ?1)
                     OR EXISTS (SELECT 1 FROM computer_links WHERE principal_id = ?1)
                     OR EXISTS (SELECT 1 FROM chat_app_approvals WHERE principal_id = ?1)",
                vec![t(principal_id)],
            )
            .await?;
        Ok(crate::db::first_integer(&rows).unwrap_or(0) != 0)
    }

    /// Every deletion record, oldest first.
    pub async fn deletions(&self) -> DbResult<Vec<Deletion>> {
        let rows = self
            .db
            .query(
                "SELECT deletion_id, kind, principal_id, athlete_id, database_id, deleted_at, backups_expire_at
                 FROM deletions ORDER BY deleted_at, deletion_id",
                Vec::new(),
            )
            .await?;
        Ok(rows.iter().map(deletion).collect())
    }
}
