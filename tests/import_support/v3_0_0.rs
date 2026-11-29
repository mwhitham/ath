//! Compare a 3.0.0 import with what 2.1.0 stored, after the changes every
//! importer makes in 3.0.0.
//!
//! - Workouts gain `sport` and `machine` from the source's label (D297),
//!   `field_basis.machine`, and `environment` from an indoor flag or the
//!   weather (3.0.0 spec section 7). 2.1.0 wrote none of them.
//! - A WHOOP journal "yes" to feeling sick is an `illness` report, and a "yes"
//!   to an injury or pain question an `injury` report (D310). 2.1.0 wrote a
//!   `note` and a `soreness` report.
//!
//! The changes are listed in `build-history/v3.0.0/appendix/cli-changes.md`,
//! change 6. `tests/import_labels.rs` checks the new values.

use athleticstandard::json::{self, Map, Value};

/// Workout fields every 3.0.0 importer may add.
pub const WORKOUT_FIELDS_FROM_3_0_0: [&str; 4] = ["sport", "machine", "machine_details", "environment"];

/// A record's data as 2.1.0 wrote it. Keys keep their order.
pub fn as_2_1_0(record_type: &str, data: &mut Map<String, Value>) {
    match record_type {
        "workout_session" => {
            for field in WORKOUT_FIELDS_FROM_3_0_0 {
                data.shift_remove(field);
            }
            if let Some(Value::Object(basis)) = data.get_mut("field_basis") {
                basis.shift_remove("machine");
            }
        }
        "athlete_report" => {
            let earlier = match data.get("report_type").and_then(Value::as_str) {
                Some("illness") => "note",
                Some("injury") => "soreness",
                _ => return,
            };
            data.insert("report_type".into(), Value::String(earlier.into()));
        }
        _ => {}
    }
}

/// A stored record's JSON text as 2.1.0 wrote it.
pub fn record_json_as_2_1_0(record_type: &str, text: &str) -> String {
    let Ok(Value::Object(mut data)) = json::parse(text) else { return text.to_string() };
    as_2_1_0(record_type, &mut data);
    json::to_string(&Value::Object(data))
}
