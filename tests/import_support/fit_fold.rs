//! Compare a 3.0.0 FIT import with what 2.1.0 stored.
//!
//! 3.0.0 keeps a FIT file's heart rate and route as device recordings beside
//! the workout (D305) and adds the file's fingerprint, sport, machine, totals,
//! laps, weather, and settings (3.0.0 spec section 7). 2.1.0 put the heart
//! rate and the route inside the workout. For a comparison with 2.1.0 output,
//! [`fold`] puts each recording's readings back into its workout in the 2.1.0
//! shape and removes what 2.1.0 never wrote. The readings must then equal
//! what 2.1.0 stored, so the move loses nothing. The change is listed in
//! `build-history/v3.0.0/appendix/cli-changes.md`, change 5.

use std::collections::HashMap;

use athleticstandard::json::{self, Map, Value};
use rusqlite::Connection;

/// Workout fields a 2.1.0 FIT import never wrote.
const FIT_FIELDS_FROM_3_0_0: [&str; 7] =
    ["original_file", "sport", "machine", "activity_type", "segments", "environment", "supplied_fields"];

/// A recording's quantity, start in milliseconds, and readings as (offset, value).
pub type Recorded = (String, i64, Vec<(u64, Value)>);

/// Each current recording's quantity, start, and readings, by record ID.
pub fn recordings(connection: &Connection) -> HashMap<String, Recorded> {
    let mut out: HashMap<String, Recorded> = HashMap::new();
    let mut statement = connection
        .prepare(
            "SELECT blocks.recording_id, recordings.quantity, recordings.start_ms, blocks.readings_json
               FROM device_recording_blocks AS blocks
               JOIN device_recordings AS recordings ON recordings.record_id = blocks.recording_id
              WHERE blocks.valid_to_revision IS NULL
              ORDER BY blocks.recording_id, blocks.window_index, blocks.part",
        )
        .unwrap();
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, String>(3)?))
        })
        .unwrap();
    for row in rows {
        let (id, quantity, start_ms, text) = row.unwrap();
        let block = json::parse(&text).unwrap();
        let entry = out.entry(id).or_insert_with(|| (quantity, start_ms, Vec::new()));
        for (offset, value) in block["offsets_ms"].as_array().unwrap().iter().zip(block["values"].as_array().unwrap()) {
            entry.2.push((offset.as_u64().unwrap(), value.clone()));
        }
    }
    out
}

fn millis(text: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(text).unwrap().timestamp_millis()
}

fn format(millis: i64) -> String {
    chrono::DateTime::from_timestamp_millis(millis).unwrap().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// True for a workout a 3.0.0 FIT import wrote.
pub fn is_fit_workout(data: &Value) -> bool {
    data.pointer("/original_file/format").and_then(Value::as_str) == Some("fit")
}

/// True for a device setting `ath` copied from a FIT file.
pub fn is_fit_setting(data: &Value) -> bool {
    data.pointer("/authorship/author/calculation_version").and_then(Value::as_str) == Some("fit-settings/1")
}

/// Put a recording's readings into a FIT workout in the 2.1.0 shape: heart
/// rate as `heart_rate_samples` with offsets from the workout's start, and
/// positions as `route` with their instants.
pub fn fold_into(workout: &mut Map<String, Value>, quantity: &str, start_ms: i64, readings: &[(u64, Value)]) {
    let workout_start = millis(workout["start_at"].as_str().unwrap());
    match quantity {
        "heart_rate" => {
            let samples: Vec<Value> = readings
                .iter()
                .map(|(offset, value)| {
                    serde_json::json!({ "offset_ms": start_ms + *offset as i64 - workout_start, "bpm": value })
                })
                .collect();
            workout.insert("heart_rate_samples".into(), Value::Array(samples));
        }
        "position" => {
            let route: Vec<Value> = readings
                .iter()
                .map(|(offset, value)| {
                    serde_json::json!({
                        "recorded_at": format(start_ms + *offset as i64),
                        "latitude_deg": value[0],
                        "longitude_deg": value[1],
                    })
                })
                .collect();
            workout.insert("route".into(), Value::Array(route));
        }
        other => panic!("2.1.0 kept no {other} readings from a FIT file"),
    }
}

/// Remove what a 2.1.0 FIT import never wrote from a 3.0.0 FIT workout.
pub fn strip(workout: &mut Map<String, Value>) {
    for field in FIT_FIELDS_FROM_3_0_0 {
        workout.remove(field);
    }
    if let Some(Value::Object(basis)) = workout.get_mut("field_basis") {
        basis.remove("machine");
        basis.remove("activity_type");
    }
}

/// The 2.1.0 wording of a refusal 3.0.0 words more exactly: a compressed
/// timestamp is read now, unless it comes before any full timestamp.
pub fn as_2_1_0_line(line: &str) -> String {
    line.replace(
        "a compressed FIT timestamp comes before any full timestamp",
        "compressed FIT timestamps are left unread",
    )
}

/// The report fields 3.0.0 adds for a FIT file: the recording quantities and
/// the labels it reads.
pub const FIT_UNDERSTOOD_FROM_3_0_0: [&str; 8] =
    ["power", "cadence", "speed", "distance", "altitude", "temperature", "sport", "machine"];
