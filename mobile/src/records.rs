//! Records, writes, and results as Swift and Kotlin values (D329).
//!
//! The record types come from the core model, so Swift and Kotlin get one
//! generated type for each record shape. A write built from these values
//! becomes the npm client's JSON request and runs the same record operation,
//! so it gets the same checks and messages. JSON text stays available through
//! the converters below.

use athleticstandard_core::calculate::{ApplyResult, CalculationReceipt};
#[cfg(feature = "sqlite")]
use athleticstandard_core::json::Map;
use athleticstandard_core::json::{self, JsonObject, JsonValue, Value};
use athleticstandard_core::model::{
    self, BecameKnownAtBasis, CurrentRecord, RecordActor, RecordData, RecordRevision, RecordType,
};

use crate::error::AthleticStandardError;
use crate::validate::parse_json;

/// A record to write.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NewRecord {
    /// The record's data. Its case names the record type.
    pub data: RecordData,
    /// Who made the change.
    pub changed_by: RecordActor,
    /// The app's own values, under keys of its own domain, as one JSON object.
    /// Set one with `with_extension_json`.
    #[uniffi(default = None)]
    pub extensions: Option<JsonObject>,
    /// A record ID the app chose. The library makes one when absent.
    #[uniffi(default = None)]
    pub record_id: Option<String>,
    /// When the record was created. Now when absent.
    #[uniffi(default = None)]
    pub created_at: Option<String>,
    /// When the information became known. `created_at` when absent.
    #[uniffi(default = None)]
    pub became_known_at: Option<String>,
    /// How `became_known_at` is known. `local_write` when absent.
    #[uniffi(default = None)]
    pub became_known_at_basis: Option<BecameKnownAtBasis>,
}

/// The revision a write expects a record to be at. A record at another
/// revision refuses the whole write with `Stale`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ExpectedRevision {
    /// The record.
    pub record_id: String,
    /// The revision it must be at.
    pub revision: u64,
}

/// A new revision of one record. The record keeps its type and ID.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecordCorrection {
    /// The record to correct.
    pub record_id: String,
    /// The revision the person edited. Another current revision refuses the
    /// correction with `Stale` and changes nothing.
    pub expected_revision: u64,
    /// The complete new data, of the record's own type.
    pub data: RecordData,
    /// Who made the change.
    pub changed_by: RecordActor,
    /// New extensions for the record. The current ones are kept when absent.
    /// `write_record_changes` always keeps them.
    #[uniffi(default = None)]
    pub extensions: Option<JsonObject>,
    /// When the correction became known. Now when absent.
    #[uniffi(default = None)]
    pub became_known_at: Option<String>,
    /// How `became_known_at` is known. `local_write` when absent.
    #[uniffi(default = None)]
    pub became_known_at_basis: Option<BecameKnownAtBasis>,
}

/// A normal deletion. The record's history stays.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeleteRequest {
    /// The record to delete.
    pub record_id: String,
    /// The revision the person saw. Another current revision refuses the
    /// deletion with `Stale`.
    pub expected_revision: u64,
    /// Who deleted it.
    pub deleted_by: RecordActor,
    /// When it was deleted. Now when absent.
    #[uniffi(default = None)]
    pub deleted_at: Option<String>,
}

/// Corrections and new records written in one change.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecordChanges {
    /// New revisions of existing records.
    #[uniffi(default = [])]
    pub corrections: Vec<RecordCorrection>,
    /// New records.
    #[uniffi(default = [])]
    pub records: Vec<NewRecord>,
    /// Other records the change expects at a revision. One at another
    /// revision refuses the whole change with `Stale`.
    #[uniffi(default = [])]
    pub expected_current_revisions: Vec<ExpectedRevision>,
}

/// What a write changed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WrittenRecords {
    /// The records as written, in the order given.
    pub records: Vec<CurrentRecord>,
    /// The database revision of the change.
    pub database_revision: u64,
}

/// The record a correction wrote.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CorrectedRecord {
    /// The record at its new revision.
    pub record: CurrentRecord,
    /// The database revision after the change.
    pub database_revision: u64,
}

/// What a deletion changed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeletedRecord {
    /// The deleted record.
    pub record_id: String,
    /// The revision that was deleted.
    pub record_revision: u64,
    /// The database revision after the deletion.
    pub database_revision: u64,
}

/// One step a migration runs.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MigrationStepPreview {
    /// The SQL schema version the step produces.
    pub target_sql_schema_version: u32,
    /// The step's SQL file, relative to `spec/sql/`, such as `migrations/001-initial.sql`.
    pub migration_file: String,
    /// What the step changes, as a person reads it.
    pub description: String,
}

/// What a migration would do. Reading it changes nothing.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MigrationPreview {
    /// False when the database is already current.
    pub migration_needed: bool,
    /// The SQL schema version the database has now.
    pub source_sql_schema_version: u32,
    /// The SQL schema version after the migration.
    pub target_sql_schema_version: u32,
    /// The database's ID.
    pub database_id: String,
    /// Every step the migration runs, in order.
    pub planned_steps: Vec<MigrationStepPreview>,
    /// Where the verified backup would go, when a migration can run.
    pub planned_backup_path: Option<String>,
    /// What the migration means for older programs, as a person reads it.
    pub compatibility_effect: String,
}

/// What a migration did.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MigrationResult {
    /// The verified backup, or `None` when no migration was needed.
    pub backup_path: Option<String>,
    /// True when a migration ran.
    pub migrated: bool,
    /// The migration that was planned.
    pub preview: MigrationPreview,
}

#[cfg(feature = "sqlite")]
impl NewRecord {
    /// The npm client's `WriteRecordInput`.
    pub(crate) fn to_input(&self) -> Value {
        let mut input = Map::new();
        input.insert("record_type".into(), Value::String(self.data.record_type().as_str().into()));
        input.insert("data".into(), self.data.to_value());
        input.insert("changed_by".into(), json::to_value(&self.changed_by));
        if let Some(extensions) = &self.extensions {
            input.insert("extensions".into(), Value::Object(extensions.0.clone()));
        }
        insert_text(&mut input, "record_id", &self.record_id);
        insert_text(&mut input, "created_at", &self.created_at);
        insert_text(&mut input, "became_known_at", &self.became_known_at);
        if let Some(basis) = self.became_known_at_basis {
            input.insert("became_known_at_basis".into(), Value::String(basis.as_str().into()));
        }
        Value::Object(input)
    }
}

#[cfg(feature = "sqlite")]
impl RecordCorrection {
    /// The npm client's `CorrectRecordInput`.
    pub(crate) fn to_input(&self) -> Value {
        let mut input = Map::new();
        input.insert("record_id".into(), Value::String(self.record_id.clone()));
        input.insert("expected_revision".into(), Value::from(self.expected_revision));
        input.insert("data".into(), self.data.to_value());
        input.insert("changed_by".into(), json::to_value(&self.changed_by));
        if let Some(extensions) = &self.extensions {
            input.insert("extensions".into(), Value::Object(extensions.0.clone()));
        }
        insert_text(&mut input, "became_known_at", &self.became_known_at);
        if let Some(basis) = self.became_known_at_basis {
            input.insert("became_known_at_basis".into(), Value::String(basis.as_str().into()));
        }
        Value::Object(input)
    }
}

#[cfg(feature = "sqlite")]
impl DeleteRequest {
    /// The npm client's `DeleteRecordInput`.
    pub(crate) fn to_input(&self) -> Value {
        let mut input = Map::new();
        input.insert("record_id".into(), Value::String(self.record_id.clone()));
        input.insert("expected_revision".into(), Value::from(self.expected_revision));
        input.insert("deleted_by".into(), json::to_value(&self.deleted_by));
        insert_text(&mut input, "deleted_at", &self.deleted_at);
        Value::Object(input)
    }
}

#[cfg(feature = "sqlite")]
impl ExpectedRevision {
    pub(crate) fn to_input(&self) -> Value {
        let mut input = Map::new();
        input.insert("record_id".into(), Value::String(self.record_id.clone()));
        input.insert("revision".into(), Value::from(self.revision));
        Value::Object(input)
    }
}

#[cfg(feature = "sqlite")]
fn insert_text(input: &mut Map<String, Value>, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        input.insert(key.into(), Value::String(value.clone()));
    }
}

#[cfg(feature = "sqlite")]
/// The records of a write's JSON output, decoded.
pub(crate) fn records_of(value: &Value) -> Result<Vec<CurrentRecord>, AthleticStandardError> {
    value
        .as_array()
        .ok_or_else(|| AthleticStandardError::Failed { detail: "a write returned no record list".into() })?
        .iter()
        .map(|record| Ok(CurrentRecord::from_value(record)?))
        .collect()
}

#[cfg(feature = "sqlite")]
pub(crate) fn whole(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or_default()
}

/// A current record from its JSON text, as `listRecords`, a host, or a
/// package holds it. The record is checked as a complete current record.
#[uniffi::export]
pub fn current_record_from_json(json: Vec<u8>) -> Result<CurrentRecord, AthleticStandardError> {
    Ok(CurrentRecord::from_value(&parse_json(&json)?)?)
}

/// Current records from UTF-8 JSON: an array of current records, or an object
/// that holds that array under `records`, as the host's record list and
/// `ath records list --json` do. Every record is checked.
#[uniffi::export]
pub fn current_records_from_json(json: Vec<u8>) -> Result<Vec<CurrentRecord>, AthleticStandardError> {
    let mut list = parse_json(&json)?;
    if let Value::Object(map) = &mut list {
        if let Some(records @ Value::Array(_)) = map.remove("records") {
            list = records;
        }
    }
    let Value::Array(items) = list else {
        return Err(AthleticStandardError::malformed("expected an array of current records".to_string()));
    };
    Ok(items.iter().map(CurrentRecord::from_value).collect::<Result<_, _>>()?)
}

/// One record with every retained revision, oldest first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecordHistory {
    /// The current record.
    pub record: CurrentRecord,
    /// Every retained revision, oldest first.
    pub revisions: Vec<RecordRevision>,
}

/// A record and its history from the host's UTF-8 JSON reply:
/// `{"record": {...}, "revisions": [...]}`.
#[uniffi::export]
pub fn record_history_from_json(json: Vec<u8>) -> Result<RecordHistory, AthleticStandardError> {
    let value = parse_json(&json)?;
    let Some(Value::Array(revisions)) = value.get("revisions") else {
        return Err(AthleticStandardError::malformed("expected a record and its revisions".to_string()));
    };
    Ok(RecordHistory {
        record: CurrentRecord::from_value(&value["record"])?,
        revisions: revisions.iter().map(RecordRevision::from_value).collect::<Result<_, _>>()?,
    })
}

/// The stored name of a record type, such as `workout_session`.
#[uniffi::export]
pub fn record_type_name(record_type: RecordType) -> String {
    record_type.as_str().to_string()
}

/// The record type a stored name names, or `None` for an unknown name.
#[uniffi::export]
pub fn record_type_from_name(name: String) -> Option<RecordType> {
    RecordType::parse(&name)
}

/// The record type of `data`.
#[uniffi::export]
pub fn record_type_of(data: RecordData) -> RecordType {
    data.record_type()
}

/// A current record as UTF-8 JSON, with its fields in published order.
#[uniffi::export]
pub fn current_record_to_json(record: CurrentRecord) -> Vec<u8> {
    json::to_string(&record.to_value()).into_bytes()
}

/// A retained revision from its JSON text.
#[uniffi::export]
pub fn record_revision_from_json(json: Vec<u8>) -> Result<RecordRevision, AthleticStandardError> {
    Ok(RecordRevision::from_value(&parse_json(&json)?)?)
}

/// A retained revision as UTF-8 JSON.
#[uniffi::export]
pub fn record_revision_to_json(revision: RecordRevision) -> Vec<u8> {
    json::to_string(&revision.to_value()).into_bytes()
}

/// One record type's data from its JSON text, checked against the type's
/// shape and rules.
#[uniffi::export]
pub fn record_data_from_json(record_type: RecordType, json: Vec<u8>) -> Result<RecordData, AthleticStandardError> {
    Ok(RecordData::decode(record_type, &parse_json(&json)?)?)
}

/// A record's data as UTF-8 JSON, with its fields in published order.
#[uniffi::export]
pub fn record_data_to_json(data: RecordData) -> Vec<u8> {
    json::to_string(&data.to_value()).into_bytes()
}

/// Check record data against its type's shape and rules without writing it,
/// for example while a person fills in a form. Throws `Invalid` with every
/// issue, as a write would.
#[uniffi::export]
pub fn check_record_data(data: RecordData) -> Result<(), AthleticStandardError> {
    RecordData::decode(data.record_type(), &data.to_value())?;
    Ok(())
}

/// A calculation result as the `ath apply --json` object in UTF-8 JSON.
#[uniffi::export]
pub fn apply_result_to_json(result: ApplyResult) -> Vec<u8> {
    json::encode(&result).into_bytes()
}

/// A range calculation's receipt as the `ath calculate --json` object in
/// UTF-8 JSON.
#[uniffi::export]
pub fn calculation_receipt_to_json(receipt: CalculationReceipt) -> Vec<u8> {
    json::encode(&receipt).into_bytes()
}

/// The JSON text an app stored under `key` in a record's extensions, or
/// `None` when the key is absent. Swift and Kotlin decode it into the app's
/// own type.
#[uniffi::export]
pub fn extension_json(extensions: Option<JsonObject>, key: String) -> Result<Option<JsonValue>, AthleticStandardError> {
    check_extension_key(&key)?;
    Ok(extensions.and_then(|extensions| extensions.get(&key).cloned()).map(JsonValue))
}

/// The extensions with `value`, the JSON text of the app's own value, stored
/// under `key`. Other keys and their order stay. The key is a name of the
/// app's own domain written backwards, such as `com.example.myapp/notes`, and
/// the result is checked against the format's limits for extensions.
#[uniffi::export]
pub fn with_extension_json(
    extensions: Option<JsonObject>,
    key: String,
    value: JsonValue,
) -> Result<JsonObject, AthleticStandardError> {
    check_extension_key(&key)?;
    let mut extensions = extensions.unwrap_or_default();
    extensions.insert(key, value.0);
    let checked = Value::Object(extensions.0.clone());
    model::extensions::record_extensions().validate(&checked)?;
    Ok(extensions)
}

fn check_extension_key(key: &str) -> Result<(), AthleticStandardError> {
    model::extension_id().validate(&Value::String(key.to_string()))?;
    Ok(())
}
