//! Calculations: typed calculation settings, arithmetic, and receipts (D326).
//!
//! `range` runs the eight named calculations over many records and returns a
//! receipt naming every input revision. `record` runs one editable calculation
//! file on one record. `definition` reads calculation files into typed
//! settings. `recorded`, `workout_ops`, and `window` hold the 3.0.0 methods
//! that read device recordings and intensity references (D302, D322). Every
//! calculation reads through a [`CalculationReader`]: the desktop crate's
//! SQLite reader, or a [`memory::RecordSnapshot`] of records an app supplied.
//! Reading a calculation never writes an athlete record.

pub mod definition;
pub mod hyrox;
pub mod memory;
pub mod methods;
pub mod range;
pub mod reader;
pub mod record;
pub mod recorded;
mod recorded_inputs;
pub mod window;
pub mod workout_ops;

use std::collections::BTreeMap;

pub use definition::{CalculationFile, OneRecordCalculation};
pub use memory::{RecordSnapshot, SnapshotBuilder};
pub use range::{
    render_calculation, CalculateOptions, CalculationReceipt, CalculationResult, Group, Operation, RecordKind,
    MAX_RECEIPT_REFERENCES, MAX_RUNTIME_INPUTS,
};
pub use reader::CalculationReader;
pub use record::{ApplyResult, FieldRead, OneRecordResult, StoredRecord, UNKNOWN_OPERATION_HINT};
pub use window::{ThresholdRequest, ThresholdRun};

use crate::error::Error;

/// Run a named range calculation on what `reader` holds.
pub fn calculate_range<R: CalculationReader>(
    reader: &R,
    options: &CalculateOptions,
) -> Result<CalculationReceipt, R::Error> {
    range::calculate(reader, options)
}

/// Run the calculation skill text `text` on one current record. This is the
/// shared part of `ath apply`: the desktop chooses the installed or shipped
/// file and passes its text; a phone passes a shipped name's text or its own.
///
/// The order is the 2.1.0 one: find the record, then read the file. A coaching
/// skill and a range calculation are refused with the command that runs them.
/// A threshold file runs on the record as [`apply_with`] runs it.
pub fn apply_text<R: CalculationReader>(reader: &R, text: &str, record_id: &str) -> Result<ApplyResult, R::Error> {
    apply_with(reader, text, Some(record_id), &BTreeMap::new())
}

/// A calculation that is not a threshold file, on one record.
fn apply_one<R: CalculationReader>(reader: &R, text: &str, record_id: &str) -> Result<ApplyResult, R::Error> {
    let record = record::stored_record(reader, record_id)?;
    let parsed = CalculationFile::parse(text).map_err(|error| coaching_refusal(text).unwrap_or(error))?;
    if let OneRecordCalculation::Range(name) = &parsed.calculation {
        return Err(range_refusal(name).into());
    }
    reader.after_target_read()?;
    record::apply_to(reader, &parsed, record)
}

/// `ath apply` with its 3.0.0 options: a threshold calculation may read a
/// window of records instead of one, and takes `name=value` parameters
/// (D322). Every other calculation needs a record and takes no parameters,
/// and keeps the order of [`apply_text`].
pub fn apply_with<R: CalculationReader>(
    reader: &R,
    text: &str,
    record_id: Option<&str>,
    parameters: &BTreeMap<String, String>,
) -> Result<ApplyResult, R::Error> {
    let parsed = match CalculationFile::parse(text) {
        Ok(parsed) if matches!(parsed.calculation, OneRecordCalculation::Thresholds { .. }) => parsed,
        other => {
            if let (Some(record_id), true) = (record_id, parameters.is_empty()) {
                return apply_one(reader, text, record_id);
            }
            let parsed = other.map_err(|error| coaching_refusal(text).unwrap_or(error))?;
            if !parameters.is_empty() {
                return Err(Error::refused(format!(
                    "{} takes no --set parameters; only threshold calculations do",
                    parsed.name
                ))
                .into());
            }
            return Err(Error::refused(format!("{} runs on one record: pass --record <id>", parsed.name)).into());
        }
    };
    let OneRecordCalculation::Thresholds { operations, max_gap_s } = &parsed.calculation else {
        unreachable!("only a threshold file reaches here")
    };
    let operation = parameters.get("operation").cloned().or_else(|| operations.first().cloned()).unwrap_or_default();
    if !operations.contains(&operation) || !window::is_threshold_operation(&operation) {
        return Err(Error::refused(format!(
            "{} runs one of: {}; {operation} is not one of them",
            parsed.name,
            operations.join(", ")
        ))
        .into());
    }
    let mut rest = parameters.clone();
    rest.remove("operation");
    let record = record_id.map(|id| record::stored_record(reader, id)).transpose()?;
    let profile = reader.athlete_profile()?;
    let request =
        ThresholdRequest { operation: &operation, record: record.as_ref(), parameters: &rest, max_gap_s: *max_gap_s };
    let run = reader.threshold(&request, &profile)?;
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
            record_count: run.evidence.len() as u64,
            record_references: run.evidence.iter().take(MAX_RECEIPT_REFERENCES).cloned().collect(),
            references_truncated: run.evidence.len() > MAX_RECEIPT_REFERENCES,
        }),
        exclusions: Vec::new(),
        method_notice: None,
        evidence: run.evidence,
    })
}

/// `ath apply` on a coaching skill: it gives advice, it does not calculate.
fn coaching_refusal(text: &str) -> Option<Error> {
    use crate::assets::{read_frontmatter, FrontmatterValue};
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
    Some(Error::refused(format!(
        "{name} is a coaching skill, not a calculation. An agent reads it to plan and review training; `ath apply` runs calculation skills."
    )))
}

/// `ath apply` on a range calculation (D243): it needs a quantity and a
/// window, not one record, so name the command that runs it.
fn range_refusal(name: &str) -> Error {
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
    Error::refused(format!("{name} is a range calculation over many records, not one record. Run: {example}"))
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
