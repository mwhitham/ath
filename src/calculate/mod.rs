//! Calculations: typed calculation settings, arithmetic, and receipts.
//!
//! `range` runs the eight named calculations over many records and returns a
//! receipt naming every input revision. `record` runs one editable calculation
//! file on one record. `definition` reads calculation files into typed
//! settings and chooses the installed or shipped copy. Reading a calculation
//! never writes an athlete record.

pub mod definition;
pub mod hyrox;
pub mod methods;
pub mod range;
pub mod record;
pub mod recorded;
mod recorded_inputs;
#[cfg(test)]
mod snapshot_tests;
pub use athleticstandard_core::thresholds;
pub mod window;
pub mod workout_ops;

use std::path::Path;

pub use definition::{CalculationFile, OneRecordCalculation};
pub use range::{
    render_calculation, CalculateOptions, CalculationReceipt, CalculationResult, Group, Operation, RecordKind,
    MAX_RECEIPT_REFERENCES, MAX_RUNTIME_INPUTS,
};
pub use record::{ApplyResult, FieldRead, OneRecordResult, UNKNOWN_OPERATION_HINT};

use crate::error::Result;
use crate::store::Store;

/// `ath calculate`: run a named range calculation. Every input comes from one
/// read snapshot, so a write that commits during the calculation is not seen.
pub fn calculate_range(store: &Store, options: &CalculateOptions) -> Result<CalculationReceipt> {
    store.read_snapshot(|| range::calculate(store.connection(), options))
}

/// `ath apply`: run the calculation file named `calculation` on one current
/// record. The installed copy in `working_directory/.agents/skills` wins over
/// the shipped copy. The record and the records it names come from one read
/// snapshot.
pub fn apply(store: &Store, calculation: &str, record_id: &str, working_directory: &Path) -> Result<ApplyResult> {
    apply_with(store, calculation, Some(record_id), &std::collections::BTreeMap::new(), working_directory)
}

/// `ath apply` with its 3.0.0 options: a threshold calculation may read a
/// window of records instead of one, and takes `--set name=value` parameters.
/// Every other calculation needs a record and takes no parameters.
pub fn apply_with(
    store: &Store,
    calculation: &str,
    record_id: Option<&str>,
    parameters: &std::collections::BTreeMap<String, String>,
    working_directory: &Path,
) -> Result<ApplyResult> {
    let connection = store.connection();
    let file = crate::assets::resolve_calculation(calculation, working_directory)?;
    // A file that is not a threshold file keeps the 2.1.0 order of checks:
    // the record first, then the file.
    let parsed = match CalculationFile::parse(&file.text) {
        Ok(parsed) if matches!(parsed.calculation, OneRecordCalculation::Thresholds { .. }) => parsed,
        other => {
            if let (Some(record_id), true) = (record_id, parameters.is_empty()) {
                return apply_one(store, &file, record_id);
            }
            let parsed = other.map_err(|error| coaching_refusal(&file.text).unwrap_or(error))?;
            if !parameters.is_empty() {
                return Err(crate::error::Error::refused(format!(
                    "{} takes no --set parameters; only threshold calculations do",
                    parsed.name
                )));
            }
            return Err(crate::error::Error::refused(format!(
                "{} runs on one record: pass --record <id>",
                parsed.name
            )));
        }
    };
    if let OneRecordCalculation::Thresholds { operations, max_gap_s } = &parsed.calculation {
        let operation =
            parameters.get("operation").cloned().or_else(|| operations.first().cloned()).unwrap_or_default();
        if !operations.contains(&operation) || !window::is_threshold_operation(&operation) {
            return Err(crate::error::Error::refused(format!(
                "{} runs one of: {}; {operation} is not one of them",
                parsed.name,
                operations.join(", ")
            )));
        }
        let mut rest = parameters.clone();
        rest.remove("operation");
        return store.read_snapshot(|| {
            let record = record_id.map(|id| record::stored_record(connection, id)).transpose()?;
            let profile = record::athlete_profile(connection)?;
            let request = window::ThresholdRequest {
                operation: &operation,
                record: record.as_ref(),
                parameters: &rest,
                max_gap_s: *max_gap_s,
            };
            let run = window::run(connection, &request, &profile)?;
            let (result, missing) = match run.outcome {
                Ok(outcome) => (Some(OneRecordResult::Threshold(outcome)), Vec::new()),
                Err(reason) => (None, vec![reason]),
            };
            Ok(ApplyResult {
                calculation: parsed.name.clone(),
                operation: operation.clone(),
                record_id: record_id.map(str::to_string),
                fields_read: Vec::new(),
                missing,
                result,
                inputs: (!run.evidence.is_empty()).then(|| range::ReceiptInput {
                    record_count: run.evidence.len(),
                    record_references: run.evidence.iter().take(MAX_RECEIPT_REFERENCES).cloned().collect(),
                    references_truncated: run.evidence.len() > MAX_RECEIPT_REFERENCES,
                }),
                exclusions: Vec::new(),
                method_notice: None,
                evidence: run.evidence,
            })
        });
    }
    unreachable!("a threshold file returned above")
}

fn apply_one(store: &Store, file: &crate::assets::ResolvedAsset, record_id: &str) -> Result<ApplyResult> {
    let connection = store.connection();
    // The 2.1.0 order: choose the file, find the record, then read the file.
    store.read_snapshot(|| {
        let record = record::stored_record(connection, record_id)?;
        let parsed =
            CalculationFile::parse(&file.text).map_err(|error| coaching_refusal(&file.text).unwrap_or(error))?;
        if let OneRecordCalculation::Range(name) = &parsed.calculation {
            return Err(range_refusal(name));
        }
        crate::package::failpoint!("calculate.apply_after_target");
        record::apply_to(connection, &parsed, record)
    })
}

/// `ath apply` on a coaching skill: it gives advice, it does not calculate.
fn coaching_refusal(text: &str) -> Option<crate::error::Error> {
    use crate::assets::skill::{read_frontmatter, FrontmatterValue};
    let frontmatter = read_frontmatter(text);
    let Some(FrontmatterValue::Map(metadata)) = frontmatter.get("metadata") else {
        return None;
    };
    if metadata.get("kind").map(String::as_str) != Some("coaching") {
        return None;
    }
    let name = match frontmatter.get("name") {
        Some(FrontmatterValue::Text(name)) => name.clone(),
        _ => "this".to_string(),
    };
    Some(crate::error::Error::refused(format!(
        "{name} is a coaching skill, not a calculation. An agent reads it to plan and review training; `ath apply` runs calculation skills."
    )))
}

/// `ath apply` on a range calculation (D243): it needs a quantity and a
/// window, not one record, so name the command that runs it.
fn range_refusal(name: &str) -> crate::error::Error {
    let example = match name {
        "compare-sources" => "ath calculate compare-sources <quantity> --source <id> --compare-source <id>".to_string(),
        "correlation" => {
            "ath calculate correlation <quantity> --other-quantity <quantity> --timezone <zone>".to_string()
        }
        "workout-drift" => "ath calculate workout-drift heart_rate --session <workout-session-id>".to_string(),
        "provider-period-summary" => {
            "ath calculate provider-period-summary <quantity> --period-type <provider-period-type>".to_string()
        }
        "coverage" => "ath calculate coverage <quantity> --timezone <zone>".to_string(),
        other => format!("ath calculate {other} <quantity>"),
    };
    crate::error::Error::refused(format!(
        "{name} is a range calculation over many records, not one record. Run: {example}"
    ))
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
            flatten("", &outcome.result, &mut numbers);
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
                "tool_version": crate::model::ATHLETIC_STANDARD_VERSION,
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

/// The human text `ath apply` printed.
pub fn render_apply_result(result: &ApplyResult) -> String {
    let mut lines = vec![match &result.record_id {
        Some(record_id) => format!("{} on {record_id}", result.calculation),
        None => format!("{} ({})", result.calculation, result.operation),
    }];
    for field in &result.fields_read {
        lines.push(format!("read {}: {}", field.field, if field.present { "present" } else { "missing" }));
    }
    if !result.missing.is_empty() {
        lines.push(format!("missing: {}", result.missing.join(", ")));
    }
    if let Some(inputs) = &result.inputs {
        let plural = if inputs.record_count == 1 { "" } else { "s" };
        lines.push(format!("compared with: {} other record{plural}", inputs.record_count));
    }
    for exclusion in &result.exclusions {
        lines.push(format!("left out: {exclusion}"));
    }
    if let Some(notice) = &result.method_notice {
        lines.push(format!("note: {notice}"));
    }
    lines.push(crate::json::encode(&result.result));
    lines.join("\n")
}
