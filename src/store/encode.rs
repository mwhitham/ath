//! Run the record encoder's statements on SQLite.
//!
//! `athleticstandard_core::save` decides the typed row and child rows of a
//! record's current state and the exact statements that store them (D312).
//! This module runs those statements in the write's transaction, and turns
//! the core's SQL values into SQLite's.

use rusqlite::Transaction;

pub use athleticstandard_core::save::{child_rows, table_for, typed_columns, ChildRows, Layout, Sql};

use crate::error::{Error, Result};
use crate::json;
use crate::model::*;

/// The core's SQL value as SQLite's.
pub fn to_sqlite(value: &Sql) -> rusqlite::types::Value {
    match value {
        Sql::Null => rusqlite::types::Value::Null,
        Sql::Integer(value) => rusqlite::types::Value::Integer(*value),
        Sql::Real(value) => rusqlite::types::Value::Real(*value),
        Sql::Text(value) => rusqlite::types::Value::Text(value.clone()),
    }
}

/// Write a record's current typed row and child rows. `record_json` is the
/// exact text stored in the current revision.
pub(crate) fn write_current_state(
    tx: &Transaction<'_>,
    layout: Layout,
    record_id: &str,
    data: &RecordData,
    record_json: &str,
) -> Result<()> {
    let statements =
        athleticstandard_core::save::save_statements(layout, record_id, data, record_json).map_err(Error::refused)?;
    for statement in statements {
        tx.prepare_cached(&statement.sql)?
            .execute(rusqlite::params_from_iter(statement.values.iter().map(to_sqlite)))?;
    }
    Ok(())
}

/// Rebuild a record's typed row and children from its current revision text.
/// This repairs storage; it does not create a new revision.
pub(crate) fn rebuild_from_current_revision(tx: &Transaction<'_>, layout: Layout, record_id: &str) -> Result<()> {
    let (record_type, record_json): (String, String) = tx
        .query_row(
            "SELECT records.record_type, record_revisions.record_json
         FROM records
         JOIN record_revisions
           ON record_revisions.record_id = records.record_id
          AND record_revisions.revision = records.current_revision
         WHERE records.record_id = ?1",
            [record_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                Error::other(format!("record {record_id} is missing its current revision"))
            }
            other => other.into(),
        })?;
    let record_type = RecordType::parse(&record_type)
        .ok_or_else(|| Error::other(format!("record {record_id} has unsupported record type {record_type}")))?;
    let value = json::parse(&record_json)?;
    let data =
        RecordData::decode(record_type, &value).map_err(|error| error.under(&[PathSegment::Key("data".into())]))?;
    write_current_state(tx, layout, record_id, &data, &record_json)
}
