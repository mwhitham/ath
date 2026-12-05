//! Compare a 3.2.0 route with what earlier versions stored.
//!
//! From 3.2.0 every GPS route is a `position` device recording linked to its
//! workout, with `altitude`, `speed`, and `distance` recordings when the points
//! have them (D348). A Garmin or Strava route's kilometre splits and climb join
//! its workout, as an Apple Health route file's always did (D350). Earlier
//! versions kept the points inside the workout as `route`.
//!
//! - A Garmin or Strava point held only its instant and position, so
//!   [`keyed_route`] rebuilds the 2.1.0 points exactly from the position
//!   readings, and [`strip_route_summaries`] removes the splits and climb.
//! - An Apple Health point also held its time text and every other `Location`
//!   attribute. A recording keeps each point's instant, position, and UTC
//!   offset, and its altitude and speed, and leaves the rest out. Both sides
//!   are compared in the form [`comparable_route`] and
//!   [`comparable_from_recordings`] give: those five values for each point.
//!
//! The change is listed in `build-history/v3.2.0/appendix/cli-changes.md`,
//! change 1.

use std::collections::{BTreeMap, VecDeque};

use athleticstandard::json::{self, Map, Value};
use athleticstandard::model::ReadingValue;
use rusqlite::Connection;

/// The quantities a route's recordings hold.
pub const ROUTE_QUANTITIES: [&str; 4] = ["position", "altitude", "speed", "distance"];

/// One current route recording.
#[derive(Debug, Clone)]
pub struct RouteRecording {
    pub record_id: String,
    pub workout_id: String,
    pub quantity: String,
    /// The UTC offset its `input_start_timestamp` keeps.
    pub utc_offset: Option<String>,
    /// Each reading's instant in milliseconds and its value.
    pub readings: Vec<(i64, Value)>,
}

fn millis(text: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(text).unwrap().timestamp_millis()
}

fn format(millis: i64) -> String {
    chrono::DateTime::from_timestamp_millis(millis).unwrap().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn value_of(value: ReadingValue) -> Value {
    match value {
        ReadingValue::Number(number) => serde_json::json!(number),
        ReadingValue::Position(lat, lon) => serde_json::json!([lat, lon]),
    }
}

/// Every current route recording of a workout that is not a FIT workout.
/// `fit_fold` handles a FIT file's recordings.
pub fn route_recordings(connection: &Connection) -> Vec<RouteRecording> {
    let current = |kind: &str| -> Vec<(String, Value)> {
        let mut statement = connection
            .prepare(
                "SELECT records.record_id, record_revisions.record_json FROM records
                   JOIN record_revisions ON record_revisions.record_id = records.record_id
                    AND record_revisions.revision = records.current_revision
                  WHERE records.record_type = ?1",
            )
            .unwrap();
        statement
            .query_map([kind], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .unwrap()
            .map(|row| {
                let (id, text) = row.unwrap();
                (id, json::parse(&text).unwrap())
            })
            .collect()
    };
    let fit_workouts: Vec<String> = current("workout_session")
        .into_iter()
        .filter(|(_, data)| super::fit_fold::is_fit_workout(data))
        .map(|(id, _)| id)
        .collect();
    let mut out = Vec::new();
    for (record_id, data) in current("device_recording") {
        let quantity = data["quantity"].as_str().unwrap().to_string();
        let Some(workout_id) = data["workout_session_id"].as_str().map(str::to_string) else { continue };
        if !ROUTE_QUANTITIES.contains(&quantity.as_str()) || fit_workouts.contains(&workout_id) {
            continue;
        }
        let start = millis(data["start_at"].as_str().unwrap());
        let readings = athleticstandard::store::recording::recording_readings(connection, &record_id, None)
            .unwrap()
            .into_iter()
            .map(|reading| (start + reading.offset_ms as i64, value_of(reading.value)))
            .collect();
        out.push(RouteRecording {
            record_id,
            workout_id,
            quantity,
            utc_offset: data["input_start_timestamp"]["utc_offset_text"].as_str().map(str::to_string),
            readings,
        });
    }
    out
}

/// The positions of a workout's route recordings in time order, with each
/// point's UTC offset.
fn positions(recordings: &[RouteRecording], workout_id: &str) -> Vec<(i64, f64, f64, Option<String>)> {
    let mut points: Vec<(i64, f64, f64, Option<String>)> = recordings
        .iter()
        .filter(|recording| recording.workout_id == workout_id && recording.quantity == "position")
        .flat_map(|recording| {
            recording.readings.iter().map(|(at, value)| {
                (*at, value[0].as_f64().unwrap(), value[1].as_f64().unwrap(), recording.utc_offset.clone())
            })
        })
        .collect();
    points.sort_by_key(|point| point.0);
    points
}

/// A workout's route in the shape a 2.1.0 Garmin or Strava import stored:
/// each point's instant and position. None when the workout has no route.
pub fn keyed_route(recordings: &[RouteRecording], workout_id: &str) -> Option<Vec<Value>> {
    let points = positions(recordings, workout_id);
    (!points.is_empty()).then(|| {
        points
            .into_iter()
            .map(|(at, lat, lon, _)| {
                serde_json::json!({ "recorded_at": format(at), "latitude_deg": lat, "longitude_deg": lon })
            })
            .collect()
    })
}

fn comparable_point(at: &str, lat: &Value, lon: &Value, offset: Value, altitude: Value, speed: Value) -> Value {
    serde_json::json!({ "at": at, "lat": lat, "lon": lon, "offset": offset, "altitude": altitude, "speed": speed })
}

/// A route a workout held in its own `route` list, in the comparable form:
/// each point's instant, position, UTC offset, altitude, and speed, in time
/// order. The altitude is `altitude` or `ele`, and a negative speed is none,
/// as the route writer reads them.
pub fn comparable_route(route: &[Value]) -> Value {
    let number = |value: Option<&Value>| -> Value {
        let parsed = match value {
            Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
            Some(Value::Number(number)) => number.as_f64(),
            _ => None,
        };
        parsed.filter(|number| number.is_finite()).map_or(Value::Null, |number| serde_json::json!(number))
    };
    let mut points: Vec<(i64, Value)> = route
        .iter()
        .map(|point| {
            let fields = &point["supplied_fields"];
            let altitude = number(fields.get("altitude").or_else(|| fields.get("ele")));
            let speed = match number(fields.get("speed")) {
                Value::Number(speed) if speed.as_f64().unwrap() < 0.0 => Value::Null,
                other => other,
            };
            let at = point["recorded_at"].as_str().unwrap();
            let offset = point["input_timestamp"]["utc_offset_text"].clone();
            (millis(at), comparable_point(at, &point["latitude_deg"], &point["longitude_deg"], offset, altitude, speed))
        })
        .collect();
    points.sort_by_key(|point| point.0);
    Value::Array(points.into_iter().map(|(_, point)| point).collect())
}

/// A workout's route recordings in the comparable form of [`comparable_route`].
/// Each position takes the altitude and speed read at its instant.
pub fn comparable_from_recordings(recordings: &[RouteRecording], workout_id: &str) -> Value {
    let by_instant = |quantity: &str| -> BTreeMap<i64, VecDeque<Value>> {
        let mut out: BTreeMap<i64, VecDeque<Value>> = BTreeMap::new();
        for recording in
            recordings.iter().filter(|recording| recording.workout_id == workout_id && recording.quantity == quantity)
        {
            for (at, value) in &recording.readings {
                out.entry(*at).or_default().push_back(value.clone());
            }
        }
        out
    };
    let (mut altitudes, mut speeds) = (by_instant("altitude"), by_instant("speed"));
    let take = |map: &mut BTreeMap<i64, VecDeque<Value>>, at: i64| {
        map.get_mut(&at).and_then(VecDeque::pop_front).unwrap_or(Value::Null)
    };
    Value::Array(
        positions(recordings, workout_id)
            .into_iter()
            .map(|(at, lat, lon, offset)| {
                let altitude = take(&mut altitudes, at);
                let speed = take(&mut speeds, at);
                comparable_point(
                    &format(at),
                    &serde_json::json!(lat),
                    &serde_json::json!(lon),
                    offset.map_or(Value::Null, Value::String),
                    altitude,
                    speed,
                )
            })
            .collect(),
    )
}

/// Remove what a route's summary added to a Garmin or Strava workout (D350):
/// its kilometre splits, the climb, and `field_basis.route_summaries`. 2.1.0
/// worked them out only for Apple Health route files.
pub fn strip_route_summaries(data: &mut Map<String, Value>) {
    let calculated = data
        .get("field_basis")
        .and_then(|basis| basis.get("route_summaries"))
        .is_some_and(|basis| basis == "calculated_on_import");
    if !calculated {
        return;
    }
    if let Some(Value::Object(basis)) = data.get_mut("field_basis") {
        basis.shift_remove("route_summaries");
    }
    let splits = data.get("segments").and_then(Value::as_array).is_some_and(|segments| {
        segments.iter().all(|segment| segment["label"].as_str().is_some_and(|label| label.starts_with("km ")))
    });
    if splits {
        data.shift_remove("segments");
    }
    if let Some(Value::Array(summaries)) = data.get_mut("source_reported_summaries") {
        summaries.retain(|summary| summary["summary_type"] != "elevation_gain");
    }
}

/// Take `"route":[...]` out of a record's JSON text, which may hold labels
/// that are not valid JSON. Returns the text without it, and the route.
pub fn take_route_text(text: &str) -> (String, Option<Vec<Value>>) {
    let marker = "\"route\":[";
    let Some(found) = text.find(marker) else { return (text.to_string(), None) };
    let open = found + marker.len() - 1;
    let bytes = text.as_bytes();
    let (mut depth, mut in_string, mut escaped, mut close) = (0, false, false, open);
    for (index, byte) in bytes.iter().enumerate().skip(open) {
        if in_string {
            match (escaped, byte) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'[' | b'{' => depth += 1,
            b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    close = index;
                    break;
                }
            }
            _ => {}
        }
    }
    let route = json::parse(&text[open..=close]).unwrap().as_array().unwrap().clone();
    let (start, end) = if text[..found].ends_with(',') {
        (found - 1, close + 1)
    } else if text[close + 1..].starts_with(',') {
        (found, close + 2)
    } else {
        (found, close + 1)
    };
    (format!("{}{}", &text[..start], &text[end..]), Some(route))
}
