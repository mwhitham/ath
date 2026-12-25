//! Calculations on a database (D326).
//!
//! The settings, arithmetic, and receipts live in the core
//! (`athleticstandard_core::calculate`), which this module re-exports so the
//! paths stay the same. This module adds the SQLite reader, the 3.0.0 reads of
//! recordings, intensity references, and threshold windows (`recorded`,
//! `recorded_inputs`, `window`), and the database entry points. Every input of
//! one calculation comes from one read snapshot, so a write that commits
//! during the calculation is not seen.

pub mod recorded;
mod recorded_inputs;
pub mod shared;
#[cfg(test)]
mod snapshot_tests;
mod sqlite;
pub mod window;

use std::collections::BTreeMap;
use std::path::Path;

pub use athleticstandard_core::calculate::{
    definition, hyrox, memory, methods, range, reader, record, render_apply_result, render_calculation, workout_ops,
    ApplyResult, CalculateOptions, CalculationFile, CalculationReader, CalculationReceipt, CalculationResult,
    FieldRead, Group, OneRecordCalculation, OneRecordResult, Operation, RecordKind, RecordSnapshot, SnapshotBuilder,
    StoredRecord, MAX_RECEIPT_REFERENCES, MAX_RUNTIME_INPUTS, UNKNOWN_OPERATION_HINT,
};
pub use athleticstandard_core::thresholds;
pub use sqlite::SqliteReader;

use crate::error::Result;
use crate::store::Store;

/// `ath calculate`: run a named range calculation. Every input comes from one
/// read snapshot.
pub fn calculate_range(store: &Store, options: &CalculateOptions) -> Result<CalculationReceipt> {
    store.read_snapshot(|| {
        athleticstandard_core::calculate::calculate_range(&SqliteReader::new(store.connection()), options)
    })
}

/// `ath apply`: run the calculation file named `calculation` on one current
/// record. The installed copy in `working_directory/.agents/skills` wins over
/// the shipped copy. The record and the records it names come from one read
/// snapshot.
pub fn apply(store: &Store, calculation: &str, record_id: &str, working_directory: &Path) -> Result<ApplyResult> {
    apply_with(store, calculation, Some(record_id), &BTreeMap::new(), working_directory)
}

/// `ath apply` with its 3.0.0 options: a threshold calculation may read a
/// window of records instead of one, and takes `--set name=value` parameters.
/// Every other calculation needs a record and takes no parameters.
pub fn apply_with(
    store: &Store,
    calculation: &str,
    record_id: Option<&str>,
    parameters: &BTreeMap<String, String>,
    working_directory: &Path,
) -> Result<ApplyResult> {
    // The 2.1.0 order: choose the file, find the record, then read the file.
    let file = crate::assets::resolve_calculation(calculation, working_directory)?;
    apply_text_with(store, &file.text, record_id, parameters)
}

/// Run calculation skill text on one current record of a database, inside
/// one read snapshot. Phones pass a shipped skill's text or their own.
pub fn apply_text(store: &Store, text: &str, record_id: &str) -> Result<ApplyResult> {
    apply_text_with(store, text, Some(record_id), &BTreeMap::new())
}

/// Run calculation skill text on a database with the options of
/// [`apply_with`], inside one read snapshot.
pub fn apply_text_with(
    store: &Store,
    text: &str,
    record_id: Option<&str>,
    parameters: &BTreeMap<String, String>,
) -> Result<ApplyResult> {
    store.read_snapshot(|| {
        athleticstandard_core::calculate::apply_with(
            &SqliteReader::new(store.connection()),
            text,
            record_id,
            parameters,
        )
    })
}

/// The `calculation_result` a person may save from a result (D308): the
/// calculation, its operation, the file's fingerprint, every parameter, the
/// period, every number the result holds, and every record it read. A result
/// with nothing to save is refused.
pub fn result_record(result: &ApplyResult, file_text: &str) -> Result<crate::model::RecordData> {
    use crate::json::Value;
    let Some(value) = &result.result else {
        return Err(crate::error::Error::refused(format!(
            "{} has no result to save: {}",
            result.calculation,
            result.missing.join("; ")
        )));
    };
    let value = crate::json::to_value(value);
    let (numbers, parameters, period_start, period_end) = match &result.result {
        Some(OneRecordResult::Threshold(outcome)) => {
            let mut numbers = Vec::new();
            flatten("", &crate::json::to_value(&outcome.result), &mut numbers);
            if let Some(labels) = &outcome.labels {
                flatten("", &crate::json::to_value(labels), &mut numbers);
            }
            let parameters: Vec<Value> = outcome
                .parameters
                .iter()
                .map(|(name, value)| serde_json::json!({ "name": name, "value": value }))
                .collect();
            (numbers, parameters, outcome.period_start.clone(), outcome.period_end.clone())
        }
        _ => {
            let mut numbers = Vec::new();
            flatten("", &value, &mut numbers);
            (numbers, Vec::new(), None, None)
        }
    };
    if numbers.is_empty() {
        return Err(crate::error::Error::refused(format!("{} gave no number to save", result.calculation)));
    }
    let sha = {
        use sha2::{Digest, Sha256};
        Sha256::digest(file_text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    let evidence: Vec<Value> = result
        .evidence
        .iter()
        .map(|reference| serde_json::json!({ "record_id": reference.record_id, "revision": reference.revision }))
        .collect();
    let mut data = serde_json::json!({
        "authorship": {
            "author": {
                "author_type": "tool",
                "tool": "ath",
                "tool_version": crate::model::SOFTWARE_VERSION,
                "calculation_version": result.operation,
            },
            "authored_at": crate::model::time::now_utc(),
            "evidence": evidence,
            "content_version": 1,
            "status": "active",
        },
        "calculation": result.calculation,
        "method": result.operation,
        "method_file_sha256": sha,
        "parameters": parameters,
        "results": numbers
            .iter()
            .map(|(name, value, unit)| serde_json::json!({ "name": name, "value": value, "unit": unit }))
            .collect::<Vec<_>>(),
    });
    if let Some(start) = period_start {
        data["period_start"] = Value::String(start);
    }
    if let Some(end) = period_end {
        data["period_end"] = Value::String(end);
    }
    let parsed = crate::json::parse(&data.to_string())?;
    crate::model::RecordData::decode(crate::model::RecordType::CalculationResult, &parsed).map_err(Into::into)
}

/// Every number in a result, by its path, with a unit read from its name.
/// A true or false label is saved as 1 or 0 with unit `boolean`.
fn flatten(prefix: &str, value: &crate::json::Value, out: &mut Vec<(String, f64, String)>) {
    use crate::json::Value;
    let name = |key: &str| if prefix.is_empty() { key.to_string() } else { format!("{prefix}.{key}") };
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                // A reference the result used is cited as evidence, not saved as a number.
                if matches!(key.as_str(), "threshold" | "capacity" | "maximum" | "resting" | "from_reference") {
                    continue;
                }
                flatten(&name(key), child, out);
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                flatten(&name(&index.to_string()), child, out);
            }
        }
        Value::Number(number) => {
            if let Some(number) = number.as_f64() {
                out.push((prefix.to_string(), number, unit_of(prefix).to_string()));
            }
        }
        Value::Bool(flag) => out.push((prefix.to_string(), if *flag { 1.0 } else { 0.0 }, "boolean".into())),
        _ => {}
    }
}

/// The unit of a result number from its name.
fn unit_of(path: &str) -> &'static str {
    let key = path.rsplit('.').find(|part| part.parse::<usize>().is_err()).unwrap_or(path);
    match key {
        "threshold_power"
        | "peak_power"
        | "maximal_power_from_model"
        | "threshold_power_standard_error"
        | "maximal_power_from_model_standard_error"
        | "mean_power_first_150_s"
        | "best_20_minute_power"
        | "best_8_minute_power" => "W",
        "work_capacity_above_threshold" | "work_capacity_above_threshold_standard_error" => "kJ",
        "threshold_speed"
        | "maximal_speed_from_model"
        | "threshold_speed_standard_error"
        | "maximal_speed_from_model_standard_error"
        | "mean_speed_first_150_s" => "m/s",
        "distance_above_threshold" | "distance_above_threshold_standard_error" | "distance_30_min" => "m",
        "time_offset"
        | "time_offset_standard_error"
        | "time_400_m"
        | "time_200_m"
        | "highest_reading_time_s"
        | "duration_s"
        | "seconds"
        | "uncovered_seconds"
        | "time_constant_s"
        | "time_s"
        | "seconds_below_zero" => "s",
        "threshold_heart_rate"
        | "maximum_heart_rate_bpm"
        | "heart_rate_first_10_min"
        | "heart_rate_last_20_min"
        | "highest_single_reading_bpm"
        | "boundaries_bpm"
        | "value_bpm" => "bpm",
        "iterations"
        | "rides_used"
        | "overlapping_efforts"
        | "sources_used"
        | "workouts_read"
        | "workouts_with_runs"
        | "age_years"
        | "recording_index" => "count",
        _ if key.ends_with("_pct") => "%",
        _ if key.ends_with("_kj") => "kJ",
        _ if key.ends_with("_w") => "W",
        _ if key.ends_with("_bpm") => "bpm",
        _ if key.ends_with("_ms") => "ms",
        _ if key.ends_with("_s") => "s",
        _ if key.ends_with("_m") => "m",
        _ if key.ends_with("_minutes") => "min",
        _ => "number",
    }
}
