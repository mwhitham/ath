//! Deletion requests (spec section 15.4, D401).
//!
//! The host saves a request before it deletes anything that an athlete asked
//! to delete on the account page, and marks each step when it is done. A
//! deletion that stops partway is finished later: when the host starts, or
//! when the athlete asks again on the account page. Every step can run again,
//! and a part that is already gone counts as deleted. A request goes in the
//! same transaction that keeps its deletion record, so the deletion record is
//! written once, and only for what was deleted.

use athleticstandard::store::replica::SqlValue;
use serde::Serialize;

use super::{get_opt, get_text, now, opt, t, Directory};
use crate::db::{integer, DbResult, Row, Tx};

/// One deletion the athlete asked for and the host has not finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeletionRequest {
    /// Also the ID of the deletion record it leaves.
    pub request_id: String,
    /// `record` or `account`.
    pub kind: String,
    pub principal_id: String,
    /// The copy on this host, for a record that has one.
    pub athlete_id: Option<String>,
    /// The record's database ID, when the host knows it.
    pub database_id: Option<String>,
    /// True when the chat app approvals, consents, and computer link of
    /// `database_id` go too. False while another copy of the same record
    /// stays on this host and still uses them.
    pub shared_rows: bool,
    pub requested_at: String,
    /// When the record's photos in the bucket were deleted.
    pub photos_deleted_at: Option<String>,
    /// When the record's database and its files on this machine were deleted.
    pub storage_deleted_at: Option<String>,
}

/// What one record deletion names: a copy on this host, a record only on a
/// linked computer, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionTarget {
    pub athlete_id: Option<String>,
    pub database_id: Option<String>,
    pub shared_rows: bool,
}

/// A step of a record deletion that is marked when it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeletionStep {
    /// The photos in the bucket. They go before the database, which lists them.
    Photos,
    /// The database and the record's files on this machine.
    Storage,
}

const REQUEST_COLUMNS: &str = "request_id, kind, principal_id, athlete_id, database_id, shared_rows, requested_at, photos_deleted_at, storage_deleted_at";

fn request(row: &Row) -> DeletionRequest {
    DeletionRequest {
        request_id: get_text(row, 0),
        kind: get_text(row, 1),
        principal_id: get_text(row, 2),
        athlete_id: get_opt(row, 3),
        database_id: get_opt(row, 4),
        shared_rows: row.get(5).and_then(integer).unwrap_or(1) != 0,
        requested_at: get_text(row, 6),
        photos_deleted_at: get_opt(row, 7),
        storage_deleted_at: get_opt(row, 8),
    }
}

impl Directory {
    /// Save a request for each record, and one for the whole account when
    /// `account` is true, in one transaction. A record or an account that has
    /// an unfinished request already keeps it. Returns the requests in the
    /// order given, the account's last.
    pub async fn request_deletions(
        &self,
        principal_id: &str,
        targets: &[DeletionTarget],
        account: bool,
    ) -> DbResult<Vec<DeletionRequest>> {
        let mut transaction = self.db.transaction().await?;
        let mut requests = Vec::new();
        for target in targets.iter().map(Some).chain(account.then_some(None)) {
            let (kind, athlete_id, database_id, shared) = match target {
                Some(target) => {
                    ("record", target.athlete_id.as_deref(), target.database_id.as_deref(), target.shared_rows)
                }
                None => ("account", None, None, true),
            };
            transaction
                .execute(
                    &format!(
                        "INSERT INTO deletion_requests ({REQUEST_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, NULL)
                         ON CONFLICT DO NOTHING"
                    ),
                    vec![
                        t(&format!("deletion_{}", uuid::Uuid::now_v7().simple())),
                        t(kind),
                        t(principal_id),
                        opt(athlete_id),
                        opt(database_id),
                        SqlValue::Integer(i64::from(shared)),
                        t(&now()),
                    ],
                )
                .await?;
            let rows = match (kind, athlete_id) {
                ("record", Some(athlete_id)) => {
                    transaction
                        .query(
                            &format!("SELECT {REQUEST_COLUMNS} FROM deletion_requests WHERE athlete_id = ?1"),
                            vec![t(athlete_id)],
                        )
                        .await?
                }
                ("record", None) => {
                    transaction
                        .query(
                            &format!(
                                "SELECT {REQUEST_COLUMNS} FROM deletion_requests
                                 WHERE kind = 'record' AND athlete_id IS NULL AND principal_id = ?1 AND database_id = ?2"
                            ),
                            vec![t(principal_id), opt(database_id)],
                        )
                        .await?
                }
                _ => {
                    transaction
                        .query(
                            &format!(
                                "SELECT {REQUEST_COLUMNS} FROM deletion_requests WHERE kind = 'account' AND principal_id = ?1"
                            ),
                            vec![t(principal_id)],
                        )
                        .await?
                }
            };
            let saved = rows
                .first()
                .map(request)
                .ok_or_else(|| crate::db::DbError("a deletion request was not stored".into()))?;
            requests.push(saved);
        }
        transaction.commit().await?;
        Ok(requests)
    }

    /// Unfinished deletions, of this person or with `None` of everyone:
    /// records first, then accounts, oldest first.
    pub async fn open_deletions(&self, principal_id: Option<&str>) -> DbResult<Vec<DeletionRequest>> {
        let (filter, params) = match principal_id {
            Some(principal_id) => ("WHERE principal_id = ?1", vec![t(principal_id)]),
            None => ("", Vec::new()),
        };
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {REQUEST_COLUMNS} FROM deletion_requests {filter}
                     ORDER BY kind = 'account', requested_at, request_id"
                ),
                params,
            )
            .await?;
        Ok(rows.iter().map(request).collect())
    }

    /// One unfinished deletion, or `None` once it is finished.
    pub async fn deletion_request(&self, request_id: &str) -> DbResult<Option<DeletionRequest>> {
        let rows = self
            .db
            .query(
                &format!("SELECT {REQUEST_COLUMNS} FROM deletion_requests WHERE request_id = ?1"),
                vec![t(request_id)],
            )
            .await?;
        Ok(rows.first().map(request))
    }

    /// True while an unfinished deletion names this copy.
    pub async fn deleting(&self, athlete_id: &str) -> DbResult<bool> {
        let rows =
            self.db.query("SELECT count(*) FROM deletion_requests WHERE athlete_id = ?1", vec![t(athlete_id)]).await?;
        Ok(crate::db::first_integer(&rows).unwrap_or(0) > 0)
    }

    /// Mark one step of a record deletion as done. A step marked before keeps
    /// its first time.
    pub async fn deletion_step_done(&self, request_id: &str, step: DeletionStep) -> DbResult<()> {
        let column = match step {
            DeletionStep::Photos => "photos_deleted_at",
            DeletionStep::Storage => "storage_deleted_at",
        };
        self.db
            .execute(
                &format!("UPDATE deletion_requests SET {column} = coalesce({column}, ?2) WHERE request_id = ?1"),
                vec![t(request_id), t(&now())],
            )
            .await?;
        Ok(())
    }

    /// The last step of a record deletion, in one transaction: delete the
    /// record's directory rows, keep its deletion record, and remove the
    /// request. The shared rows of its database ID go only when
    /// `shared_rows` is true.
    pub async fn finish_record_deletion(&self, request: &DeletionRequest, backups_expire_at: &str) -> DbResult<()> {
        let mut transaction = self.db.transaction().await?;
        let database_id = if request.shared_rows { request.database_id.as_deref() } else { None };
        Self::delete_record_rows_in(
            &mut transaction,
            &request.principal_id,
            request.athlete_id.as_deref(),
            database_id,
        )
        .await?;
        Self::keep_deletion(&mut transaction, request, backups_expire_at).await?;
        transaction.commit().await
    }

    /// The last step of an account deletion, in one transaction: delete the
    /// person's remaining rows and the person, keep the deletion record, and
    /// remove the request.
    pub async fn finish_account_deletion(&self, request: &DeletionRequest, backups_expire_at: &str) -> DbResult<()> {
        let mut transaction = self.db.transaction().await?;
        Self::delete_account_rows_in(&mut transaction, &request.principal_id).await?;
        Self::keep_deletion(&mut transaction, request, backups_expire_at).await?;
        transaction.commit().await
    }

    /// Keep the deletion record of a request, under the request's ID, and
    /// remove the request. A deletion record kept already stays as it is.
    async fn keep_deletion(transaction: &mut Tx, request: &DeletionRequest, backups_expire_at: &str) -> DbResult<()> {
        transaction
            .execute(
                "INSERT INTO deletions (deletion_id, kind, principal_id, athlete_id, database_id, deleted_at, backups_expire_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (deletion_id) DO NOTHING",
                vec![
                    t(&request.request_id),
                    t(&request.kind),
                    t(&request.principal_id),
                    opt(request.athlete_id.as_deref()),
                    opt(request.database_id.as_deref()),
                    t(&now()),
                    t(backups_expire_at),
                ],
            )
            .await?;
        transaction
            .execute("DELETE FROM deletion_requests WHERE request_id = ?1", vec![t(&request.request_id)])
            .await?;
        Ok(())
    }
}
