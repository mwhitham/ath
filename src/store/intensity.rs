//! The intensity reference in effect on a date (D294).
//!
//! Among the intensity references known at a time, with the same quantity,
//! sport, machine, and movement, and with no `environment` or `after`, the one
//! in effect is the one with the latest `effective_date` on or before the date.
//! A tie is refused, because the record cannot say which one the athlete meant.
//! A value with `environment` or `after` applies only when a plan or an app
//! names it, so it is never picked here. `machine: unknown` never matches
//! (D295), and only a record whose `authorship.status` is `active` counts.
//!
//! "Known at a time" uses the knowledge time of each revision
//! (`record_revisions.became_known_at`), as the as-of queries do: a value saved
//! after the session started does not change the targets of that session
//! (D300). A record deleted by then does not count.

use rusqlite::Connection;

use super::read::current_from_row;
use crate::error::{Error, Result};
use crate::model::{CurrentRecord, IntensityQuantity, IntensityReferenceData, Machine, RecordData, RecordType, Sport};

/// What to look up.
#[derive(Debug, Clone, PartialEq)]
pub struct InEffectQuery {
    pub quantity: IntensityQuantity,
    pub sport: Option<Sport>,
    pub machine: Option<Machine>,
    /// For `one_rep_max`: the movement, in the same words as strength sets.
    pub movement: Option<String>,
    /// The calendar date the value must be in effect on.
    pub on_date: String,
    /// The knowledge cut-off as a normalized UTC timestamp, or none for what
    /// the database holds now.
    pub known_at: Option<String>,
}

/// The value in effect, and the exact revision it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct InEffect {
    pub record: CurrentRecord,
    pub data: IntensityReferenceData,
}

/// The intensity reference in effect, or none. Two values with the same latest
/// effective date are refused.
pub fn in_effect(connection: &Connection, query: &InEffectQuery) -> Result<Option<InEffect>> {
    if query.machine == Some(Machine::Unknown) {
        return Ok(None);
    }
    if !crate::model::time::is_calendar_date(&query.on_date) {
        return Err(Error::refused(format!("{} is not a calendar date", query.on_date)));
    }
    // For each intensity reference, the newest revision known by the cut-off.
    let mut statement = connection.prepare_cached(
        "SELECT records.record_id, records.record_type, record_revisions.revision, records.created_at,
                0 AS is_deleted, record_revisions.record_json, record_revisions.extensions_json
         FROM records
         JOIN record_revisions ON record_revisions.record_id = records.record_id
         WHERE records.record_type = 'intensity_reference'
           AND json_extract(record_revisions.record_json, '$.quantity') = ?1
           AND (?2 IS NULL OR record_revisions.became_known_at <= ?2)
           AND record_revisions.revision = (
             SELECT max(later.revision) FROM record_revisions AS later
             WHERE later.record_id = records.record_id
               AND (?2 IS NULL OR later.became_known_at <= ?2))
           AND NOT EXISTS (
             SELECT 1 FROM record_deletions
             WHERE record_deletions.record_id = records.record_id
               AND (?2 IS NULL OR record_deletions.deleted_at <= ?2))
         ORDER BY records.record_id",
    )?;
    let mut rows = statement.query(rusqlite::params![query.quantity.as_str(), query.known_at])?;
    let mut best: Vec<InEffect> = Vec::new();
    while let Some(row) = rows.next()? {
        let record = current_from_row(row)?;
        let RecordData::IntensityReference(data) = record.data.clone() else { continue };
        if !matches(&data, query) {
            continue;
        }
        match best.first() {
            Some(first) if first.data.effective_date > data.effective_date => {}
            Some(first) if first.data.effective_date == data.effective_date => best.push(InEffect { record, data }),
            _ => best = vec![InEffect { record, data }],
        }
    }
    match best.len() {
        0 => Ok(None),
        1 => Ok(best.pop()),
        _ => Err(Error::refused(format!(
            "{} intensity references for {} take effect on {}: {}. Correct or cancel all but one.",
            best.len(),
            query.quantity.as_str(),
            best[0].data.effective_date,
            best.iter().map(|found| found.record.record_id.as_str()).collect::<Vec<_>>().join(", ")
        ))),
    }
}

fn matches(data: &IntensityReferenceData, query: &InEffectQuery) -> bool {
    data.authorship.status.as_str() == "active"
        && data.environment.is_none()
        && data.after.is_none()
        && data.effective_date.as_str() <= query.on_date.as_str()
        && data.sport == query.sport
        && data.machine == query.machine
        && data.machine != Some(Machine::Unknown)
        && data.movement == query.movement
}

/// The current revision of one intensity reference, by ID. A plan that pins a
/// target to one record uses this (D300).
pub fn pinned(connection: &Connection, record_id: &str, revision: u64) -> Result<Option<InEffect>> {
    let mut statement = connection.prepare_cached(
        "SELECT records.record_id, records.record_type, record_revisions.revision, records.created_at,
                records.is_deleted, record_revisions.record_json, record_revisions.extensions_json
         FROM records
         JOIN record_revisions ON record_revisions.record_id = records.record_id
         WHERE records.record_id = ?1 AND record_revisions.revision = ?2 AND records.record_type = ?3",
    )?;
    let mut rows =
        statement.query(rusqlite::params![record_id, revision as i64, RecordType::IntensityReference.as_str()])?;
    let record = match rows.next()? {
        Some(row) => Some(current_from_row(row)?),
        None => None,
    };
    Ok(record.and_then(|record| match record.data.clone() {
        RecordData::IntensityReference(data) => Some(InEffect { record, data }),
        _ => None,
    }))
}

impl super::Store {
    /// The intensity reference in effect, as [`in_effect`] defines it, read
    /// from one snapshot.
    pub fn intensity_in_effect(&self, query: &InEffectQuery) -> Result<Option<InEffect>> {
        in_effect(self.connection(), query)
    }

    /// One exact revision of an intensity reference, for a target pinned to it.
    pub fn pinned_intensity_reference(&self, record_id: &str, revision: u64) -> Result<Option<InEffect>> {
        pinned(self.connection(), record_id, revision)
    }
}
