//! GPS routes (D348–D350): the points a reader found, the recordings they
//! become, and the kilometre splits and elevation gain worked out from them.
//!
//! Every GPS route is a `position` device recording linked to its workout.
//! When the points carry altitude, speed, or distance, each becomes its own
//! recording. A recording keeps each point's instant. Its
//! `input_start_timestamp` keeps the UTC offset the source wrote, so a route
//! whose offset changes is split into one recording per offset.
//!
//! The splits and the elevation gain are 2.1.0's arithmetic, unchanged (D38,
//! D350): one split per kilometre with its time interpolated at the boundary,
//! a last partial split of 100 m or more, and climbs under 1 m between points
//! ignored. [`summarize`] works on recording readings, and [`summarize_points`]
//! on points already paired with their altitude. Both give the same result for
//! the same points.

mod trig;

use std::collections::{BTreeMap, VecDeque};

use crate::json::Value;
use crate::model::{
    time, DeviceRecordingData, FieldBasis, InputTimestampBasis, InputTimestampReceipt, MissingReason, Reading,
    ReadingKind, ReadingValue, ReceivedAtBasis, RecordingQuantity, UtcOffsetMeaning, ValueBasis,
};

/// One split per kilometre, as runners talk about a run.
pub const SPLIT_DISTANCE_M: f64 = 1000.0;

/// Elevation changes smaller than this between points are GPS noise.
pub const ELEVATION_NOISE_M: f64 = 1.0;

/// The shortest last part of a route that gets a split of its own.
pub const PARTIAL_SPLIT_MINIMUM_M: f64 = 100.0;

const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// The great-circle distance between two positions in metres, with 2.1.0's
/// arithmetic. The sine, cosine, and arcsine repeat each step V8 took, so
/// every platform gets the same last bit.
pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let to_rad = std::f64::consts::PI / 180.0;
    let d_lat = (lat2 - lat1) * to_rad;
    let d_lon = (lon2 - lon1) * to_rad;
    let half_lat = trig::sin(d_lat / 2.0);
    let half_lon = trig::sin(d_lon / 2.0);
    let a = half_lat * half_lat + trig::cos(lat1 * to_rad) * trig::cos(lat2 * to_rad) * (half_lon * half_lon);
    2.0 * EARTH_RADIUS_M * trig::asin(a.sqrt())
}

/// One point of a route for the summary: where and when, and the altitude
/// there when the source gave one.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackPoint {
    /// The latitude, in degrees.
    pub latitude: f64,
    /// The longitude, in degrees.
    pub longitude: f64,
    /// The altitude, in metres. None when the point has none.
    pub elevation_m: Option<f64>,
    /// The instant, in milliseconds since 1970-01-01 UTC.
    pub at_ms: i64,
}

/// One kilometre split, or the partial remainder.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteSplit {
    /// `km 1`, `km 2`, and so on; the remainder is `km N (partial)`.
    pub label: String,
    /// The split's time, in seconds, to a tenth of a second.
    pub duration_s: f64,
    /// The split's distance, in metres: 1000, or the rounded remainder.
    pub distance_m: f64,
}

/// What a route says about the workout it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteSummary {
    /// The first point's instant, in milliseconds since 1970-01-01 UTC.
    pub start_ms: i64,
    /// The last point's instant, in milliseconds since 1970-01-01 UTC.
    pub end_ms: i64,
    /// One split per kilometre, then the partial remainder when it is 100 m or more.
    pub splits: Vec<RouteSplit>,
    /// The route's length, in whole metres.
    pub distance_m: f64,
    /// The climbing, in whole metres. 0 when no point has an altitude.
    pub elevation_gain_m: f64,
}

/// `Math.round`.
fn js_round(value: f64) -> f64 {
    crate::model::grade::js_round(value)
}

/// `summarizeRoute` from 2.1.0: splits with times interpolated at each
/// kilometre, and climbing above the noise threshold. None for fewer than two
/// points. The points are put in time order first; points at the same instant
/// keep their order.
pub fn summarize_points(mut points: Vec<TrackPoint>) -> Option<RouteSummary> {
    if points.len() < 2 {
        return None;
    }
    // A stable sort, as Array.prototype.sort is.
    points.sort_by_key(|point| point.at_ms);
    let start_ms = points[0].at_ms;
    let mut cumulative_m = 0.0;
    let mut elevation_gain_m = 0.0;
    let mut split_start_ms = start_ms as f64;
    let mut next_boundary_m = SPLIT_DISTANCE_M;
    let mut last_elevation = points[0].elevation_m;
    let mut splits = Vec::new();
    for pair in points.windows(2) {
        let (previous, current) = (&pair[0], &pair[1]);
        let segment_m = haversine_m(previous.latitude, previous.longitude, current.latitude, current.longitude);
        let previous_cumulative_m = cumulative_m;
        cumulative_m += segment_m;
        match (current.elevation_m, last_elevation) {
            (Some(elevation), Some(last)) => {
                let rise = elevation - last;
                if rise.abs() >= ELEVATION_NOISE_M {
                    if rise > 0.0 {
                        elevation_gain_m += rise;
                    }
                    last_elevation = Some(elevation);
                }
            }
            (Some(elevation), None) => last_elevation = Some(elevation),
            _ => {}
        }
        // One leg can cross more than one boundary when GPS dropped out.
        while cumulative_m >= next_boundary_m {
            let previous_ms = previous.at_ms as f64;
            let current_ms = current.at_ms as f64;
            let fraction = if segment_m > 0.0 { (next_boundary_m - previous_cumulative_m) / segment_m } else { 1.0 };
            // Math.min(1, Math.max(0, fraction)); NaN stays NaN.
            let boundary_ms = previous_ms + (current_ms - previous_ms) * fraction.clamp(0.0, 1.0);
            splits.push(RouteSplit {
                label: format!("km {}", splits.len() + 1),
                duration_s: js_round((boundary_ms - split_start_ms) / 100.0) / 10.0,
                distance_m: SPLIT_DISTANCE_M,
            });
            split_start_ms = boundary_ms;
            next_boundary_m += SPLIT_DISTANCE_M;
        }
    }
    let end_ms = points[points.len() - 1].at_ms;
    let remainder_m = cumulative_m - (next_boundary_m - SPLIT_DISTANCE_M);
    if remainder_m >= PARTIAL_SPLIT_MINIMUM_M {
        splits.push(RouteSplit {
            label: format!("km {} (partial)", splits.len() + 1),
            duration_s: js_round((end_ms as f64 - split_start_ms) / 100.0) / 10.0,
            distance_m: js_round(remainder_m),
        });
    }
    Some(RouteSummary {
        start_ms,
        end_ms,
        splits,
        distance_m: js_round(cumulative_m),
        elevation_gain_m: js_round(elevation_gain_m),
    })
}

/// The readings of one recording, with the instant their offsets count from.
#[derive(Debug, Clone, Copy)]
pub struct TimedReadings<'a> {
    /// The recording's `start_at`, in milliseconds since 1970-01-01 UTC.
    pub start_ms: i64,
    /// The readings, each with its offset from `start_ms`.
    pub readings: &'a [Reading],
}

/// The splits and elevation gain of a route held in recordings: its
/// `position` readings and, when present, its `altitude` readings. A route
/// split by UTC offset passes each of its recordings.
///
/// Each position takes the altitude reading at the same instant. Readings at
/// one instant pair in order. A position without an altitude at its instant
/// has none, as a GPX point without `<ele>` has none.
pub fn summarize(positions: &[TimedReadings<'_>], altitudes: &[TimedReadings<'_>]) -> Option<RouteSummary> {
    let mut by_instant: BTreeMap<i64, VecDeque<f64>> = BTreeMap::new();
    for recording in altitudes {
        for reading in recording.readings {
            if let ReadingValue::Number(value) = reading.value {
                by_instant.entry(recording.start_ms + reading.offset_ms as i64).or_default().push_back(value);
            }
        }
    }
    let mut points = Vec::new();
    for recording in positions {
        for reading in recording.readings {
            let ReadingValue::Position(latitude, longitude) = reading.value else { continue };
            let at_ms = recording.start_ms + reading.offset_ms as i64;
            let elevation_m = by_instant.get_mut(&at_ms).and_then(VecDeque::pop_front);
            points.push(TrackPoint { latitude, longitude, elevation_m, at_ms });
        }
    }
    summarize_points(points)
}

// ---- Points and the recordings they become -----------------------------------

/// One point of a GPS route as a reader found it.
///
/// A reader builds one for each point it keeps, under D175's rules, and the
/// route's recordings are planned from them with [`plan_recordings`].
#[derive(Debug, Clone, PartialEq)]
pub struct RoutePoint {
    /// The point's instant, in milliseconds since 1970-01-01 UTC.
    pub at_ms: i64,
    /// The latitude, in degrees, from -90 to 90.
    pub latitude_deg: f64,
    /// The longitude, in degrees, from -180 to 180.
    pub longitude_deg: f64,
    /// The altitude, in metres. None when the source gave none.
    pub altitude_m: Option<f64>,
    /// The speed, in metres per second. None when the source gave none.
    pub speed_mps: Option<f64>,
    /// The distance from the start of the route, in metres. None when the
    /// source gave none.
    pub distance_m: Option<f64>,
    /// The point's time as the source wrote it, with the UTC offset it wrote.
    /// Points are grouped by that offset, and the first point of a group gives
    /// its recording's `input_start_timestamp`. None when the source wrote no
    /// time text for the point.
    pub input_timestamp: Option<InputTimestampReceipt>,
    /// The names of other values the source sent for this point, such as
    /// `course` or `horizontalAccuracy`. They are not recording quantities, so
    /// the reader counts them as left out.
    pub left_out: Vec<String>,
}

impl RoutePoint {
    /// A point with a position and an instant, and nothing else.
    pub fn new(at_ms: i64, latitude_deg: f64, longitude_deg: f64) -> RoutePoint {
        RoutePoint {
            at_ms,
            latitude_deg,
            longitude_deg,
            altitude_m: None,
            speed_mps: None,
            distance_m: None,
            input_timestamp: None,
            left_out: Vec::new(),
        }
    }

    /// The point with the time text the source wrote and the UTC offset in
    /// it, such as `2026-06-14T08:01:00-05:00` and `-05:00`. The offset's
    /// meaning is not documented, and the text was read with its own offset.
    pub fn with_source_time(mut self, time_text: &str, utc_offset_text: &str) -> RoutePoint {
        self.input_timestamp = Some(InputTimestampReceipt {
            timestamp_text: Some(time_text.to_string()),
            utc_offset_text: Some(utc_offset_text.to_string()),
            utc_offset_meaning: Some(UtcOffsetMeaning::MeaningNotDocumented),
            source_time_zone: None,
            source_time_zone_meaning: None,
            timestamp_basis: Some(InputTimestampBasis::SourceOffsetTimestamp),
            timestamp_missing_reason: None,
            utc_offset_missing_reason: None,
        });
        self
    }

    /// The UTC offset the source wrote for this point, such as `-05:00`.
    pub fn utc_offset_text(&self) -> Option<&str> {
        self.input_timestamp.as_ref().and_then(|receipt| receipt.utc_offset_text.as_deref())
    }

    /// A point of a workout's `route` list, as an older reader stored it.
    ///
    /// The point keeps its instant, position, and time receipt. A supplied
    /// `altitude` or `ele` is its altitude in metres, `speed` its speed in
    /// metres per second, and `distance` its distance in metres, each when it
    /// is a finite number, or text that reads as one. A negative speed or
    /// distance is not a reading: Apple Health writes -1 for an unknown speed.
    /// Every other supplied value is named in `left_out`. None when
    /// `recorded_at` is not a UTC timestamp.
    pub fn from_stored(point: &crate::model::RoutePoint) -> Option<RoutePoint> {
        let at_ms = time::parse_utc_timestamp(&point.recorded_at)?;
        let mut out = RoutePoint::new(at_ms, point.latitude_deg, point.longitude_deg);
        out.input_timestamp = point.input_timestamp.clone();
        let Some(fields) = &point.supplied_fields else { return Some(out) };
        for (name, value) in fields.0.iter() {
            let number = supplied_number(value);
            match name.as_str() {
                "altitude" | "ele" if out.altitude_m.is_none() && number.is_some() => out.altitude_m = number,
                "speed" if out.speed_mps.is_none() && number.is_some_and(|speed| speed >= 0.0) => {
                    out.speed_mps = number;
                }
                "distance" if out.distance_m.is_none() && number.is_some_and(|distance| distance >= 0.0) => {
                    out.distance_m = number;
                }
                _ => out.left_out.push(name.clone()),
            }
        }
        Some(out)
    }
}

/// A supplied value as a finite number: a JSON number, or text that reads as one.
fn supplied_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|number| number.is_finite())
}

/// What every recording of one route shares.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteRecordingBase {
    /// The source the route came from: the workout's source.
    pub source_id: String,
    /// When the route was received, a UTC instant.
    pub received_at: String,
    /// Which time `received_at` holds.
    pub received_at_basis: ReceivedAtBasis,
    /// The basis of the readings, the same as the workout's value basis. None
    /// leaves `field_basis` out.
    pub value_basis: Option<ValueBasis>,
    /// The workout the route belongs to.
    pub workout_session_id: String,
}

/// One planned recording of a route.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteRecording {
    /// `position`, `altitude`, `speed`, or `distance`.
    pub quantity: RecordingQuantity,
    /// The UTC offset group the recording holds, counted from 1 in the order
    /// the offsets first appear in time.
    pub group: usize,
    /// The recording's data, with its blocks, count, and end filled in as a
    /// new recording's are.
    pub data: DeviceRecordingData,
    /// The readings, in time order.
    pub readings: Vec<Reading>,
}

impl RouteRecording {
    /// The name the recording's import key ends with: the quantity for the
    /// first offset group, such as `position`, then `position:2`, `position:3`,
    /// and so on.
    pub fn key_name(&self) -> String {
        key_name(self.quantity, self.group)
    }
}

/// The key name of a route recording: see [`RouteRecording::key_name`].
pub fn key_name(quantity: RecordingQuantity, group: usize) -> String {
    if group <= 1 {
        quantity.as_str().to_string()
    } else {
        format!("{}:{group}", quantity.as_str())
    }
}

/// The receipt of a point the source gave no time text for: its stored
/// instant, read as an instant, and no offset.
fn instant_receipt(at_ms: i64) -> InputTimestampReceipt {
    InputTimestampReceipt {
        timestamp_text: Some(time::format_utc_millis(at_ms)),
        utc_offset_text: None,
        utc_offset_meaning: None,
        source_time_zone: None,
        source_time_zone_meaning: None,
        timestamp_basis: Some(InputTimestampBasis::SourceInstant),
        timestamp_missing_reason: None,
        utc_offset_missing_reason: Some(MissingReason::NotExposedByRoute),
    }
}

/// The recordings of a route: a `position` recording and, when any point
/// has them, `altitude`, `speed`, and `distance` recordings, linked to the
/// base's workout.
///
/// The points are put in time order; points at one instant keep their order.
/// Where the UTC offset changes inside the route, each offset gets its own
/// recordings, so every point keeps its offset in `input_start_timestamp`.
/// Each recording starts at its first reading. Nothing is planned for no
/// points.
pub fn plan_recordings(points: &[RoutePoint], base: &RouteRecordingBase) -> Vec<RouteRecording> {
    let mut sorted: Vec<&RoutePoint> = points.iter().collect();
    sorted.sort_by_key(|point| point.at_ms);
    let mut offsets: Vec<Option<&str>> = Vec::new();
    for point in &sorted {
        if !offsets.contains(&point.utc_offset_text()) {
            offsets.push(point.utc_offset_text());
        }
    }
    let mut out = Vec::new();
    for (index, offset) in offsets.iter().enumerate() {
        let group: Vec<&RoutePoint> =
            sorted.iter().copied().filter(|point| point.utc_offset_text() == *offset).collect();
        type Pick = fn(&RoutePoint) -> Option<ReadingValue>;
        let quantities: [(RecordingQuantity, &str, ReadingKind, Pick); 4] = [
            (RecordingQuantity::Position, "deg", ReadingKind::Instant, |point| {
                Some(ReadingValue::Position(point.latitude_deg, point.longitude_deg))
            }),
            (RecordingQuantity::Altitude, "m", ReadingKind::Instant, |point| {
                point.altitude_m.map(ReadingValue::Number)
            }),
            (RecordingQuantity::Speed, "m/s", ReadingKind::Instant, |point| point.speed_mps.map(ReadingValue::Number)),
            (RecordingQuantity::Distance, "m", ReadingKind::Counter, |point| {
                point.distance_m.map(ReadingValue::Number)
            }),
        ];
        for (quantity, unit, reading_kind, pick) in quantities {
            let picked: Vec<(&RoutePoint, ReadingValue)> =
                group.iter().filter_map(|point| Some((*point, pick(point)?))).collect();
            let Some((first, _)) = picked.first() else { continue };
            let readings: Vec<Reading> = picked
                .iter()
                .map(|(point, value)| Reading {
                    offset_ms: (point.at_ms - first.at_ms) as u64,
                    value: *value,
                    duration_ms: None,
                })
                .collect();
            let start_at = time::format_utc_millis(first.at_ms);
            let mut data = DeviceRecordingData {
                source_id: base.source_id.clone(),
                provider_record_id: None,
                provider_reporting_periods: None,
                received_at: base.received_at.clone(),
                received_at_basis: base.received_at_basis,
                supplied_fields: None,
                field_basis: base.value_basis.map(|value| FieldBasis {
                    activity_type: None,
                    value: Some(value),
                    route_summaries: None,
                    machine: None,
                }),
                quantity,
                unit: unit.to_string(),
                reading_kind,
                start_at: start_at.clone(),
                end_at: start_at,
                input_start_timestamp: first.input_timestamp.clone().unwrap_or_else(|| instant_receipt(first.at_ms)),
                window_ms: 1000,
                reading_count: 0,
                workout_session_id: Some(base.workout_session_id.clone()),
                source_device_id: None,
                computed_by_source: None,
                pauses: None,
                blocks: Vec::new(),
            };
            data.fill_from_readings(&readings);
            out.push(RouteRecording { quantity, group: index + 1, data, readings });
        }
    }
    out
}

/// The splits and elevation gain of planned route recordings, from their
/// position and altitude readings with [`summarize`].
pub fn summarize_recordings(recordings: &[RouteRecording]) -> Option<RouteSummary> {
    let timed = |quantity: RecordingQuantity| -> Vec<TimedReadings<'_>> {
        recordings
            .iter()
            .filter(|recording| recording.quantity == quantity)
            .filter_map(|recording| {
                Some(TimedReadings {
                    start_ms: time::parse_utc_timestamp(&recording.data.start_at)?,
                    readings: &recording.readings,
                })
            })
            .collect()
    };
    summarize(&timed(RecordingQuantity::Position), &timed(RecordingQuantity::Altitude))
}

/// The import key text of a route recording, from the import key text of its
/// workout under the same method. The readers write these keys, so a route
/// that migration step 10 moved is found again by the next import of the same
/// file (D349).
///
/// - A keyed route's workout key, such as a Garmin file name or a Strava
///   activity ID, gives `{workout key}:recording:{name}`, as a FIT file's
///   recordings are keyed.
/// - A workout key `["workout_session", source, start, n]` gives
///   `["device_recording", source, name, start, n]`.
///
/// None for any other workout key: nothing reads a route under it.
pub fn recording_import_key(workout_key: &str, key_name: &str) -> Option<String> {
    if !workout_key.starts_with('[') {
        return Some(format!("{workout_key}:recording:{key_name}"));
    }
    let Ok(Value::Array(parts)) = crate::json::parse(workout_key) else { return None };
    if parts.len() < 3 || parts[0].as_str() != Some("workout_session") {
        return None;
    }
    let mut out = vec![Value::String("device_recording".into()), parts[1].clone(), Value::String(key_name.into())];
    out.extend(parts[2..].iter().cloned());
    Some(crate::json::to_string(&Value::Array(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> RouteRecordingBase {
        RouteRecordingBase {
            source_id: "01890f3e-e7d3-7cc0-88c8-000000000001".into(),
            received_at: "2026-08-09T20:00:00.000Z".into(),
            received_at_basis: ReceivedAtBasis::ImportTime,
            value_basis: Some(ValueBasis::Provider),
            workout_session_id: "01890f3e-e7d3-7cc0-88c8-000000000002".into(),
        }
    }

    fn at(text: &str) -> i64 {
        time::parse_utc_timestamp(text).unwrap()
    }

    #[test]
    fn a_degree_of_latitude_is_about_111_km_and_a_point_is_zero() {
        assert!((haversine_m(0.0, 0.0, 1.0, 0.0) - 111_195.0).abs() < 50.0);
        assert_eq!(haversine_m(37.7749, -122.4194, 37.7749, -122.4194), 0.0);
    }

    #[test]
    fn readings_and_points_give_the_same_summary() {
        // A straight northward track, 5 m every 2 seconds, with a climb.
        let start = at("2026-08-09T19:00:00.000Z");
        let points: Vec<TrackPoint> = (0..600)
            .map(|index| TrackPoint {
                latitude: 37.0 + index as f64 * 5.0 / 111_320.0,
                longitude: -122.0,
                elevation_m: Some(20.0 + (index / 10) as f64 * 1.5),
                at_ms: start + index * 2000,
            })
            .collect();
        let positions: Vec<Reading> = points
            .iter()
            .map(|point| Reading {
                offset_ms: (point.at_ms - start) as u64,
                value: ReadingValue::Position(point.latitude, point.longitude),
                duration_ms: None,
            })
            .collect();
        // The altitude recording starts at its own first reading.
        let altitude_start = start + 2000;
        let altitudes: Vec<Reading> = points[1..]
            .iter()
            .map(|point| Reading {
                offset_ms: (point.at_ms - altitude_start) as u64,
                value: ReadingValue::Number(point.elevation_m.unwrap()),
                duration_ms: None,
            })
            .collect();
        let mut expected = points.clone();
        expected[0].elevation_m = None;
        let from_readings = summarize(
            &[TimedReadings { start_ms: start, readings: &positions }],
            &[TimedReadings { start_ms: altitude_start, readings: &altitudes }],
        )
        .unwrap();
        assert_eq!(Some(from_readings.clone()), summarize_points(expected));
        assert_eq!(from_readings.splits.len(), 3);
        assert_eq!(from_readings.splits[2].label, "km 3 (partial)");
        assert!(from_readings.elevation_gain_m > 80.0);
        assert!(summarize(&[], &[]).is_none());
    }

    #[test]
    fn a_route_becomes_position_altitude_and_speed_recordings() {
        let points = vec![
            RoutePoint { altitude_m: Some(201.0), ..RoutePoint::new(at("2026-06-14T13:02:00.000Z"), 12.75, 56.75) }
                .with_source_time("2026-06-14T08:02:00-05:00", "-05:00"),
            RoutePoint {
                altitude_m: Some(200.0),
                speed_mps: Some(2.5),
                ..RoutePoint::new(at("2026-06-14T13:01:00.000Z"), 12.5, 56.5)
            }
            .with_source_time("2026-06-14T08:01:00-05:00", "-05:00"),
        ];
        let planned = plan_recordings(&points, &base());
        let quantities: Vec<(RecordingQuantity, usize)> =
            planned.iter().map(|recording| (recording.quantity, recording.readings.len())).collect();
        assert_eq!(
            quantities,
            [(RecordingQuantity::Position, 2), (RecordingQuantity::Altitude, 2), (RecordingQuantity::Speed, 1)]
        );
        let position = &planned[0];
        assert_eq!(position.data.start_at, "2026-06-14T13:01:00.000Z");
        assert_eq!(position.data.end_at, "2026-06-14T13:02:00.000Z");
        assert_eq!(position.data.input_start_timestamp.timestamp_text.as_deref(), Some("2026-06-14T08:01:00-05:00"));
        assert_eq!(position.readings[1].offset_ms, 60_000);
        assert_eq!(position.readings[0].value, ReadingValue::Position(12.5, 56.5));
        assert_eq!(position.data.workout_session_id.as_deref(), Some(base().workout_session_id.as_str()));
        assert_eq!(position.data.reading_count, 2);
        assert_eq!(position.key_name(), "position");
        assert!(summarize_recordings(&planned).is_some());
        assert!(plan_recordings(&[], &base()).is_empty());
    }

    #[test]
    fn a_changed_offset_starts_a_recording_of_its_own() {
        let point = |text: &str, offset: &str, written: &str| {
            RoutePoint::new(at(text), 40.0, -105.0).with_source_time(written, offset)
        };
        let points = vec![
            point("2026-11-01T06:58:00.000Z", "-05:00", "2026-11-01T01:58:00-05:00"),
            point("2026-11-01T06:59:00.000Z", "-05:00", "2026-11-01T01:59:00-05:00"),
            point("2026-11-01T07:00:00.000Z", "-06:00", "2026-11-01T01:00:00-06:00"),
            point("2026-11-01T07:01:00.000Z", "-06:00", "2026-11-01T01:01:00-06:00"),
        ];
        let planned = plan_recordings(&points, &base());
        let groups: Vec<(String, String, usize)> = planned
            .iter()
            .map(|recording| {
                (
                    recording.key_name(),
                    recording.data.input_start_timestamp.utc_offset_text.clone().unwrap(),
                    recording.readings.len(),
                )
            })
            .collect();
        assert_eq!(
            groups,
            [("position".to_string(), "-05:00".to_string(), 2), ("position:2".to_string(), "-06:00".to_string(), 2)]
        );
        assert_eq!(planned[1].data.start_at, "2026-11-01T07:00:00.000Z");
    }

    #[test]
    fn a_stored_point_keeps_its_receipt_and_reads_its_supplied_values() {
        let stored = crate::model::schema::decode::<crate::model::RoutePoint>(
            &crate::json::parse(
                r#"{"recorded_at":"2026-06-14T13:01:00.000Z","latitude_deg":12.5,"longitude_deg":56.5,
                "input_timestamp":{"timestamp_text":"2026-06-14 08:01:00 -0500","utc_offset_text":"-0500",
                  "utc_offset_meaning":"meaning_not_documented","timestamp_basis":"source_offset_timestamp"},
                "supplied_fields":{"altitude":"200","course":"91","speed":"-1","horizontalAccuracy":"4"}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let point = RoutePoint::from_stored(&stored).unwrap();
        assert_eq!(point.at_ms, at("2026-06-14T13:01:00.000Z"));
        assert_eq!(point.altitude_m, Some(200.0));
        assert_eq!(point.speed_mps, None);
        assert_eq!(point.utc_offset_text(), Some("-0500"));
        assert_eq!(point.left_out, ["course", "speed", "horizontalAccuracy"]);
        let bare = crate::model::schema::decode::<crate::model::RoutePoint>(
            &crate::json::parse(
                r#"{"recorded_at":"2026-06-14T13:01:00.000Z","latitude_deg":12.5,"longitude_deg":56.5}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let planned = plan_recordings(&[RoutePoint::from_stored(&bare).unwrap()], &base());
        let receipt = &planned[0].data.input_start_timestamp;
        assert_eq!(receipt.timestamp_text.as_deref(), Some("2026-06-14T13:01:00.000Z"));
        assert_eq!(receipt.utc_offset_missing_reason, Some(MissingReason::NotExposedByRoute));
    }

    #[test]
    fn a_recording_key_follows_its_workout_key() {
        assert_eq!(recording_import_key("ride.gpx", "position").as_deref(), Some("ride.gpx:recording:position"));
        assert_eq!(
            recording_import_key(r#"["workout_session","src","2026-06-14T13:00:00.000Z",1]"#, "altitude:2").as_deref(),
            Some(r#"["device_recording","src","altitude:2","2026-06-14T13:00:00.000Z",1]"#)
        );
        assert_eq!(recording_import_key(r#"["sleep_session","src","x",0]"#, "position"), None);
    }
}
