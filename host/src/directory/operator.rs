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
