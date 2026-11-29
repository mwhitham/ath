//! Threshold methods and maximum heart-rate estimates: read what each method
//! needs, run its arithmetic in `thresholds`, and say what may be saved
//! (3.0.0 spec section 6; D302, D318, D320, D322).
//!
//! - The fitted methods, the fraction rules, and peak power read every
//!   workout with the requested sport and machine that starts in a window of
//!   days ending on `end_date`, in the athlete's time zone. Best efforts come
//!   from their recordings under the gap rule of `recorded`.
//! - The field tests read one workout a person names (`--record`), from a
//!   start time or lap they name.
//! - `highest_heart_rate_held_5_s` reads every heart-rate recording in the 365
//!   days ending on `end_date`; the age formula reads the profile's birth year.
//!
//! Nothing is saved here. The outcome lists the intensity references a person
//! may save, each with its basis and method, and what they must confirm first.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::Serialize;

use super::methods::Profile;
use super::record::StoredRecord;
use super::recorded::{self, ReadRecording, WindowEffort, WindowWorkout};
use super::thresholds::{self as t, BestEffort, EffortLabels, EffortOrigin};
use crate::error::Result;
use crate::json::Value;
use crate::model::{time, EvidenceReference, ReadingValue, RecordingQuantity};
use rusqlite::Connection;

/// An intensity reference a person may save from the outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReferenceToSave {
    pub quantity: String,
    pub value: f64,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sport: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    pub effective_date: String,
    pub basis: String,
    pub method: String,
    /// The records a saved reference cites; a `model` value cites the saved
    /// calculation result instead.
    pub evidence: Vec<EvidenceReference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Saved only when the person asks for it specifically (supplement 6).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_when_asked: bool,
}

/// What a threshold method found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThresholdOutcome {
    pub operation: String,
    pub parameters: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_end: Option<String>,
    /// The method's own result, with the names and units of its study.
    pub result: Value,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<WindowEffort>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<EffortLabels>,
    /// What a person must confirm before a value becomes the one in effect.
    pub confirm_before_saving: Vec<String>,
    pub references_to_save: Vec<ReferenceToSave>,
}

/// What `ath apply` passed in.
pub struct ThresholdRequest<'a> {
    pub operation: &'a str,
    pub record: Option<&'a StoredRecord>,
    pub parameters: &'a BTreeMap<String, String>,
    pub max_gap_s: u64,
}

/// The outcome, or the plain reason the method refused, and every record read.
pub struct ThresholdRun {
    pub outcome: std::result::Result<ThresholdOutcome, String>,
    pub evidence: Vec<EvidenceReference>,
}

fn serialized<T: Serialize>(value: &T) -> Value {
    crate::json::to_value(value)
}

/// The day ranges of a window in the athlete's time zone, as UTC instants.
fn window_bounds(end_date: &str, days: u32, profile: &Profile) -> Result<(String, i64, i64)> {
    let end = NaiveDate::parse_from_str(end_date, "%Y-%m-%d")
        .map_err(|_| crate::error::Error::refused(format!("end_date {end_date} is not a date")))?;
    let start = end - chrono::Days::new(u64::from(days.saturating_sub(1)));
    let start_text = start.format("%Y-%m-%d").to_string();
    let day_start = |date: &str| -> Result<i64> {
        let instant = match profile.time_zone.as_deref() {
            Some(zone) => crate::view::calendar::start_of_date_in_zone(date, zone)?,
            None => format!("{date}T00:00:00.000Z"),
        };
        Ok(time::parse_utc_timestamp(&instant).unwrap_or_default())
    };
    let from = day_start(&start_text)?;
    let to = day_start(&crate::view::calendar::next_calendar_date(end_date)?)? - 1;
    Ok((start_text, from, to))
}

fn today(profile: &Profile) -> String {
    let now = time::now_utc();
    profile
        .time_zone
        .as_deref()
        .and_then(|zone| crate::view::calendar::calendar_date_in_zone(&now, zone).ok())
        .unwrap_or_else(|| now[..10].to_string())
}

/// The usual spacing of a recording's readings, in milliseconds.
fn interval_ms(readings: &[(i64, f64)]) -> i64 {
    let mut steps: Vec<i64> = readings.windows(2).map(|pair| pair[1].0 - pair[0].0).filter(|step| *step > 0).collect();
    steps.sort_unstable();
    steps.get(steps.len() / 2).copied().unwrap_or(1000)
}

fn numbers(recording: &ReadRecording, base_ms: i64) -> Vec<(i64, f64)> {
    recording
        .readings
        .iter()
        .filter_map(|reading| match reading.value {
            ReadingValue::Number(value) => Some((recording.start_ms + reading.offset_ms as i64 - base_ms, value)),
            _ => None,
        })
        .collect()
}

struct Params<'a> {
    map: &'a BTreeMap<String, String>,
    used: BTreeMap<String, Value>,
}

impl Params<'_> {
    fn text(&mut self, name: &str) -> Option<String> {
        let value = self.map.get(name).cloned();
        if let Some(value) = &value {
            self.used.insert(name.into(), Value::String(value.clone()));
        }
        value
    }

    fn text_or(&mut self, name: &str, default: String) -> String {
        let value = self.map.get(name).cloned().unwrap_or(default);
        self.used.insert(name.into(), Value::String(value.clone()));
        value
    }

    fn number<T: std::str::FromStr + Copy + Into<f64>>(
        &mut self,
        name: &str,
        default: T,
    ) -> std::result::Result<T, String> {
        let value = match self.map.get(name) {
            Some(text) => text.parse().map_err(|_| format!("{name}: {text} is not a number"))?,
            None => default,
        };
        self.used.insert(name.into(), serde_json::json!(value.into()));
        Ok(value)
    }

    fn flag(&mut self, name: &str) -> std::result::Result<bool, String> {
        let value = match self.map.get(name).map(String::as_str) {
            None | Some("false") => false,
            Some("true") => true,
            Some(other) => return Err(format!("{name}: {other} is not true or false")),
        };
        self.used.insert(name.into(), Value::Bool(value));
        Ok(value)
    }
}

const FITS_POWER: [&str; 4] = [
    t::CRITICAL_POWER_LINEAR_WORK_TIME,
    t::CRITICAL_POWER_LINEAR_INVERSE_TIME,
    t::CRITICAL_POWER_HYPERBOLIC,
    t::CRITICAL_POWER_THREE_PARAMETER,
];
const FITS_SPEED: [&str; 4] = [
    t::CRITICAL_SPEED_LINEAR_DISTANCE_TIME,
    t::CRITICAL_SPEED_LINEAR_INVERSE_TIME,
    t::CRITICAL_SPEED_HYPERBOLIC,
    t::CRITICAL_SPEED_THREE_PARAMETER,
];
const TESTS: [&str; 5] = [
    t::THREE_MINUTE_ALL_OUT_CYCLING_TEST,
    t::THREE_MINUTE_ALL_OUT_ROWING_TEST,
    t::THREE_MINUTE_ALL_OUT_RUNNING_TEST,
    t::CRITICAL_SWIM_SPEED_400_AND_200_M,
    t::THIRTY_MINUTE_RUNNING_TIME_TRIAL,
];

/// Every operation a threshold skill may name.
pub fn is_threshold_operation(operation: &str) -> bool {
    t::THRESHOLD_OPERATIONS.contains(&operation)
        || operation == t::AGE_FORMULA_208_MINUS_0_7_AGE
        || operation == t::HIGHEST_HEART_RATE_HELD_5_S
}

/// True when the operation reads one workout a person names.
pub fn needs_record(operation: &str) -> bool {
    TESTS.contains(&operation)
}

/// Run one threshold method.
pub fn run(connection: &Connection, request: &ThresholdRequest<'_>, profile: &Profile) -> Result<ThresholdRun> {
    let mut evidence = Vec::new();
    let outcome = run_inner(connection, request, profile, &mut evidence)?;
    evidence.sort_by(|left, right| (&left.record_id, left.revision).cmp(&(&right.record_id, right.revision)));
    evidence.dedup();
    Ok(ThresholdRun { outcome, evidence })
}

fn run_inner(
    connection: &Connection,
    request: &ThresholdRequest<'_>,
    profile: &Profile,
    evidence: &mut Vec<EvidenceReference>,
) -> Result<std::result::Result<ThresholdOutcome, String>> {
    let operation = request.operation;
    let mut params = Params { map: request.parameters, used: BTreeMap::new() };
    macro_rules! refuse {
        ($result:expr) => {
            match $result {
                Ok(value) => value,
                Err(error) => return Ok(Err(error.to_string())),
            }
        };
    }
    if needs_record(operation) {
        let Some(record) = request.record else {
            return Ok(Err(format!("{operation} reads one test workout: name it with --record <workout-session-id>")));
        };
        return run_test(connection, operation, record, &mut params, profile, request.max_gap_s, evidence);
    }
    if request.record.is_some() {
        return Ok(Err(format!("{operation} reads every workout in a window; it takes no --record")));
    }
    let end_date = params.text_or("end_date", today(profile));
    if operation == t::AGE_FORMULA_208_MINUS_0_7_AGE {
        let year: i32 = end_date[..4].parse().unwrap_or(0);
        if let Some(reference) = profile_reference(connection)? {
            evidence.push(reference);
        }
        let outcome = match t::age_formula_208_minus_0_7_age(profile.birth_year, year) {
            Ok(result) => result,
            Err(refusal) => return Ok(Err(crate::json::encode(&serialized(&refusal)))),
        };
        return Ok(Ok(ThresholdOutcome {
            operation: operation.into(),
            parameters: params.used,
            period_start: None,
            period_end: Some(end_date.clone()),
            result: serialized(&outcome),
            efforts: Vec::new(),
            labels: None,
            confirm_before_saving: vec![
                "The athlete agrees to use an age estimate, which may be about 10 bpm off (D320).".into(),
            ],
            references_to_save: vec![ReferenceToSave {
                quantity: "maximum_heart_rate".into(),
                value: outcome.maximum_heart_rate_bpm as f64,
                unit: "bpm".into(),
                sport: None,
                machine: None,
                effective_date: end_date,
                basis: "model".into(),
                method: operation.into(),
                evidence: Vec::new(),
                note: Some("An age estimate; it may be about 10 bpm off.".into()),
                only_when_asked: false,
            }],
        }));
    }
    if operation == t::HIGHEST_HEART_RATE_HELD_5_S {
        return held_heart_rate(connection, operation, &end_date, &mut params, profile, evidence);
    }
    // Window methods: the fits, the fraction rules, and peak power.
    let sport = refuse!(params.text("sport").ok_or("needs --set sport=<sport>"));
    let machine = refuse!(params.text("machine").ok_or("needs --set machine=<machine>"));
    refuse!(t::check_sport_machine(operation, &sport, &machine));
    let window_days: u32 = refuse!(params.number("window_days", t::DEFAULT_WINDOW_DAYS));
    refuse!(t::check_window_days(operation, window_days));
    let confirmed = refuse!(params.flag("efforts_confirmed_maximal"));
    let (period_start, from_ms, to_ms) = window_bounds(&end_date, window_days, profile)?;
    if let Some(reference) = profile_reference(connection)? {
        evidence.push(reference);
    }
    let quantity = if FITS_SPEED.contains(&operation) { RecordingQuantity::Speed } else { RecordingQuantity::Power };
    let workouts = recorded::window_workouts(connection, &sport, &machine, quantity, from_ms, to_ms)?;
    for workout in &workouts {
        evidence.push(workout.reference.clone());
        evidence.extend(workout.recordings.iter().map(|recording| recording.reference.clone()));
    }
    let base = |references: Vec<ReferenceToSave>, result: Value, efforts: Vec<WindowEffort>, labels, confirm| {
        ThresholdOutcome {
            operation: operation.into(),
            parameters: BTreeMap::new(),
            period_start: Some(period_start.clone()),
            period_end: Some(end_date.clone()),
            result,
            efforts,
            labels,
            confirm_before_saving: confirm,
            references_to_save: references,
        }
    };
    let reference =
        |quantity: &str, value: f64, unit: &str, basis: &str, references: Vec<EvidenceReference>| ReferenceToSave {
            quantity: quantity.into(),
            value,
            unit: unit.into(),
            sport: Some(sport.clone()),
            machine: Some(machine.clone()),
            effective_date: end_date.clone(),
            basis: basis.into(),
            method: operation.into(),
            evidence: references,
            note: (!confirmed && basis == "model").then(|| "efforts not confirmed as maximal".to_string()),
            only_when_asked: false,
        };
    let confirm_fit = vec![
        "Each effort was a true maximal effort for its duration (efforts_confirmed_maximal).".to_string(),
        "The window reflects current fitness, with no illness, injury, or long break inside it.".into(),
        "The efforts came from comparable devices, when sources_used is more than 1.".into(),
    ];
    if operation == t::BEST_1_SECOND_POWER || operation == t::BEST_5_SECOND_POWER {
        let recordings: Vec<(&WindowWorkout, &ReadRecording)> = workouts
            .iter()
            .flat_map(|workout| workout.recordings.iter().map(move |recording| (workout, recording)))
            .collect();
        let inputs: Vec<t::PowerRecording> = recordings
            .iter()
            .map(|(_, recording)| {
                let readings = numbers(recording, recording.start_ms);
                t::PowerRecording { interval_ms: interval_ms(&readings), readings }
            })
            .collect();
        let found = refuse!(if operation == t::BEST_1_SECOND_POWER {
            t::best_1_second_power(&inputs)
        } else {
            t::best_5_second_power(&inputs)
        });
        let (workout, recording) = recordings[found.recording_index];
        let mut outcome = base(
            vec![reference(
                "peak_power",
                found.peak_power,
                "W",
                "recorded",
                vec![workout.reference.clone(), recording.reference.clone()],
            )],
            serialized(&found),
            Vec::new(),
            None,
            vec!["The effort was a full sprint, not a burst inside a ride.".into()],
        );
        outcome.parameters = params.used;
        return Ok(Ok(outcome));
    }
    let durations: Vec<u32> = match params.text("durations_s") {
        Some(text) => refuse!(text
            .split(',')
            .map(|part| part.trim().parse::<u32>().map_err(|_| format!("durations_s: {part} is not a whole number")))
            .collect::<std::result::Result<Vec<u32>, String>>()),
        None => match operation {
            t::FRACTION_OF_BEST_20_MINUTE_POWER => vec![1200],
            t::FRACTION_OF_BEST_8_MINUTE_POWER => vec![480],
            _ => t::default_durations_s(operation).map(<[u32]>::to_vec).unwrap_or_default(),
        },
    };
    params.used.insert("durations_s".into(), serialized(&durations));
    if FITS_POWER.contains(&operation) || FITS_SPEED.contains(&operation) {
        refuse!(t::check_durations(operation, &durations));
    }
    let durations_u64: Vec<u64> = durations.iter().map(|duration| u64::from(*duration)).collect();
    let found = recorded::best_efforts_in(&workouts, &durations_u64, request.max_gap_s);
    let efforts: Vec<WindowEffort> = found.iter().flatten().cloned().collect();
    params.used.insert("max_gap_s".into(), serialized(&request.max_gap_s));
    let best: Vec<BestEffort> = efforts
        .iter()
        .map(|effort| BestEffort { duration_s: effort.effort.duration_s as f64, mean: effort.effort.mean })
        .collect();
    let origins: Vec<EffortOrigin> = efforts
        .iter()
        .map(|effort| EffortOrigin {
            workout: effort.workout_id.clone(),
            source: effort.source_id.clone(),
            start_ms: time::parse_utc_timestamp(&effort.effort.start_at).unwrap_or_default(),
            end_ms: time::parse_utc_timestamp(&effort.effort.end_at).unwrap_or_default(),
        })
        .collect();
    let labels = t::effort_labels(&origins);
    let effort_evidence: Vec<EvidenceReference> = efforts
        .iter()
        .map(|effort| EvidenceReference { record_id: effort.recording_id.clone(), revision: effort.recording_revision })
        .collect();
    let fraction_param = |params: &mut Params<'_>| -> std::result::Result<f64, String> {
        let fraction = params.number("fraction", t::default_fraction(operation).unwrap_or(0.95))?;
        t::check_fraction(operation, fraction).map_err(|error| error.to_string())?;
        Ok(fraction)
    };
    let mut outcome = match operation {
        t::FRACTION_OF_BEST_20_MINUTE_POWER | t::FRACTION_OF_BEST_8_MINUTE_POWER => {
            let fraction = refuse!(fraction_param(&mut params));
            let best_mean = efforts.first().map(|effort| effort.effort.mean);
            let (value, result) = if operation == t::FRACTION_OF_BEST_20_MINUTE_POWER {
                let result = refuse!(t::fraction_of_best_20_minute_power(best_mean, fraction));
                (result.threshold_power, serialized(&result))
            } else {
                let result = refuse!(t::fraction_of_best_8_minute_power(best_mean, fraction));
                (result.threshold_power, serialized(&result))
            };
            base(
                vec![reference("threshold_power", value, "W", "model", effort_evidence)],
                result,
                efforts,
                Some(labels),
                confirm_fit,
            )
        }
        op if FITS_POWER.contains(&op) => {
            let (threshold, capacity, acceptable, result) = match op {
                t::CRITICAL_POWER_THREE_PARAMETER => {
                    let r = refuse!(t::critical_power_three_parameter(&best));
                    (r.threshold_power, r.work_capacity_above_threshold, r.fit_acceptable, serialized(&r))
                }
                _ => {
                    let r = refuse!(match op {
                        t::CRITICAL_POWER_LINEAR_WORK_TIME => t::critical_power_linear_work_time(&best),
                        t::CRITICAL_POWER_LINEAR_INVERSE_TIME => t::critical_power_linear_inverse_time(&best),
                        _ => t::critical_power_hyperbolic(&best),
                    });
                    (r.threshold_power, r.work_capacity_above_threshold, r.fit_acceptable, serialized(&r))
                }
            };
            // A fit that is not acceptable is not offered for saving (main study 5.1).
            let references = if acceptable {
                vec![
                    reference("threshold_power", threshold, "W", "model", Vec::new()),
                    reference("work_capacity_above_threshold", capacity, "kJ", "model", Vec::new()),
                ]
            } else {
                Vec::new()
            };
            let mut confirm = confirm_fit;
            confirm.push(
                "Whether work_capacity_above_threshold is wanted at all; field estimates of it have large errors."
                    .into(),
            );
            base(references, result, efforts, Some(labels), confirm)
        }
        op => {
            let (speed, distance, acceptable, result) = match op {
                t::CRITICAL_SPEED_THREE_PARAMETER => {
                    let r = refuse!(t::critical_speed_three_parameter(&best));
                    (r.threshold_speed, r.distance_above_threshold, r.fit_acceptable, serialized(&r))
                }
                _ => {
                    let r = refuse!(match op {
                        t::CRITICAL_SPEED_LINEAR_DISTANCE_TIME => t::critical_speed_linear_distance_time(&best),
                        t::CRITICAL_SPEED_LINEAR_INVERSE_TIME => t::critical_speed_linear_inverse_time(&best),
                        _ => t::critical_speed_hyperbolic(&best),
                    });
                    (r.threshold_speed, r.distance_above_threshold, r.fit_acceptable, serialized(&r))
                }
            };
            let references = if acceptable {
                vec![
                    reference("threshold_speed", speed, "m/s", "model", Vec::new()),
                    reference("distance_capacity_above_threshold", distance, "m", "model", Vec::new()),
                ]
            } else {
                Vec::new()
            };
            base(references, result, efforts, Some(labels), confirm_fit)
        }
    };
    outcome.parameters = params.used;
    Ok(Ok(outcome))
}

fn profile_reference(connection: &Connection) -> Result<Option<EvidenceReference>> {
    use rusqlite::OptionalExtension;
    Ok(connection
        .query_row(
            "SELECT record_id, current_revision FROM records WHERE record_type = 'athlete_profile' AND is_deleted = 0
             ORDER BY created_at, record_id LIMIT 1",
            [],
            |row| Ok(EvidenceReference { record_id: row.get(0)?, revision: row.get::<_, i64>(1)? as u64 }),
        )
        .optional()?)
}

/// A lap of a workout by its label: its start offset, length, and distance.
fn lap(workout: &StoredRecord, label: &str) -> std::result::Result<(i64, f64, Option<f64>), String> {
    let laps = workout.data.get("segments").and_then(Value::as_array).cloned().unwrap_or_default();
    let found = laps
        .iter()
        .find(|lap| lap.get("label").and_then(Value::as_str) == Some(label))
        .ok_or_else(|| format!("the workout has no lap labelled {label}"))?;
    let start =
        found.get("start_offset_ms").and_then(Value::as_f64).ok_or_else(|| format!("lap {label} has no start"))?;
    let end = found.get("end_offset_ms").and_then(Value::as_f64).ok_or_else(|| format!("lap {label} has no end"))?;
    let distance = found
        .get("source_reported_summaries")
        .and_then(Value::as_array)
        .and_then(|summaries| {
            summaries.iter().find(|summary| summary.get("summary_type").and_then(Value::as_str) == Some("distance"))
        })
        .and_then(|summary| summary.get("standard_value"))
        .and_then(Value::as_f64);
    Ok((start as i64, (end - start) / 1000.0, distance))
}

fn workout_start_ms(workout: &StoredRecord) -> i64 {
    workout.data.get("start_at").and_then(Value::as_str).and_then(time::parse_utc_timestamp).unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn run_test(
    connection: &Connection,
    operation: &str,
    record: &StoredRecord,
    params: &mut Params<'_>,
    profile: &Profile,
    max_gap_s: u64,
    evidence: &mut Vec<EvidenceReference>,
) -> Result<std::result::Result<ThresholdOutcome, String>> {
    macro_rules! refuse {
        ($result:expr) => {
            match $result {
                Ok(value) => value,
                Err(error) => return Ok(Err(error.to_string())),
            }
        };
    }
    let _ = max_gap_s;
    if record.record_type != "workout_session" {
        return Ok(Err(format!("{operation} reads a workout_session, not a {}", record.record_type)));
    }
    evidence.push(EvidenceReference { record_id: record.record_id.clone(), revision: record.revision });
    if let Some(reference) = profile_reference(connection)? {
        evidence.push(reference);
    }
    let (sport, machine) = recorded::sport_and_machine(&record.data);
    let (sport, machine) =
        (sport.map_or("", |sport| sport.as_str()), machine.map_or("unknown", |machine| machine.as_str()));
    refuse!(t::check_sport_machine(operation, sport, machine));
    let workout_start = workout_start_ms(record);
    let start_at = record.data.get("start_at").and_then(Value::as_str).unwrap_or_default().to_string();
    let date = profile
        .time_zone
        .as_deref()
        .and_then(|zone| crate::view::calendar::calendar_date_in_zone(&start_at, zone).ok())
        .unwrap_or_else(|| start_at.get(..10).unwrap_or_default().to_string());
    let test_start = match (params.text("lap"), params.text("test_start")) {
        (Some(label), _) => workout_start + refuse!(lap(record, &label)).0,
        (None, Some(text)) => {
            refuse!(time::parse_utc_timestamp(&text).ok_or(format!("test_start {text} is not a UTC timestamp")))
        }
        (None, None) => workout_start,
    };
    params.used.insert("test_start".into(), Value::String(time::format_utc_millis(test_start)));
    let reference = |quantity: &str, value: f64, unit: &str, only_when_asked: bool| ReferenceToSave {
        quantity: quantity.into(),
        value,
        unit: unit.into(),
        sport: Some(sport.to_string()),
        machine: Some(machine.to_string()),
        effective_date: date.clone(),
        basis: "test".into(),
        method: operation.into(),
        evidence: vec![EvidenceReference { record_id: record.record_id.clone(), revision: record.revision }],
        note: None,
        only_when_asked,
    };
    let readings_of = |quantity: RecordingQuantity,
                       evidence: &mut Vec<EvidenceReference>|
     -> Result<std::result::Result<Vec<(i64, f64)>, String>> {
        let recordings = recorded::workout_recordings(connection, &record.record_id, quantity)?;
        let Some(recording) = recordings.first() else {
            return Ok(Err(format!("the test workout has no {} recording", quantity.as_str())));
        };
        evidence.push(recording.reference.clone());
        Ok(Ok(numbers(recording, test_start).into_iter().filter(|(offset, _)| *offset >= 0).collect()))
    };
    let confirm_all_out = vec![
        "The effort was all out from the start, with no pacing, for the full 180 s.".to_string(),
        "Only a warm-up came before it.".into(),
    ];
    let outcome = |result: Value, references: Vec<ReferenceToSave>, confirm: Vec<String>, params: &mut Params<'_>| {
        ThresholdOutcome {
            operation: operation.into(),
            parameters: std::mem::take(&mut params.used),
            period_start: Some(date.clone()),
            period_end: Some(date.clone()),
            result,
            efforts: Vec::new(),
            labels: None,
            confirm_before_saving: confirm,
            references_to_save: references,
        }
    };
    Ok(Ok(match operation {
        t::THREE_MINUTE_ALL_OUT_CYCLING_TEST => {
            let power = refuse!(readings_of(RecordingQuantity::Power, evidence)?);
            let mode = params.text_or("resistance_mode", "free".into());
            let result = refuse!(t::three_minute_all_out_cycling_test(&power, interval_ms(&power), &mode));
            let mut confirm = confirm_all_out;
            confirm.push("The resistance mode of the trainer.".into());
            outcome(
                serialized(&result),
                vec![
                    reference("threshold_power", result.threshold_power, "W", false),
                    reference("work_capacity_above_threshold", result.work_capacity_above_threshold, "kJ", true),
                ],
                confirm,
                params,
            )
        }
        t::THREE_MINUTE_ALL_OUT_ROWING_TEST => {
            let power = refuse!(readings_of(RecordingQuantity::Power, evidence)?);
            let result = refuse!(t::three_minute_all_out_rowing_test(&power, interval_ms(&power)));
            outcome(
                serialized(&result),
                vec![reference("threshold_power", result.threshold_power, "W", false)],
                confirm_all_out,
                params,
            )
        }
        t::THREE_MINUTE_ALL_OUT_RUNNING_TEST => {
            let distance = refuse!(readings_of(RecordingQuantity::Distance, evidence)?);
            let result = refuse!(t::three_minute_all_out_running_test(&distance, interval_ms(&distance)));
            outcome(
                serialized(&result),
                vec![
                    reference("threshold_speed", result.threshold_speed, "m/s", false),
                    reference("distance_capacity_above_threshold", result.distance_above_threshold, "m", true),
                ],
                confirm_all_out,
                params,
            )
        }
        t::THIRTY_MINUTE_RUNNING_TIME_TRIAL => {
            let distance = refuse!(readings_of(RecordingQuantity::Distance, evidence)?);
            let heart_rate = refuse!(readings_of(RecordingQuantity::HeartRate, evidence)?);
            let result = refuse!(t::thirty_minute_running_time_trial(
                &distance,
                interval_ms(&distance),
                &heart_rate,
                interval_ms(&heart_rate)
            ));
            outcome(
                serialized(&result),
                vec![
                    reference("threshold_speed", result.threshold_speed, "m/s", false),
                    reference("threshold_heart_rate", result.threshold_heart_rate, "bpm", false),
                ],
                vec![
                    "The run was solo and maximal for 30 minutes, on flat ground or a treadmill, with no pacer.".into()
                ],
                params,
            )
        }
        _ => {
            // Critical swim speed: two laps of this workout, or the 200 m lap
            // of a second workout named with workout_200.
            let label_400 = refuse!(params.text("lap_400").ok_or("needs --set lap_400=<lap label>"));
            let label_200 = refuse!(params.text("lap_200").ok_or("needs --set lap_200=<lap label>"));
            let second = match params.text("workout_200") {
                Some(id) => {
                    let workout = super::record::stored_record(connection, &id)?;
                    evidence
                        .push(EvidenceReference { record_id: workout.record_id.clone(), revision: workout.revision });
                    workout
                }
                None => record.clone(),
            };
            let swim = |workout: &StoredRecord, label: &str| -> std::result::Result<t::Swim, String> {
                let (start, elapsed, distance) = lap(workout, label)?;
                Ok(t::Swim {
                    distance_m: distance.ok_or(format!("lap {label} has no distance"))?,
                    elapsed_s: elapsed,
                    start_ms: workout_start_ms(workout) + start,
                })
            };
            let result = refuse!(t::critical_swim_speed_400_and_200_m(
                refuse!(swim(record, &label_400)),
                refuse!(swim(&second, &label_200))
            ));
            outcome(
                serialized(&result),
                vec![reference("threshold_speed", result.threshold_speed, "m/s", false)],
                vec!["Both swims were maximal, front crawl, and in the same pool length.".into()],
                params,
            )
        }
    }))
}

fn held_heart_rate(
    connection: &Connection,
    operation: &str,
    end_date: &str,
    params: &mut Params<'_>,
    profile: &Profile,
    evidence: &mut Vec<EvidenceReference>,
) -> Result<std::result::Result<ThresholdOutcome, String>> {
    let sport = params.text("sport");
    let Ok(date) = NaiveDate::parse_from_str(end_date, "%Y-%m-%d") else {
        return Ok(Err(format!("end_date {end_date} is not a date")));
    };
    let (period_start, from_ms, to_ms) = window_bounds(end_date, 366, profile)?;
    if let Some(reference) = profile_reference(connection)? {
        evidence.push(reference);
    }
    let rows: Vec<(String, i64, String, Option<String>)> = connection
        .prepare(
            "SELECT records.record_id, records.current_revision, workout_sessions.start_at, workout_sessions.sport
             FROM workout_sessions JOIN records ON records.record_id = workout_sessions.record_id
             WHERE records.is_deleted = 0 AND workout_sessions.start_at >= ?1 AND workout_sessions.start_at <= ?2
             ORDER BY workout_sessions.start_at, records.record_id",
        )?
        .query_map(rusqlite::params![time::format_utc_millis(from_ms), time::format_utc_millis(to_ms)], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut recordings = Vec::new();
    for (workout_id, revision, start_at, workout_sport) in rows {
        let workout = super::record::stored_record(connection, &workout_id)?;
        evidence.push(EvidenceReference { record_id: workout_id.clone(), revision: revision as u64 });
        let start_ms = time::parse_utc_timestamp(&start_at).unwrap_or_default();
        let local = profile
            .time_zone
            .as_deref()
            .and_then(|zone| crate::view::calendar::calendar_date_in_zone(&start_at, zone).ok())
            .unwrap_or_else(|| start_at[..10].to_string());
        let workout_date = NaiveDate::parse_from_str(&local, "%Y-%m-%d").unwrap_or(date);
        let steps: Vec<(i64, f64)> = recorded::workout_recordings(connection, &workout_id, RecordingQuantity::Cadence)?
            .iter()
            .filter(|recording| recording.data.unit == "steps/min")
            .inspect(|recording| evidence.push(recording.reference.clone()))
            .flat_map(|recording| numbers(recording, start_ms))
            .collect();
        let heart = recorded::workout_recordings(connection, &workout_id, RecordingQuantity::HeartRate)?;
        let sport_text = workout_sport.unwrap_or_else(|| "other".into());
        if heart.is_empty() {
            let samples =
                super::methods::sorted_samples(workout.data.get("heart_rate_samples").unwrap_or(&Value::Null));
            if !samples.is_empty() {
                recordings.push(t::HeartRateRecording {
                    workout: workout_id.clone(),
                    recording: workout_id.clone(),
                    workout_start_ms: start_ms,
                    workout_date,
                    sport: sport_text.clone(),
                    heart_rate: samples,
                    step_rate: steps.clone(),
                });
            }
        }
        for recording in &heart {
            evidence.push(recording.reference.clone());
            recordings.push(t::HeartRateRecording {
                workout: workout_id.clone(),
                recording: recording.reference.record_id.clone(),
                workout_start_ms: start_ms,
                workout_date,
                sport: sport_text.clone(),
                heart_rate: numbers(recording, start_ms),
                step_rate: steps.clone(),
            });
        }
    }
    let result = t::highest_heart_rate_held_5_s(date, sport.as_deref(), &recordings);
    let references = match (&result.maximum_heart_rate_bpm, &result.found_in) {
        (Some(value), Some(found)) => {
            let revision =
                evidence.iter().find(|reference| reference.record_id == found.workout).map_or(1, |r| r.revision);
            vec![ReferenceToSave {
                quantity: "maximum_heart_rate".into(),
                value: *value,
                unit: "bpm".into(),
                sport: sport.clone(),
                machine: None,
                effective_date: end_date.to_string(),
                basis: "recorded".into(),
                method: operation.into(),
                evidence: vec![EvidenceReference { record_id: found.workout.clone(), revision }],
                note: Some("The highest heart rate held for 5 seconds in the past year; a lower bound.".into()),
                only_when_asked: false,
            }]
        }
        _ => Vec::new(),
    };
    let _ = period_start;
    Ok(Ok(ThresholdOutcome {
        operation: operation.into(),
        parameters: std::mem::take(&mut params.used),
        period_start: Some(result.period_start.format("%Y-%m-%d").to_string()),
        period_end: Some(end_date.to_string()),
        result: serialized(&result),
        efforts: Vec::new(),
        labels: None,
        confirm_before_saving: vec![
            "The athlete agrees to save a recorded peak, which is usually below the true maximum.".into(),
        ],
        references_to_save: references,
    }))
}
