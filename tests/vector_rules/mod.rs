//! The documented differences between the recorded 2.1.0 vectors and this
//! validator. `tests/model_vectors.rs` and the phone fixture exporter in
//! `mobile/tests/fixtures.rs` read the same list, so every platform skips and
//! adjusts the same cases (D333).

use athleticstandard_core::json::{self, Value};

/// Cases where 2.1.1 or later differs on purpose. Each entry names the reason.
pub fn deliberate_difference(schema: &str, case: &Value) -> Option<&'static str> {
    let name = case["name"].as_str().unwrap_or_default();
    let text = case.get("input_text").and_then(Value::as_str).unwrap_or_default();
    if text.contains("\\ud8") || text.contains("\\udc") || text.contains("\\uD8") || text.contains("\\uDC") {
        return Some("lone UTF-16 surrogates cannot be held in Rust text; the reader refuses them");
    }
    if text.contains("__proto__") || json::to_string(&case["input"]).contains("\"__proto__\"") {
        return Some("a __proto__ key is kept and checked like any other key instead of being dropped");
    }
    if schema == "RecordFormatVersion" || name.contains("2.1.1") || name.starts_with("athleticstandard_version:") {
        return Some("version 2.1.1 is accepted, so the version list in messages names it");
    }
    if text.contains("1e400") {
        return Some("a number too large for a double is refused when the JSON is read");
    }
    None
}

/// The one message 2.1.2 changes on purpose: the report-type list names
/// `session_effort` (D238). Every case still runs, with that list extended.
pub fn as_2_1_2_issue(text: String) -> String {
    const REPORT_TYPES: &str = r#""sleep_quality"|"soreness"|"stress"|"mood"|"energy"|"note""#;
    if text.contains(REPORT_TYPES) && !text.contains("session_effort") {
        return text.replace(REPORT_TYPES, &format!(r#"{REPORT_TYPES}|"session_effort""#));
    }
    text
}

/// The one message 2.1.3 changes on purpose: the author-type list names
/// `coach` (D255). Every case still runs, with that list extended.
pub fn as_2_1_3_issue(text: String) -> String {
    const AUTHOR_TYPES: &str = "Expected 'athlete' | 'agent' | 'tool'";
    if text.ends_with(AUTHOR_TYPES) {
        return format!("{text} | 'coach'");
    }
    text
}

pub fn issue_text(issue: &Value) -> String {
    let path: Vec<String> = issue["path"]
        .as_array()
        .unwrap()
        .iter()
        .map(|segment| match segment {
            Value::String(text) => text.clone(),
            other => json::to_string(other),
        })
        .collect();
    format!("[{}] {} {}", path.join("."), issue["code"].as_str().unwrap(), issue["message"].as_str().unwrap())
}

/// The one message 3.0.0 changes on purpose: the record-type list names the
/// four record types 3.0.0 adds. Every case still runs, with that list extended.
pub fn as_3_0_0_issue(text: String) -> String {
    // 3.0.0 also adds report types, score types, and score fields (D304, D310).
    let text = text
        .replace(r#""note"|"session_effort""#, r#""note"|"session_effort"|"injury"|"illness""#)
        .replace(r#"\"note\"|\"session_effort\""#, r#"\"note\"|\"session_effort\"|\"injury\"|\"illness\""#)
        .replace(r#""time"|"reps"|"load""#, r#""time"|"reps"|"load"|"power"|"distance"|"energy""#)
        .replace(r#"\"time\"|\"reps\"|\"load\""#, r#"\"time\"|\"reps\"|\"load\"|\"power\"|\"distance\"|\"energy\""#)
        .replace(
            "A score needs duration_s, reps, or weight_kg",
            "A score needs duration_s, reps, weight_kg, power_w, distance_m, or energy_kcal",
        );
    // Only a list of every record type, which starts with athlete_profile,
    // changes. A message that names one type stays as it was.
    if text.contains("intensity_reference") || !text.contains("athlete_profile") {
        return text;
    }
    // Error lists quote the types two ways: 'a' | 'b' and "a"|"b".
    for (last, added) in [
        (
            "'nutrition_model_interpretation'",
            " | 'intensity_reference' | 'event' | 'approval' | 'calculation_result' | 'device_recording' | 'nutrition_target'",
        ),
        (
            r#"\"nutrition_model_interpretation\""#,
            r#"|\"intensity_reference\"|\"event\"|\"approval\"|\"calculation_result\"|\"device_recording\"|\"nutrition_target\""#,
        ),
        (
            r#""nutrition_model_interpretation""#,
            r#"|"intensity_reference"|"event"|"approval"|"calculation_result"|"device_recording"|"nutrition_target""#,
        ),
    ] {
        if text.contains(last) {
            return text.replacen(last, &format!("{last}{added}"), 1);
        }
    }
    text
}

/// The expected issue text after the message changes 2.1.2, 2.1.3, and 3.0.0
/// made on purpose.
pub fn expected_issue_text(issue: &Value) -> String {
    as_3_0_0_issue(as_2_1_3_issue(as_2_1_2_issue(issue_text(issue))))
}
