//! A FIT activity as records: one workout per session, its device recordings,
//! and the device settings it used (3.0.0 spec sections 4.6, 4.7, and 7).
//!
//! - The workout gets `sport` and `machine` from the session's sport and
//!   sub-sport (D295, D323), the device's totals under the standard summary
//!   names (D304), one segment per lap, the weather as `environment`, and the
//!   file's fingerprint as `original_file` (D307).
//! - Each quantity the records hold becomes one device recording (D305):
//!   heart rate, position, power, cadence, speed, distance, altitude, and
//!   temperature. A gap stays a gap, a stored zero stays a zero, and a timer
//!   stop is a pause. Running and walking cadence is doubled to steps per
//!   minute (D304).
//! - The kilometre splits and climb of the route come from the position and
//!   altitude readings, with the core's arithmetic (D351). Splits become the
//!   workout's segments only when the file has no laps, and the climb is added
//!   only when the device stated none.
//! - The zone settings become intensity references with `basis: device`,
//!   written only when the device's own value changed (D303, D321). A
//!   session's zone record wins over the file's zone settings, which win over
//!   the session's threshold power (D323, rule 1).
//!
//! A file with no session is one workout from its first record to its last,
//! as in 2.1.0. Its name and key are the file name.

use serde_json::json;

use crate::error::Result;
use crate::json::{Map, Value};
use crate::model::*;

use super::candidate::{Candidate, CandidateRule, MatchKey, Section};
use super::fit::{self, FitActivity, FitPeriod, FitRecord, FitSettings, Timer};
use super::provider::CandidateSink;
use super::route_recording::{add_summary_to_data, RouteSummary};
use super::shared::{format_millis, keyed_candidate, provider_basis, timestamp_receipt};
use athleticstandard_core::route::TimedReadings;

/// One FIT file as the reader found it.
pub struct FitFile<'a> {
    /// The name the input lists: a path inside a folder or a zip archive.
    pub name: &'a str,
    pub bytes: &'a [u8],
    /// True when the file is an entry of a zip archive.
    pub in_zip: bool,
    /// The workout key. Garmin uses the file name.
    pub key: &'a str,
}

/// The `calculation_version` of a device setting `ath` copies from a file.
const SETTINGS_VERSION: &str = "fit-settings/1";

/// Add the records of one FIT activity. Returns false when the file has no
/// timed record and no session, so the caller can leave it out.
pub fn add_fit_activity(
    sink: &mut CandidateSink<'_>,
    source_id: &str,
    received_at: &str,
    file: &FitFile<'_>,
    activity: &FitActivity,
) -> Result<bool> {
    let periods = workout_periods(activity);
    if periods.is_empty() {
        return Ok(false);
    }
    for line in &activity.left_out {
        sink.leave_out(format!("{}: {line}", file.name));
    }
    for (index, &(start_ms, end_ms, session)) in periods.iter().enumerate() {
        let key = if index == 0 { file.key.to_string() } else { format!("{}#session-{}", file.key, index + 1) };
        let records: Vec<&FitRecord> =
            activity.records.iter().filter(|record| record.at_ms >= start_ms && record.at_ms <= end_ms).collect();
        let labels = session.and_then(|session| sport_and_machine(session, activity.manufacturer));
        let mut data = workout(source_id, received_at, file, activity, start_ms, end_ms, session, labels, index);
        if let Some(summary) = route_summary(activity, &records) {
            add_summary_to_data(&mut data, &summary);
        }
        for field in ["name", "route", "heart_rate_samples"] {
            sink.understood(field);
        }
        if labels.is_some() {
            sink.understood("sport");
            sink.understood("machine");
        }
        sink.begin_group(key.clone());
        let workout_id = sink.add_with_id(keyed_candidate(RecordType::WorkoutSession, data, &key)?)?;
        let (sport, machine) = labels.map_or((None, None), |(sport, machine)| (Some(sport), Some(machine)));
        add_recordings(sink, source_id, received_at, file, activity, &records, &key, &workout_id, sport, machine)?;
        if index == 0 {
            add_settings(sink, received_at, file, activity, &key, start_ms, sport, machine)?;
        }
    }
    Ok(true)
}

type Period<'a> = (i64, i64, Option<&'a FitPeriod>);

/// Each session's span, or the records' span when the file has no session.
fn workout_periods(activity: &FitActivity) -> Vec<Period<'_>> {
    let first = activity.records.first().map(|record| record.at_ms);
    let last = activity.records.last().map(|record| record.at_ms);
    if activity.sessions.is_empty() {
        return match (first, last) {
            (Some(first), Some(last)) => vec![(first, last.max(first), None)],
            _ => Vec::new(),
        };
    }
    activity
        .sessions
        .iter()
        .filter_map(|session| {
            let start = session.start_ms.or(first)?;
            let end = session
                .end_ms
                .or_else(|| session.elapsed_s.map(|seconds| start + (seconds * 1000.0).round() as i64))
                .or(last)?;
            Some((start, end.max(start), Some(session)))
        })
        .collect()
}

/// The session's sport and sub-sport as `sport` and `machine` (study section
/// 1.3; D323, rules 3, 5, and 15).
pub fn sport_and_machine(session: &FitPeriod, manufacturer: Option<u16>) -> Option<(Sport, Machine)> {
    use Machine as M;
    let sport = session.sport?;
    let sub = session.sub_sport.unwrap_or(0);
    Some(match (sport, sub) {
        (1, 1) | (4, 1) => (Sport::Running, M::Treadmill),
        (1, 45) => (Sport::Running, M::Unknown),
        (1, 58) => (Sport::Running, M::Treadmill),
        (1, _) => (Sport::Running, M::None),
        (2, 5 | 6 | 58) | (4, 6) => (Sport::Cycling, M::StationaryBike),
        (2, _) => (Sport::Cycling, M::None),
        (15 | 4, 14) => (Sport::Rowing, M::RowingMachine),
        (15, _) => (Sport::Rowing, M::None),
        (12 | 4, 25) => {
            (Sport::CrossCountrySkiing, if manufacturer == Some(fit::CONCEPT2) { M::SkiErg } else { M::Unknown })
        }
        (12, _) => (Sport::CrossCountrySkiing, M::None),
        (5, _) => (Sport::Swimming, M::None),
        (11, 27) => (Sport::Walking, M::Unknown),
        (11, _) => (Sport::Walking, M::None),
        (10, 20) => (Sport::Strength, M::None),
        (62, _) | (10, 70 | 73 | 74 | 75) => (Sport::FunctionalFitness, M::None),
        (4, 15 | 16) => (Sport::Other, M::Other),
        _ => (Sport::Other, M::Unknown),
    })
}

/// The FIT label for the workout's `activity_type`: the sport, and the
/// sub-sport when it says more.
fn activity_label(session: &FitPeriod) -> Option<String> {
    let sport = fit::sport_name(session.sport?);
    Some(match session.sub_sport.filter(|sub| *sub != 0) {
        Some(sub) => format!("{sport}/{}", fit::sub_sport_name(sub)),
        None => sport,
    })
}

#[allow(clippy::too_many_arguments)]
fn workout(
    source_id: &str,
    received_at: &str,
    file: &FitFile<'_>,
    activity: &FitActivity,
    start_ms: i64,
    end_ms: i64,
    session: Option<&FitPeriod>,
    labels: Option<(Sport, Machine)>,
    index: usize,
) -> Map<String, Value> {
    let start = format_millis(start_ms);
    let end = format_millis(end_ms);
    let mut data = Map::new();
    data.insert("source_id".into(), Value::String(source_id.into()));
    data.insert("received_at".into(), Value::String(received_at.into()));
    data.insert("received_at_basis".into(), Value::String("import_time".into()));
    data.insert("start_at".into(), Value::String(start.clone()));
    data.insert("end_at".into(), Value::String(end.clone()));
    data.insert("input_start_timestamp".into(), timestamp_receipt(&start));
    data.insert("input_end_timestamp".into(), timestamp_receipt(&end));
    let name = if index == 0 { file.name.to_string() } else { format!("{} (session {})", file.name, index + 1) };
    data.insert("name".into(), Value::String(name));
    data.insert("provider_record_id".into(), Value::String(file.key.into()));
    data.insert("source_reported_summaries".into(), Value::Array(Vec::new()));
    let label = session.and_then(activity_label);
    if let Some(label) = &label {
        data.insert("activity_type".into(), Value::String(label.clone()));
    }
    data.insert("field_basis".into(), provider_basis(label.is_some()));
    add_fit_fields(&mut data, file, activity, (start_ms, end_ms), session, labels, index);
    data
}

/// Add what a FIT file says about a workout to its data: the device's totals,
/// sport and machine, the weather, laps, the file's fingerprint, and the
/// settings kept under `supplied_fields`. The totals and sport and machine
/// replace what the data held, because the file is the device's own record.
pub fn add_fit_fields(
    data: &mut Map<String, Value>,
    file: &FitFile<'_>,
    activity: &FitActivity,
    (start_ms, end_ms): (i64, i64),
    session: Option<&FitPeriod>,
    labels: Option<(Sport, Machine)>,
    index: usize,
) {
    let sport = labels.map(|(sport, _)| sport);
    if let Some(session) = session {
        data.insert("source_reported_summaries".into(), Value::Array(summaries(&session.totals, sport)));
    }
    if let Some((sport, machine)) = labels {
        super::labels::fill(data, Some((sport, machine)));
    }
    if index == 0 {
        let mut environment = Map::new();
        if let Some(temperature) = activity.weather_temperature_c {
            environment.insert("temperature_c".into(), json!(temperature));
        }
        if let Some(humidity) = activity.weather_humidity_pct {
            environment.insert("humidity_pct".into(), json!(humidity));
        }
        if !environment.is_empty() {
            data.insert("environment".into(), Value::Object(environment));
        }
    }
    let laps: Vec<Value> = activity
        .laps
        .iter()
        .filter(|lap| lap.start_ms.is_some_and(|lap_start| lap_start >= start_ms && lap_start <= end_ms))
        .enumerate()
        .map(|(number, lap)| {
            let lap_start = lap.start_ms.unwrap_or(start_ms);
            let lap_end = lap.end_ms.unwrap_or(lap_start).clamp(lap_start, end_ms.max(lap_start));
            let mut label = format!("lap {}", number + 1);
            if let Some((_, intensity)) = lap.labels.iter().find(|(name, _)| *name == "intensity") {
                label = format!("{label} ({intensity})");
            }
            json!({
                "label": label,
                "start_offset_ms": (lap_start - start_ms) as u64,
                "end_offset_ms": (lap_end - start_ms) as u64,
                "source_reported_summaries": summaries(&lap.totals, sport),
            })
        })
        .collect();
    if !laps.is_empty() {
        data.insert("segments".into(), Value::Array(laps));
    }
    let digest = sha256_hex_bytes(file.bytes);
    let base_name = file.name.rsplit('/').next().unwrap_or(file.name);
    let base_name = base_name.strip_suffix(".gz").unwrap_or(base_name);
    let mut original = json!({
        "sha256": digest,
        "format": "fit",
        "byte_count": file.bytes.len(),
        "file_name": base_name,
        "scope": "workout",
    });
    if file.in_zip {
        original["entry"] = Value::String(file.name.into());
    }
    data.insert("original_file".into(), original);
    let mut supplied = match data.remove("supplied_fields") {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    let resting = activity
        .session_zones
        .get(&index)
        .and_then(|zones| zones.resting_heart_rate)
        .or_else(|| activity.profile.as_ref().and_then(|profile| profile.resting_heart_rate));
    if let Some(resting) = resting.filter(|_| index == 0) {
        // A setting, not a measurement (D301; D323, rule 4).
        supplied.insert("resting_heart_rate_setting_bpm".into(), json!(resting));
    }
    if let Some(session) = session {
        for (name, value) in &session.labels {
            supplied.insert((*name).into(), Value::String(value.clone()));
        }
    }
    if !supplied.is_empty() {
        data.insert("supplied_fields".into(), Value::Object(supplied));
    }
}

/// What a FIT file adds to a workout another file describes, such as a Strava
/// row: its span, first session, and labels.
pub struct FitPlan<'a> {
    pub span: (i64, i64),
    pub session: Option<&'a FitPeriod>,
    pub labels: Option<(Sport, Machine)>,
}

/// Plan a FIT file as the readings of one workout: the whole file, read as
/// its first session. None when it has no timed record and no session.
pub fn plan_for_workout(activity: &FitActivity) -> Option<FitPlan<'_>> {
    let periods = workout_periods(activity);
    let start = periods.iter().map(|period| period.0).min()?;
    let end = periods.iter().map(|period| period.1).max()?;
    let session = periods.first().and_then(|period| period.2);
    let labels = session.and_then(|session| sport_and_machine(session, activity.manufacturer));
    Some(FitPlan { span: (start, end), session, labels })
}

/// Add the recordings and device settings of a FIT file planned with
/// [`plan_for_workout`], linked to that workout.
#[allow(clippy::too_many_arguments)]
pub fn add_fit_children(
    sink: &mut CandidateSink<'_>,
    source_id: &str,
    received_at: &str,
    file: &FitFile<'_>,
    activity: &FitActivity,
    plan: &FitPlan<'_>,
    workout_key: &str,
    workout_id: &str,
) -> Result<()> {
    for line in &activity.left_out {
        sink.leave_out(format!("{}: {line}", file.name));
    }
    let records: Vec<&FitRecord> = activity.records.iter().collect();
    let (sport, machine) = plan.labels.map_or((None, None), |(sport, machine)| (Some(sport), Some(machine)));
    add_recordings(sink, source_id, received_at, file, activity, &records, workout_key, workout_id, sport, machine)?;
    add_settings(sink, received_at, file, activity, workout_key, plan.span.0, sport, machine)
}

fn sha256_hex_bytes(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The device's totals under the standard names (D304), each with what the
/// file wrote. Cadence for running and walking is doubled to steps per
/// minute; work is turned from joules into kilojoules.
fn summaries(totals: &fit::Totals, sport: Option<Sport>) -> Vec<Value> {
    let get = |name: &str| totals.iter().find(|(total, _)| *total == name).map(|(_, value)| *value);
    let doubled = matches!(sport, Some(Sport::Running | Sport::Walking));
    let cadence_unit = sport.and_then(cadence_unit).unwrap_or("rpm");
    let mut out = Vec::new();
    let mut push = |summary_type: &str, standard: f64, unit: &str, input: f64, input_unit: &str| {
        out.push(json!({
            "summary_type": summary_type,
            "standard_value": standard,
            "standard_unit": unit,
            "input_value": input,
            "input_unit": input_unit,
        }));
    };
    let same = [
        ("total_elapsed_time", "elapsed_time", "s"),
        ("total_timer_time", "timer_time", "s"),
        ("total_moving_time", "moving_time", "s"),
        ("total_distance", "distance", "m"),
        ("total_calories", "energy", "kcal"),
        ("avg_heart_rate", "average_heart_rate", "bpm"),
        ("max_heart_rate", "max_heart_rate", "bpm"),
        ("min_heart_rate", "min_heart_rate", "bpm"),
        ("avg_power", "average_power", "W"),
        ("max_power", "max_power", "W"),
        ("normalized_power", "normalized_power", "W"),
        ("avg_speed", "average_speed", "m/s"),
        ("max_speed", "max_speed", "m/s"),
        ("total_ascent", "elevation_gain", "m"),
        ("total_descent", "elevation_loss", "m"),
        ("enhanced_avg_altitude", "average_altitude", "m"),
        ("enhanced_min_altitude", "min_altitude", "m"),
        ("enhanced_max_altitude", "max_altitude", "m"),
        ("avg_temperature", "average_temperature", "°C"),
        ("max_temperature", "max_temperature", "°C"),
        ("min_temperature", "min_temperature", "°C"),
        ("training_stress_score", "training_stress_score", "score"),
        ("intensity_factor", "intensity_factor", "ratio"),
    ];
    for (fit_name, summary_type, unit) in same {
        if let Some(value) = get(fit_name) {
            push(summary_type, value, unit, value, unit);
        }
    }
    if let Some(joules) = get("total_work") {
        push("work", joules / 1000.0, "kJ", joules, "J");
    }
    for (whole, fraction, summary_type) in [
        ("avg_cadence", "avg_fractional_cadence", "average_cadence"),
        ("max_cadence", "max_fractional_cadence", "max_cadence"),
    ] {
        if let Some(value) = get(whole) {
            let written = value + get(fraction).unwrap_or(0.0);
            let input_unit = if doubled { "strides/min" } else { cadence_unit };
            push(summary_type, if doubled { written * 2.0 } else { written }, cadence_unit, written, input_unit);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn add_recordings(
    sink: &mut CandidateSink<'_>,
    source_id: &str,
    received_at: &str,
    file: &FitFile<'_>,
    activity: &FitActivity,
    records: &[&FitRecord],
    workout_key: &str,
    workout_id: &str,
    sport: Option<Sport>,
    machine: Option<Machine>,
) -> Result<()> {
    let virtual_app = activity.manufacturer == Some(fit::ZWIFT);
    let monitor_power = matches!(machine, Some(Machine::RowingMachine | Machine::SkiErg));
    let doubled = matches!(sport, Some(Sport::Running | Sport::Walking));
    let cadence_unit = sport.and_then(cadence_unit).unwrap_or("rpm");
    type Pick = fn(&FitRecord) -> Option<ReadingValue>;
    let quantities: [(RecordingQuantity, &str, ReadingKind, Pick); 8] = [
        (RecordingQuantity::HeartRate, "bpm", ReadingKind::Instant, |record| {
            record.heart_rate.map(ReadingValue::Number)
        }),
        (RecordingQuantity::Position, "deg", ReadingKind::Instant, |record| {
            Some(ReadingValue::Position(record.latitude_deg?, record.longitude_deg?))
        }),
        (RecordingQuantity::Power, "W", ReadingKind::Instant, |record| record.power.map(ReadingValue::Number)),
        (RecordingQuantity::Cadence, "", ReadingKind::Instant, |record| record.cadence.map(ReadingValue::Number)),
        (RecordingQuantity::Speed, "m/s", ReadingKind::Instant, |record| record.speed.map(ReadingValue::Number)),
        (RecordingQuantity::Distance, "m", ReadingKind::Counter, |record| record.distance.map(ReadingValue::Number)),
        (RecordingQuantity::Altitude, "m", ReadingKind::Instant, |record| record.altitude.map(ReadingValue::Number)),
        (RecordingQuantity::Temperature, "°C", ReadingKind::Instant, |record| {
            record.temperature.map(ReadingValue::Number)
        }),
    ];
    for (quantity, unit, kind, pick) in quantities {
        let picked: Vec<(i64, ReadingValue)> =
            records.iter().filter_map(|record| Some((record.at_ms, pick(record)?))).collect();
        let Some(&(first_ms, _)) = picked.first() else { continue };
        if quantity == RecordingQuantity::Position && virtual_app {
            // A place in a virtual world is not a place (D323, rule 13).
            sink.leave_out(format!(
                "{}: positions from a virtual-riding app are not places, so they were left out",
                file.name
            ));
            continue;
        }
        let readings: Vec<Reading> = picked
            .iter()
            .map(|(at_ms, value)| {
                let value = match (quantity, value) {
                    (RecordingQuantity::Cadence, ReadingValue::Number(cadence)) if doubled => {
                        ReadingValue::Number(cadence * 2.0)
                    }
                    (_, value) => *value,
                };
                Reading { offset_ms: (at_ms - first_ms) as u64, value, duration_ms: None }
            })
            .collect();
        let last_ms = picked.last().map_or(first_ms, |(at_ms, _)| *at_ms);
        let unit = if quantity == RecordingQuantity::Cadence { cadence_unit } else { unit };
        let start = format_millis(first_ms);
        let computed = match quantity {
            RecordingQuantity::Speed | RecordingQuantity::Distance => virtual_app,
            RecordingQuantity::Power => monitor_power,
            _ => false,
        };
        let pauses = pauses(&activity.timers, first_ms, last_ms);
        let mut data = json!({
            "source_id": source_id,
            "received_at": received_at,
            "received_at_basis": "import_time",
            "field_basis": { "value": "provider" },
            "quantity": quantity.as_str(),
            "unit": unit,
            "reading_kind": kind.as_str(),
            "start_at": start,
            "end_at": start,
            "input_start_timestamp": timestamp_receipt(&start),
            "window_ms": 1000,
            "reading_count": 0,
            "workout_session_id": workout_id,
            "blocks": [],
        });
        if computed {
            data["computed_by_source"] = Value::Bool(true);
        }
        if !pauses.is_empty() {
            data["pauses"] = Value::Array(pauses);
        }
        let RecordData::DeviceRecording(mut recording) = RecordData::decode(RecordType::DeviceRecording, &data)? else {
            unreachable!("a device recording decodes as one")
        };
        recording.fill_from_readings(&readings);
        let key = format!("{workout_key}:recording:{}", quantity.as_str());
        // Heart rate and positions are noted as `heart_rate_samples` and
        // `route`, the names 2.1.0 used for them.
        if !matches!(quantity, RecordingQuantity::HeartRate | RecordingQuantity::Position) {
            sink.understood(quantity.as_str());
        }
        sink.add(
            Candidate::new(RecordData::DeviceRecording(recording), MatchKey::literal(key), Section::Sample)
                .with_readings(readings),
        )?;
    }
    Ok(())
}

/// The kilometre splits and climb of a FIT file's route, read from the
/// position and altitude readings its recordings hold, by the core (D351).
/// None for positions from a virtual-riding app, which are not places.
pub fn route_summary(activity: &FitActivity, records: &[&FitRecord]) -> Option<RouteSummary> {
    if activity.manufacturer == Some(fit::ZWIFT) {
        return None;
    }
    let readings = |pick: &dyn Fn(&FitRecord) -> Option<ReadingValue>| -> (i64, Vec<Reading>) {
        let picked: Vec<(i64, ReadingValue)> =
            records.iter().filter_map(|record| Some((record.at_ms, pick(record)?))).collect();
        let first = picked.first().map_or(0, |(at_ms, _)| *at_ms);
        let readings = picked
            .into_iter()
            .map(|(at_ms, value)| Reading { offset_ms: (at_ms - first) as u64, value, duration_ms: None })
            .collect();
        (first, readings)
    };
    let (position_start, positions) =
        readings(&|record| Some(ReadingValue::Position(record.latitude_deg?, record.longitude_deg?)));
    let (altitude_start, altitudes) = readings(&|record| record.altitude.map(ReadingValue::Number));
    athleticstandard_core::route::summarize(
        &[TimedReadings { start_ms: position_start, readings: &positions }],
        &[TimedReadings { start_ms: altitude_start, readings: &altitudes }],
    )
}

/// The timer stops inside a recording's span, as offsets from its start.
fn pauses(timers: &[(i64, Timer)], first_ms: i64, last_ms: i64) -> Vec<Value> {
    let mut sorted = timers.to_vec();
    sorted.sort_by_key(|(at, _)| *at);
    let mut out = Vec::new();
    let mut stopped: Option<i64> = None;
    for (at, timer) in sorted {
        match (timer, stopped) {
            (Timer::Stop, None) => stopped = Some(at),
            (Timer::Start, Some(stop)) => {
                if stop >= first_ms && stop <= last_ms {
                    out.push(json!({ "start_offset_ms": (stop - first_ms) as u64, "end_offset_ms": (at.max(stop) - first_ms) as u64 }));
                }
                stopped = None;
            }
            _ => {}
        }
    }
    out
}

/// Where a device setting came from, strongest first (D323, rule 1).
fn chosen(
    activity: &FitActivity,
    pick: impl Fn(&FitSettings) -> Option<f64>,
) -> Option<(f64, &'static str, &FitSettings)> {
    if let Some(zones) = activity.session_zones.get(&0) {
        if let Some(value) = pick(zones) {
            return Some((value, "fit_time_in_zone", zones));
        }
    }
    if let Some(zones) = &activity.zones_target {
        if let Some(value) = pick(zones) {
            return Some((value, "fit_zones_target", zones));
        }
    }
    None
}

/// A setting found in the file: its quantity, value, method, note, whether it
/// takes the workout's sport and machine, and the name in its key.
type Found = (IntensityQuantity, f64, &'static str, Option<String>, bool, String);

#[allow(clippy::too_many_arguments)]
fn add_settings(
    sink: &mut CandidateSink<'_>,
    received_at: &str,
    file: &FitFile<'_>,
    activity: &FitActivity,
    workout_key: &str,
    start_ms: i64,
    sport: Option<Sport>,
    machine: Option<Machine>,
) -> Result<()> {
    let at = format_millis(start_ms);
    let session = activity.sessions.first();
    let mut settings: Vec<Found> = Vec::new();
    let note = |source: &str, how: Option<&str>| {
        let place = match source {
            "fit_time_in_zone" => "the zone record of the session",
            "fit_zones_target" => "the zone settings",
            "fit_session_threshold_power" => "the session's threshold power",
            _ => "the user profile",
        };
        match how {
            Some(how) => format!("From {place} in {}. Zones are built as {how}.", file.name),
            None => format!("From {place} in {}.", file.name),
        }
    };
    match chosen(activity, |zones| zones.threshold_power) {
        Some((value, source, zones)) => settings.push((
            IntensityQuantity::ThresholdPower,
            value,
            source,
            Some(note(source, zones.pwr_calc_type)),
            true,
            "threshold_power".into(),
        )),
        None => {
            if let Some(value) = session.and_then(|session| session.threshold_power) {
                let source = "fit_session_threshold_power";
                settings.push((
                    IntensityQuantity::ThresholdPower,
                    value,
                    source,
                    Some(note(source, None)),
                    true,
                    "threshold_power".into(),
                ));
            }
        }
    }
    if let Some((value, source, zones)) = chosen(activity, |zones| zones.threshold_heart_rate) {
        settings.push((
            IntensityQuantity::ThresholdHeartRate,
            value,
            source,
            Some(note(source, zones.hr_calc_type)),
            true,
            "threshold_heart_rate".into(),
        ));
    }
    if let Some((value, source, zones)) = chosen(activity, |zones| zones.max_heart_rate) {
        settings.push((
            IntensityQuantity::MaximumHeartRate,
            value,
            source,
            Some(note(source, zones.hr_calc_type)),
            true,
            "maximum_heart_rate".into(),
        ));
    }
    if let Some(profile) = &activity.profile {
        let for_sport = match sport {
            Some(Sport::Running) => profile.max_running_heart_rate,
            Some(Sport::Cycling) => profile.max_cycling_heart_rate,
            _ => None,
        };
        let from_zones = settings.iter().any(|setting| setting.0 == IntensityQuantity::MaximumHeartRate);
        if let (Some(value), false) = (for_sport.filter(|value| *value > 0.0), from_zones) {
            let source = "fit_user_profile";
            settings.push((
                IntensityQuantity::MaximumHeartRate,
                value,
                source,
                Some(note(source, None)),
                true,
                "maximum_heart_rate".into(),
            ));
        }
        if let Some(value) = profile.max_heart_rate.filter(|value| *value > 0.0) {
            let source = "fit_user_profile";
            settings.push((
                IntensityQuantity::MaximumHeartRate,
                value,
                source,
                Some(note(source, None)),
                false,
                "maximum_heart_rate:all_sports".into(),
            ));
        }
    }
    for (quantity, value, method, note, with_sport, key_name) in settings {
        let (sport, machine) = if with_sport { (sport, machine) } else { (None, None) };
        if with_sport && sport.is_none() {
            sink.leave_out(format!(
                "{}: the device's {} setting was not saved, because the file names no sport",
                file.name,
                quantity.as_str().replace('_', " ")
            ));
            continue;
        }
        let mut data = json!({
            "authorship": {
                "author": {
                    "author_type": "tool",
                    "tool": "ath",
                    "tool_version": ATHLETIC_STANDARD_VERSION,
                    "calculation_version": SETTINGS_VERSION,
                },
                "authored_at": received_at,
                "evidence": [],
                "content_version": 1,
                "status": "active",
            },
            "quantity": quantity.as_str(),
            "value": value,
            "unit": quantity.unit(),
            "effective_date": &at[..10],
            "basis": "device",
            "method": method,
        });
        if let (Some(sport), Some(machine)) = (sport, machine) {
            data["sport"] = Value::String(sport.as_str().into());
            data["machine"] = Value::String(machine.as_str().into());
        }
        if let Some(note) = note {
            data["note"] = Value::String(note);
        }
        let record = RecordData::decode(RecordType::IntensityReference, &data)?;
        let key = format!("{workout_key}:setting:{key_name}");
        sink.add(
            Candidate::new(record, MatchKey::literal(key), Section::Report)
                .with_rule(CandidateRule::DeviceSetting { at: at.clone() }),
        )?;
    }
    Ok(())
}
