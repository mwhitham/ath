//! Record writes: creation, correction, deletion, and provider import keys.
//!
//! A caller describes a complete change. The store checks every expectation,
//! validates every record, writes revisions and current state through the one
//! encoder, checks relationships, and advances the database revision once.
//! Callers cannot run these steps separately. A workout saved with `route`
//! has its route moved into recordings in the same change (`routes`, D349).

use rusqlite::{params, OptionalExtension, Transaction};

use super::encode::{self, Layout};
use super::Store;
use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::model::*;

/// A new record.
#[derive(Debug, Clone)]
pub struct NewRecord {
    pub data: RecordData,
    pub extensions: Option<Extensions>,
    pub record_id: Option<String>,
    pub created_at: Option<String>,
    pub became_known_at: Option<String>,
    pub became_known_at_basis: BecameKnownAtBasis,
    pub changed_by: RecordActor,
}

impl NewRecord {
    pub fn new(data: RecordData, changed_by: RecordActor) -> Self {
        NewRecord {
            data,
            extensions: None,
            record_id: None,
            created_at: None,
            became_known_at: None,
            became_known_at_basis: BecameKnownAtBasis::LocalWrite,
            changed_by,
        }
    }
}

/// What a correction does with existing extensions.
#[derive(Debug, Clone, PartialEq)]
pub enum ExtensionsUpdate {
    /// Keep the current revision's extensions.
    Keep,
    /// Replace them; `None` removes them.
    Set(Option<Extensions>),
}

/// How a stale correction is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleStyle {
    /// A direct correction names the current and expected revisions.
    Revision,
    /// A previewed batch says the record changed after the preview.
    Preview,
}

/// A new revision of an existing record.
#[derive(Debug, Clone)]
pub struct Correction {
    pub record_id: String,
    pub expected_revision: u64,
    pub data: RecordData,
    pub extensions: ExtensionsUpdate,
    pub changed_by: RecordActor,
    pub became_known_at: Option<String>,
    pub became_known_at_basis: BecameKnownAtBasis,
    pub stale_style: StaleStyle,
}

/// A normal deletion: the record and history stay, hidden from active views.
#[derive(Debug, Clone)]
pub struct Deletion {
    pub record_id: String,
    pub expected_revision: u64,
    pub deleted_by: RecordActor,
    pub deleted_at: Option<String>,
}

/// One complete logical change.
#[derive(Debug, Clone, Default)]
pub struct Changes {
    /// Refuse when the database revision is not this value.
    pub expected_database_revision: Option<u64>,
    /// Refuse when any of these records is not at this revision or is deleted.
    pub expected_current_revisions: Vec<(String, u64)>,
    pub creates: Vec<NewRecord>,
    pub corrections: Vec<Correction>,
    pub deletions: Vec<Deletion>,
    pub import_keys: Vec<RecordImportKey>,
    /// Refuse unless the access epoch is this value. A host sets it for a write made
    /// under a grant, so a write ordered after a revocation fails (D262).
    pub expected_access_epoch: Option<u64>,
    /// Record the host request that made this change, in the same transaction (D261).
    pub receipt: Option<super::hosting::WriteReceipt>,
    /// The readings of each device recording this change creates or
    /// corrects (D305). A correction without readings keeps the current ones.
    pub recording_readings: Vec<super::recording::RecordingReadings>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.creates.is_empty()
            && self.corrections.is_empty()
            && self.deletions.is_empty()
            && self.import_keys.is_empty()
    }
}

/// The result of a write.
#[derive(Debug, Clone)]
pub struct Applied {
    /// Created and corrected records, in the order they were written.
    pub records: Vec<CurrentRecord>,
    pub database_revision: u64,
}

impl Store {
    /// Apply a complete change in one transaction.
    pub fn apply(&mut self, changes: Changes) -> Result<Applied> {
        if changes.is_empty() {
            return Err(Error::other("A write needs at least one change"));
        }
        let layout = self.layout();
        self.transaction(|tx| apply_in(tx, layout, changes))
    }
}

/// Apply a change inside an existing transaction. Package restore and imports
/// call this when they own a larger transaction.
pub(crate) fn apply_in(tx: &Transaction<'_>, layout: Layout, mut changes: Changes) -> Result<Applied> {
    if let Some(expected) = changes.expected_access_epoch {
        super::hosting::check_access_epoch(tx, expected)?;
    }
    let receipt = changes.receipt.take();
    let records = write_in(tx, layout, changes)?;
    let database_revision = advance_database_revision(tx)?;
    let applied = Applied { records, database_revision };
    if let Some(receipt) = receipt {
        super::hosting::insert_receipt(tx, &receipt, &applied)?;
    }
    Ok(applied)
}

/// Advance the database revision once for a complete logical change.
pub(crate) fn advance_database_revision(tx: &Transaction<'_>) -> Result<u64> {
    tx.execute("UPDATE database_state SET current_revision = current_revision + 1 WHERE singleton_id = 1", [])?;
    super::database_revision(tx)
}

/// Check and write one part of a change without advancing the database
/// revision. A provider import writes a large plan in bounded batches inside
/// one transaction, then calls `advance_database_revision` once. Callers
/// outside this crate use `apply_in`, which always does both.
pub(crate) fn write_in(tx: &Transaction<'_>, layout: Layout, changes: Changes) -> Result<Vec<CurrentRecord>> {
    if let Some(expected) = changes.expected_database_revision {
        if super::database_revision(tx)? != expected {
            return Err(Error::stale("Database changed after provider import preview; preview it again"));
        }
    }
    for (record_id, revision) in &changes.expected_current_revisions {
        let row: Option<(i64, i64)> = tx
            .query_row("SELECT current_revision, is_deleted FROM records WHERE record_id = ?1", [record_id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        match row {
            None => return Err(Error::stale(format!("Expected record does not exist: {record_id}"))),
            Some((current, deleted)) if current as u64 != *revision || deleted != 0 => {
                return Err(Error::stale(format!("Record {record_id} changed after preview; preview it again")));
            }
            _ => {}
        }
    }

    let now = time::now_utc();
    let mut written = Vec::new();
    // Attachments first: other records in the same change may link to them.
    let (attachments, others): (Vec<NewRecord>, Vec<NewRecord>) =
        changes.creates.into_iter().partition(|create| create.data.record_type() == RecordType::Attachment);
    let readings = &changes.recording_readings;
    for create in attachments {
        written.push(insert_record(tx, layout, create, &now, readings)?);
    }
    for correction in changes.corrections {
        written.push(correct_record(tx, layout, correction, &now, readings)?);
    }
    for create in others {
        written.push(insert_record(tx, layout, create, &now, readings)?);
    }
    for deletion in changes.deletions {
        delete_record(tx, deletion, &now)?;
    }
    for key in changes.import_keys {
        insert_import_key(tx, &key)?;
    }
    for record in &written {
        validate_relationships(tx, &record.data)?;
    }
    // A workout saved with `route` is saved as sent, then its route moves
    // into recordings in the same write, as migration step 10 moves stored
    // routes (D349). The workout's entry becomes its new revision, and the
    // recordings follow.
    let carried: Vec<String> = written
        .iter()
        .filter(|record| matches!(&record.data, RecordData::WorkoutSession(workout) if workout.route.is_some()))
        .map(|record| record.record_id.clone())
        .collect();
    if !carried.is_empty() {
        for record in super::routes::move_routes(tx, layout, super::routes::Scope::Only(&carried))? {
            match written.iter_mut().find(|existing| existing.record_id == record.record_id) {
                Some(existing) => *existing = record,
                None => written.push(record),
            }
        }
    }
    Ok(written)
}

fn checked_timestamp(value: Option<String>, fallback: &str, name: &str) -> Result<String> {
    let value = value.unwrap_or_else(|| fallback.to_string());
    if !time::is_utc_timestamp(&value) {
        return Err(Error::Invalid(ValidationError::single(
            vec![PathSegment::Key(name.into())],
            "Invalid ISO datetime",
        )));
    }
    Ok(value)
}

/// Validate a complete current record exactly as a package reader would.
fn checked_record(record: CurrentRecord) -> Result<CurrentRecord> {
    Ok(CurrentRecord::from_value(&record.to_value())?)
}

/// Check what each reference from inside a record's data points to (SQL
/// schema 8). The record must exist, the revision when one is named, and the
/// record must be of a type the role allows.
fn checked_links(tx: &rusqlite::Connection, data: &RecordData) -> Result<()> {
    for link in data.record_links() {
        let found: Option<String> = tx
            .query_row("SELECT record_type FROM records WHERE record_id = ?1", [&link.record_id], |row| row.get(0))
            .optional()?;
        let Some(found) = found else {
            return Err(Error::refused(format!(
                "{} names {}, which is not in this record",
                link.role.as_str(),
                link.record_id
            )));
        };
        if let Some(revision) = link.revision {
            let exists: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM record_revisions WHERE record_id = ?1 AND revision = ?2)",
                rusqlite::params![link.record_id, revision as i64],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(Error::refused(format!(
                    "{} names revision {revision} of {}, which does not exist",
                    link.role.as_str(),
                    link.record_id
                )));
            }
        }
        let record_type = RecordType::parse(&found);
        let allowed = match link.role {
            RecordLinkRole::ApprovalSubject => record_type.is_some_and(|record_type| {
                record_type.class() == RecordClass::Authored && record_type != RecordType::Approval
            }),
            RecordLinkRole::EventResult => {
                matches!(record_type, Some(RecordType::WorkoutSession | RecordType::BenchmarkResult))
            }
            RecordLinkRole::TargetReference | RecordLinkRole::AfterThreshold => {
                record_type == Some(RecordType::IntensityReference)
            }
        };
        if !allowed {
            let wanted = match link.role {
                RecordLinkRole::ApprovalSubject => "an authored record other than an approval",
                RecordLinkRole::EventResult => "a workout_session or benchmark_result",
                RecordLinkRole::TargetReference | RecordLinkRole::AfterThreshold => "an intensity_reference",
            };
            return Err(Error::refused(format!(
                "{} must name {wanted}; {} is a {found}",
                link.role.as_str(),
                link.record_id
            )));
        }
    }
    Ok(())
}

/// A follow-up injury or illness report names the first report of the same
/// problem, which has the same report type (D310).
fn checked_first_report(tx: &rusqlite::Connection, report: &AthleteReportData) -> Result<()> {
    let Some(first) = &report.first_report_id else { return Ok(()) };
    let found: Option<String> = tx
        .query_row("SELECT report_type FROM athlete_reports WHERE record_id = ?1", [first], |row| row.get(0))
        .optional()?;
    match found {
        None => Err(Error::refused(format!("first_report_id names {first}, which is not an athlete report in this record"))),
        Some(found) if found != report.report_type.as_str() => Err(Error::refused(format!(
            "first_report_id names a {found} report; a follow-up {} report names the first {} report of the same problem",
            report.report_type.as_str(),
            report.report_type.as_str()
        ))),
        Some(_) => Ok(()),
    }
}

/// Refuse an actor who cannot change a record of this type: a coach changes
/// only coaching notes, training plans, and planned sessions (D255).
/// Refuse a new revision that sets a retired workout field (D301). Package
/// restores keep older revisions as they were and do not come through here.
fn checked_retired_fields(data: &RecordData) -> Result<()> {
    let RecordData::WorkoutSession(workout) = data else { return Ok(()) };
    match workout.retired_fields().first() {
        Some(field) => Err(Error::Invalid(ValidationError::single(
            vec![PathSegment::Key("data".into()), PathSegment::Key((*field).into())],
            retired_field_message(field),
        ))),
        None => Ok(()),
    }
}

/// Why a retired workout field is refused, and where its value goes (D301).
pub fn retired_field_message(field: &str) -> String {
    match field {
        "maximum_heart_rate_bpm" => "From Athletic Standard 3.0.0 a workout cannot set maximum_heart_rate_bpm (D301). Save the athlete's maximum heart rate as an intensity_reference with quantity maximum_heart_rate. The workout's own peak is the max_heart_rate summary.".to_string(),
        _ => format!("From Athletic Standard 3.0.0 a workout cannot set {field} (D301). Resting heart rate comes from measured resting heart-rate readings."),
    }
}

fn checked_actor(actor: &RecordActor, record_type: RecordType) -> Result<()> {
    match actor_problem(actor, record_type) {
        Some(message) => {
            Err(Error::Invalid(ValidationError::single(vec![PathSegment::Key("changed_by".into())], message)))
        }
        None => Ok(()),
    }
}

#[allow(clippy::too_many_arguments)]
fn insert_revision(
    tx: &Transaction<'_>,
    record_id: &str,
    revision: u64,
    record_type: RecordType,
    record_json: &str,
    extensions: Option<&Extensions>,
    became_known_at: &str,
    basis: BecameKnownAtBasis,
    changed_by: &RecordActor,
) -> Result<()> {
    let extensions_json = extensions.map(|map| json::to_string(&Value::Object(map.0.clone())));
    tx.prepare_cached(
        "INSERT INTO record_revisions (
            record_id, revision, record_type, record_json, extensions_json,
            became_known_at, became_known_at_basis, changed_by_json, previous_revision
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?
    .execute(params![
        record_id,
        revision as i64,
        record_type.as_str(),
        record_json,
        extensions_json,
        became_known_at,
        basis.as_str(),
        json::encode(changed_by),
        if revision == 1 { None } else { Some(revision as i64 - 1) },
    ])?;
    Ok(())
}

fn insert_record(
    tx: &Transaction<'_>,
    layout: Layout,
    create: NewRecord,
    now: &str,
    readings: &[super::recording::RecordingReadings],
) -> Result<CurrentRecord> {
    let record_id = create.record_id.unwrap_or_else(crate::ids::new_record_id);
    let created_at = checked_timestamp(create.created_at, now, "created_at")?;
    let became_known_at = checked_timestamp(create.became_known_at, &created_at, "became_known_at")?;
    let mut data = create.data;
    let blocks = prepare_recording(tx, &record_id, 1, &mut data, readings)?;
    let record = checked_record(CurrentRecord {
        record_id,
        created_at,
        current_revision: 1,
        is_deleted: false,
        extensions: create.extensions,
        data,
    })?;
    let record_type = record.record_type();
    checked_actor(&create.changed_by, record_type)?;
    checked_retired_fields(&record.data)?;
    let record_json = record.data.to_json();
    tx.prepare_cached(
        "INSERT INTO records (record_id, record_type, current_revision, created_at, is_deleted) VALUES (?1, ?2, 1, ?3, 0)",
    )?
    .execute(params![record.record_id, record_type.as_str(), record.created_at])?;
    insert_revision(
        tx,
        &record.record_id,
        1,
        record_type,
        &record_json,
        record.extensions.as_ref(),
        &became_known_at,
        create.became_known_at_basis,
        &create.changed_by,
    )?;
    encode::write_current_state(tx, layout, &record.record_id, &record.data, &record_json)?;
    if let Some(blocks) = blocks {
        super::recording::write(tx, &blocks)?;
    }
    Ok(record)
}

/// Plan a device recording's blocks before its data is checked, so its block
/// list, count, and end come from the readings.
fn prepare_recording(
    tx: &Transaction<'_>,
    record_id: &str,
    revision: u64,
    data: &mut RecordData,
    readings: &[super::recording::RecordingReadings],
) -> Result<Option<super::recording::PendingBlocks>> {
    let RecordData::DeviceRecording(recording) = data else {
        if readings.iter().any(|item| item.record_id == record_id) {
            return Err(Error::refused(format!(
                "readings were given for {record_id}, which is not a device recording"
            )));
        }
        return Ok(None);
    };
    let given = readings.iter().find(|item| item.record_id == record_id).map(|item| item.readings.as_slice());
    Ok(Some(super::recording::prepare(tx, record_id, revision, recording, given)?))
}

struct CurrentRow {
    record_type: String,
    current_revision: u64,
    created_at: String,
    is_deleted: bool,
    became_known_at: String,
    extensions_json: Option<String>,
}

fn current_row(tx: &Transaction<'_>, record_id: &str) -> Result<CurrentRow> {
    tx.query_row(
        "SELECT records.record_type, records.current_revision, records.created_at, records.is_deleted,
                record_revisions.became_known_at, record_revisions.extensions_json
         FROM records
         JOIN record_revisions
           ON record_revisions.record_id = records.record_id
          AND record_revisions.revision = records.current_revision
         WHERE records.record_id = ?1",
        [record_id],
        |row| {
            Ok(CurrentRow {
                record_type: row.get(0)?,
                current_revision: row.get::<_, i64>(1)? as u64,
                created_at: row.get(2)?,
                is_deleted: row.get::<_, i64>(3)? != 0,
                became_known_at: row.get(4)?,
                extensions_json: row.get(5)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| Error::not_found(format!("Record not found: {record_id}")))
}

fn correct_record(
    tx: &Transaction<'_>,
    layout: Layout,
    correction: Correction,
    now: &str,
    readings: &[super::recording::RecordingReadings],
) -> Result<CurrentRecord> {
    let record_id = correction.record_id;
    let current = current_row(tx, &record_id)?;
    match correction.stale_style {
        StaleStyle::Preview => {
            if current.current_revision != correction.expected_revision || current.is_deleted {
                return Err(Error::stale(format!("Record {record_id} changed after preview; preview it again")));
            }
        }
        StaleStyle::Revision => {
            if current.current_revision != correction.expected_revision {
                return Err(Error::stale(format!(
                    "Record {record_id} is at revision {}, not expected revision {}",
                    current.current_revision, correction.expected_revision
                )));
            }
            if current.is_deleted {
                return Err(Error::refused(format!("Deleted record cannot be corrected: {record_id}")));
            }
        }
    }
    if current.record_type != correction.data.record_type().as_str() {
        return Err(Error::refused(format!(
            "Record {record_id} is a {}, not a {}",
            current.record_type,
            correction.data.record_type()
        )));
    }
    let became_known_at = checked_timestamp(correction.became_known_at, now, "became_known_at")?;
    if time::parse_utc_timestamp(&became_known_at) < time::parse_utc_timestamp(&current.became_known_at) {
        return Err(Error::refused(format!(
            "Revision knowledge time cannot precede revision {}",
            current.current_revision
        )));
    }
    let extensions = match correction.extensions {
        ExtensionsUpdate::Keep => match &current.extensions_json {
            Some(text) => match json::parse(text)? {
                Value::Object(map) => Some(crate::json::JsonObject(map)),
                Value::Null => None,
                _ => return Err(Error::other("extensions_json must be an object")),
            },
            None => None,
        },
        ExtensionsUpdate::Set(extensions) => extensions,
    };
    let next = current.current_revision + 1;
    let mut data = correction.data;
    let blocks = prepare_recording(tx, &record_id, next, &mut data, readings)?;
    let record = checked_record(CurrentRecord {
        record_id: record_id.clone(),
        created_at: current.created_at,
        current_revision: next,
        is_deleted: false,
        extensions,
        data,
    })?;
    checked_actor(&correction.changed_by, record.record_type())?;
    checked_retired_fields(&record.data)?;
    let record_json = record.data.to_json();
    insert_revision(
        tx,
        &record_id,
        next,
        record.record_type(),
        &record_json,
        record.extensions.as_ref(),
        &became_known_at,
        correction.became_known_at_basis,
        &correction.changed_by,
    )?;
    encode::write_current_state(tx, layout, &record_id, &record.data, &record_json)?;
    tx.prepare_cached("UPDATE records SET current_revision = ?1 WHERE record_id = ?2")?
        .execute(params![next as i64, record_id])?;
    if let Some(blocks) = blocks {
        super::recording::write(tx, &blocks)?;
    }
    Ok(record)
}

fn delete_record(tx: &Transaction<'_>, deletion: Deletion, now: &str) -> Result<()> {
    let record_id = deletion.record_id;
    let current = current_row(tx, &record_id)?;
    if current.current_revision != deletion.expected_revision {
        return Err(Error::stale(format!(
            "Record {record_id} is at revision {}, not expected revision {}",
            current.current_revision, deletion.expected_revision
        )));
    }
    if current.is_deleted {
        return Err(Error::refused(format!("Record is already deleted: {record_id}")));
    }
    if deletion.deleted_by.is_coach() {
        return Err(Error::Invalid(ValidationError::single(
            vec![PathSegment::Key("deleted_by".into())],
            COACH_DELETION_MESSAGE,
        )));
    }
    let deleted_at = checked_timestamp(deletion.deleted_at, now, "deleted_at")?;
    if time::parse_utc_timestamp(&deleted_at) < time::parse_utc_timestamp(&current.became_known_at) {
        return Err(Error::refused("Deletion time cannot precede the current revision knowledge time"));
    }
    tx.execute(
        "INSERT INTO record_deletions (record_id, record_revision, deleted_at, deleted_by_json) VALUES (?1, ?2, ?3, ?4)",
        params![record_id, current.current_revision as i64, deleted_at, json::encode(&deletion.deleted_by)],
    )?;
    tx.execute("UPDATE records SET is_deleted = 1 WHERE record_id = ?1", [&record_id])?;
    Ok(())
}

/// Insert a provider import key. A key that already names the same record is
/// kept. A key that names another record means the database changed after a
/// preview.
pub(crate) fn insert_import_key(tx: &Transaction<'_>, key: &RecordImportKey) -> Result<()> {
    let existing: Option<String> = tx
        .prepare_cached("SELECT record_id FROM record_import_keys WHERE match_key_method = ?1 AND match_key = ?2")?
        .query_row(params![key.match_key_method, key.match_key], |row| row.get(0))
        .optional()?;
    match existing {
        Some(owner) if owner == key.record_id => Ok(()),
        Some(_) => Err(Error::stale("Provider import key changed after preview")),
        None => {
            tx.prepare_cached(
                "INSERT INTO record_import_keys (record_id, match_key_method, match_key, imported_at) VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![key.record_id, key.match_key_method, key.match_key, key.imported_at])?;
            Ok(())
        }
    }
}

/// Read one retained revision's data, requiring its record type.
pub(crate) fn revision_data(
    tx: &rusqlite::Connection,
    reference: &EvidenceReference,
    expected: RecordType,
) -> Result<RecordData> {
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT record_type, record_json FROM record_revisions WHERE record_id = ?1 AND revision = ?2",
            params![reference.record_id, reference.revision as i64],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((record_type, record_json)) = row else {
        return Err(Error::not_found(format!(
            "Referenced record revision does not exist: {}@{}",
            reference.record_id, reference.revision
        )));
    };
    if record_type != expected.as_str() {
        return Err(Error::refused(format!(
            "Referenced {}@{} is {record_type}, not {expected}",
            reference.record_id, reference.revision
        )));
    }
    Ok(RecordData::decode(expected, &json::parse(&record_json)?)?)
}

fn linked(tx: &rusqlite::Connection, link: &PredictionResultLinkData) -> Result<(PredictionData, BenchmarkResultData)> {
    let RecordData::Prediction(prediction) = revision_data(tx, &link.prediction, RecordType::Prediction)? else {
        unreachable!("revision_data checks the record type")
    };
    let RecordData::BenchmarkResult(result) = revision_data(tx, &link.benchmark_result, RecordType::BenchmarkResult)?
    else {
        unreachable!("revision_data checks the record type")
    };
    if prediction.benchmark_definition_id != result.benchmark_definition_id {
        return Err(Error::refused("Prediction and benchmark result use different benchmark definitions"));
    }
    Ok((prediction, result))
}

/// Relationship rules SQLite cannot check: a link joins a prediction and a
/// result for the same benchmark, and a saved grade's arithmetic matches the
/// exact revisions it names.
pub(crate) fn validate_relationships(tx: &rusqlite::Connection, data: &RecordData) -> Result<()> {
    checked_links(tx, data)?;
    if let RecordData::AthleteReport(report) = data {
        checked_first_report(tx, report)?;
    }
    match data {
        RecordData::PredictionResultLink(link) => {
            linked(tx, link)?;
            Ok(())
        }
        RecordData::PredictionGrade(grade) => {
            let RecordData::PredictionResultLink(link) =
                revision_data(tx, &grade.prediction_result_link, RecordType::PredictionResultLink)?
            else {
                unreachable!("revision_data checks the record type")
            };
            let (prediction, result) = linked(tx, &link)?;
            if json::encode(&grade.predicted_score) != json::encode(&prediction.predicted_score) {
                return Err(Error::refused(
                    "Saved grade predicted score does not match the linked prediction revision",
                ));
            }
            if json::encode(&grade.actual_score) != json::encode(&result.score) {
                return Err(Error::refused("Saved grade actual score does not match the linked result revision"));
            }
            let score_type: Option<String> = tx
                .query_row(
                    "SELECT score_type FROM benchmark_definitions WHERE record_id = ?1",
                    [&prediction.benchmark_definition_id],
                    |row| row.get(0),
                )
                .optional()?;
            let score_type = score_type.ok_or_else(|| Error::refused("Linked benchmark definition does not exist"))?;
            let expected = crate::model::grade::grade_arithmetic(&prediction, &result.score, &score_type)
                .map_err(Error::Refused)?;
            if grade.signed_error != expected.signed_error
                || grade.absolute_error_percentage != expected.absolute_error_percentage
                || grade.result_in_predicted_range != expected.result_in_predicted_range
            {
                return Err(Error::refused("Saved grade arithmetic does not match its linked revisions"));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
