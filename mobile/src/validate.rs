//! Record checks with no storage (D329).
//!
//! The same validator the desktop runs checks UTF-8 JSON against a published
//! shape. A value that passes comes back as the checked JSON the shape
//! outputs, which is what the desktop stores and exports.

use athleticstandard_core::json::{self, Value};
use athleticstandard_core::model::{registry, CurrentRecord};

use crate::error::AthleticStandardError;

/// Read UTF-8 JSON bytes with the library's JSON reader.
pub(crate) fn parse_json(bytes: &[u8]) -> Result<Value, AthleticStandardError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| AthleticStandardError::malformed(format!("JSON text must be UTF-8: {error}")))?;
    Ok(json::parse(text)?)
}

/// Check `json` against the published shape named `shape`, such as
/// `CurrentRecord`, `WorkoutSessionData`, or `RecordRevision`. Returns the
/// checked JSON on success, or every issue in the desktop order.
#[uniffi::export]
pub fn validate(shape: String, json: Vec<u8>) -> Result<Vec<u8>, AthleticStandardError> {
    let schema = registry::shape(&shape)
        .ok_or_else(|| AthleticStandardError::UnknownShape { detail: format!("no published shape named {shape}") })?;
    let value = parse_json(&json)?;
    schema.validate(&value)?;
    Ok(json::to_string(&schema.output(&value)).into_bytes())
}

/// Check one complete current record: its envelope, its data for its record
/// type, and the record rules, including the rule that an athlete report never
/// names a source. This checks the record alone. A reference to another record
/// is checked only where that record is available, such as in a database.
#[uniffi::export]
pub fn validate_current_record(json: Vec<u8>) -> Result<Vec<u8>, AthleticStandardError> {
    let value = parse_json(&json)?;
    let record = CurrentRecord::from_value(&value)?;
    Ok(json::to_string(&record.to_value()).into_bytes())
}
