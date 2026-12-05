//! Polar AccessLink (D357, D360; #73).
//!
//! The pages come from `athleticstandard_connect::fetch`. Each kind becomes
//! these records:
//!
//! - `exercises`: each exercise as a workout with its sport, machine, and
//!   Polar's label, its totals, and its readings as device recordings: heart
//!   rate, speed, cadence, altitude, power, temperature, and distance. Polar
//!   writes local time with a separate offset in minutes, so the offset is
//!   subtracted to reach UTC. The route, requested with `route=true`, is a
//!   position recording written by the shared route writer, and its splits
//!   and climb join the workout (D348, D350; #73).
//! - `sleep`: each night as a sleep session keyed `sleep-<date>`, because
//!   Polar gives nights no ID; the sleep score and sleep charge as provider
//!   scores. Sleep Polar could not stage is still sleep. A stage Polar did
//!   not report stays out.
//! - `nightly_recharge`: the night's HRV as `hrv_rmssd`, because Polar
//!   documents it as RMSSD (D22), breathing as `respiratory_rate`, and
//!   Polar's recharge scores as provider scores.
//! - `activity` and `cardio_load`: daily totals as provider summaries.
//! - `physical_info`: the maximum heart rate and the aerobic and anaerobic
//!   thresholds as device settings (D303, D321, D323 rule 11); VO2max as a
//!   measurement; weight and height the athlete typed in under the manual
//!   source.

use athleticstandard_connect::providers::POLAR;
use athleticstandard_connect::Page;

use crate::error::{Error, Result};
use crate::json::Value;
use crate::model::*;

use super::candidate::{source_reported_summaries, Aggregate, SourceInput};
use super::connector::{
    self, check_page, iso_duration_seconds, number, number_at, reading, stage_minutes, text, At, Writer,
};
use super::provider::{CandidateSink, Route, RouteReader};
use super::route_recording::{add_summary_to_data, PlannedRoute, RouteKey, RoutePoint};

/// One page of Polar data.
pub struct PolarApiReader {
    pub page: Page,
}

impl RouteReader for PolarApiReader {
    fn route(&self) -> Route {
        connector::route(&POLAR, self.page.kind)
    }

    fn read(&self, sink: &mut CandidateSink<'_>) -> Result<()> {
        check_page(&self.page, &POLAR)?;
        let mut writer = Writer::new(sink, &POLAR);
        for note in &self.page.notes {
            writer.leave_out(note.clone());
        }
        for item in &self.page.items {
            match self.page.kind {
                "exercises" => exercise(&mut writer, item)?,
                "sleep" => sleep(&mut writer, item)?,
                "nightly_recharge" => recharge(&mut writer, item)?,
                "activity" => activity(&mut writer, item)?,
                "cardio_load" => cardio_load(&mut writer, item)?,
                "physical_info" => physical_info(&mut writer, item)?,
                other => return Err(Error::other(format!("Polar has no data kind {other}"))),
            }
        }
        Ok(())
    }
}

/// Polar's sample types: the quantity, the unit stored, the scale from
/// Polar's unit, Polar's unit, and how each reading is read.
fn sample_kind(code: &str, running: bool) -> Option<(RecordingQuantity, &'static str, f64, &'static str, ReadingKind)> {
    Some(match code {
        "0" => (RecordingQuantity::HeartRate, "bpm", 1.0, "bpm", ReadingKind::Instant),
        "1" => (RecordingQuantity::Speed, "m/s", 1.0 / 3.6, "km/h", ReadingKind::Instant),
        "2" if !running => (RecordingQuantity::Cadence, "rpm", 1.0, "rpm", ReadingKind::Instant),
        "3" => (RecordingQuantity::Altitude, "m", 1.0, "m", ReadingKind::Instant),
        "4" => (RecordingQuantity::Power, "W", 1.0, "W", ReadingKind::Instant),
        "8" => (RecordingQuantity::Cadence, "steps/min", 1.0, "steps/min", ReadingKind::Instant),
        "9" => (RecordingQuantity::Temperature, "°C", 1.0, "°C", ReadingKind::Instant),
        "10" => (RecordingQuantity::Distance, "m", 1.0, "m", ReadingKind::Counter),
        _ => return None,
    })
}

/// Fields of an exercise read into the workout or its recordings.
const EXERCISE_MAPPED: &[&str] = &[
    "id",
    "sport",
    "detailed_sport_info",
    "start_time",
    "start_time_utc_offset",
    "duration",
    "calories",
    "distance",
    "heart_rate",
    "training_load",
    "samples",
    "route",
    "device",
];

fn exercise(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(id) = connector::id(item, "id") else {
        writer.leave_out("exercises: an exercise without an id was left out");
        return Ok(());
    };
    let offset = number(item, "start_time_utc_offset").map(|minutes| minutes.round() as i64);
    let start =
        text(item, "start_time").zip(offset).and_then(|(local, offset)| At::local_with_offset_minutes(local, offset));
    let Some(start) = start else {
        writer.leave_out(format!("exercise {id}: it has no start time with an offset, so it was left out"));
        return Ok(());
    };
    let seconds = text(item, "duration").and_then(iso_duration_seconds).unwrap_or(0.0).max(0.0);
    let end = At::computed(start.millis() + (seconds * 1000.0).round() as i64)
        .ok_or_else(|| Error::other("exercise end is out of range"))?;
    let key = format!("exercise:{id}");
    let source = writer.source(text(item, "device"))?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let label = text(item, "detailed_sport_info").or_else(|| text(item, "sport")).map(str::to_string);
    if let Some(label) = &label {
        data.insert("activity_type".into(), Value::String(label.clone()));
    }
    let mut aggregates = Vec::new();
    for (value, name, unit) in [
        (number(item, "distance"), "distance_m", "m"),
        (number(item, "calories"), "energy_kcal", "kcal"),
        (number_at(item, "/heart_rate/average"), "avg_hr_bpm", "bpm"),
        (number_at(item, "/heart_rate/maximum"), "max_hr_bpm", "bpm"),
    ] {
        if let Some(value) = value.filter(|value| *value > 0.0) {
            aggregates.push(Aggregate { name: name.into(), value, input: Some(SourceInput::written(value, unit)) });
        }
    }
    let mut totals = crate::json::to_value(&source_reported_summaries(&aggregates));
    if let (Some(load), Value::Array(entries)) = (number(item, "training_load").filter(|load| *load > 0.0), &mut totals)
    {
        entries.push(connector::total("training_load", load, "load", Some(SourceInput::without_unit(load))));
        writer.sink.understood("training_load");
    }
    data.insert("source_reported_summaries".into(), totals);
    if let Some(fields) = connector::supplied(writer.sink, item, EXERCISE_MAPPED) {
        data.insert("supplied_fields".into(), fields);
    }
    let labels = label.as_deref().and_then(super::labels::polar);
    // The route is planned first, so its splits and climb join the workout
    // (D350). Polar sends the route only when asked with `route=true` (#73).
    let route = route_points(writer, &id, &start, offset.unwrap_or(0), item);
    let planned =
        (!route.is_empty()).then(|| PlannedRoute::new(route, &source, &writer.received_at(), ValueBasis::Provider));
    if let Some(summary) = planned.as_ref().and_then(PlannedRoute::summary) {
        add_summary_to_data(&mut data, &summary);
    }
    let workout_id = writer.workout(data, &key, labels)?;
    let running = matches!(labels, Some((Sport::Running | Sport::Walking, _)));
    for sample in item.get("samples").and_then(Value::as_array).into_iter().flatten() {
        let code = connector::id(sample, "sample-type").unwrap_or_default();
        let Some((quantity, unit, scale, _, kind)) = sample_kind(&code, running) else {
            writer.leave_out(format!("exercise {id}: Polar sample type {code} has no recording in the format"));
            continue;
        };
        let rate = number(sample, "recording-rate").filter(|rate| *rate > 0.0).unwrap_or(1.0);
        let readings: Vec<Reading> = text(sample, "data")
            .unwrap_or_default()
            .split(',')
            .enumerate()
            .filter_map(|(index, value)| {
                let value: f64 = value.trim().parse().ok().filter(|value: &f64| value.is_finite())?;
                Some(reading((index as f64 * rate * 1000.0).round() as i64, connector::round(value * scale, 4)))
            })
            .collect();
        writer.recording(&source, (&key, &workout_id), quantity, unit, kind, &start, readings)?;
    }
    if let Some(planned) = planned {
        writer.sink.understood("route");
        planned.add(writer.sink, &workout_id, RouteKey::Keyed(&key), &format!("exercise {id}"))?;
    }
    Ok(())
}

/// The points of an exercise's route. A point's `time` is Polar's local
/// time, placed with the exercise's offset as its start is; a time with its
/// own offset, or a duration from the start such as `PT5S`, is read as
/// written. A point without a position or a time is left out and counted.
/// Satellites and fix are not recording quantities, so they are counted as
/// left out too.
fn route_points(
    writer: &mut Writer<'_, '_>,
    id: &str,
    start: &At,
    offset_minutes: i64,
    item: &Value,
) -> Vec<RoutePoint> {
    let mut points = Vec::new();
    let mut unplaced = 0;
    for point in item.get("route").and_then(Value::as_array).into_iter().flatten() {
        let (Some(latitude), Some(longitude)) = (number(point, "latitude"), number(point, "longitude")) else {
            unplaced += 1;
            continue;
        };
        let written = text(point, "time");
        let at = written.and_then(|time| {
            if time.starts_with('P') {
                let seconds = iso_duration_seconds(time)?;
                At::computed(start.millis() + (seconds * 1000.0).round() as i64)
            } else {
                At::text(time).or_else(|| At::local_with_offset_minutes(time, offset_minutes))
            }
        });
        let Some(at) = at else {
            unplaced += 1;
            continue;
        };
        let mut route_point = RoutePoint::new(at.millis(), latitude, longitude);
        route_point.input_timestamp = Some(at.receipt);
        route_point.left_out = ["satellites", "fix"]
            .iter()
            .filter(|name| point.get(**name).is_some())
            .map(|name| name.to_string())
            .collect();
        points.push(route_point);
    }
    if unplaced > 0 {
        writer.leave_out(format!("exercise {id}: {unplaced} route points had no position or time"));
    }
    points
}

fn sleep(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "date").map(str::to_string) else {
        writer.leave_out("sleep: a night without a date was left out");
        return Ok(());
    };
    let (Some(start), Some(end)) =
        (text(item, "sleep_start_time").and_then(At::text), text(item, "sleep_end_time").and_then(At::text))
    else {
        writer.leave_out(format!("sleep {date}: the night has no start and end with an offset, so it was left out"));
        return Ok(());
    };
    if end.millis() <= start.millis() {
        return Ok(());
    }
    let id = format!("sleep-{date}");
    let source = writer.source(text(item, "device_id"))?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let light = number(item, "light_sleep");
    let deep = number(item, "deep_sleep");
    let rem = number(item, "rem_sleep");
    let unstaged = number(item, "unrecognized_sleep_stage");
    let stages = [light, deep, rem, unstaged];
    if stages.iter().any(Option::is_some) {
        let asleep: f64 = stages.iter().flatten().sum();
        data.insert("asleep_seconds".into(), serde_json::json!(asleep));
    }
    data.insert("in_bed_seconds".into(), serde_json::json!((end.millis() - start.millis()) as f64 / 1000.0));
    if let Some(stages) = stage_minutes(&[
        ("light", light),
        ("deep", deep),
        ("rem", rem),
        ("awake", number(item, "total_interruption_duration")),
    ]) {
        data.insert("stage_minutes".into(), stages);
    }
    let mapped = [
        "date",
        "sleep_start_time",
        "sleep_end_time",
        "device_id",
        "light_sleep",
        "deep_sleep",
        "rem_sleep",
        "unrecognized_sleep_stage",
        "total_interruption_duration",
        "sleep_score",
        "sleep_charge",
        "hypnogram",
        "heart_rate_samples",
    ];
    if let Some(fields) = connector::supplied(writer.sink, item, &mapped) {
        data.insert("supplied_fields".into(), fields);
    }
    writer.sleep(data, &id)?;
    if let Some(score) = number(item, "sleep_score") {
        writer.score(&source, &format!("{id}:sleep_score"), "sleep_score", score, "1-100", &end)?;
    }
    if let Some(charge) = number(item, "sleep_charge") {
        writer.score(&source, &format!("{id}:sleep_charge"), "sleep_charge", charge, "1-5", &end)?;
    }
    if item.get("hypnogram").is_some_and(|value| !value.is_null()) {
        writer.leave_out(format!("sleep {date}: the stage-by-stage timeline was not stored"));
    }
    Ok(())
}

fn recharge(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "date").map(str::to_string) else {
        return Ok(());
    };
    let Some(at) = At::day(&date) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    let key = |name: &str| format!("nightly_recharge:{date}:{name}");
    if let Some(hrv) = number(item, "heart_rate_variability_avg") {
        let input = Some(SourceInput::written(hrv, "ms"));
        writer.point(&source, &key("hrv_rmssd"), PointMeasurementType::HrvRmssd, hrv, input, &at, None)?;
    }
    if let Some(breathing) = number(item, "breathing_rate_avg") {
        let input = Some(SourceInput::written(breathing, "brpm"));
        writer.point(
            &source,
            &key("respiratory_rate"),
            PointMeasurementType::RespiratoryRate,
            breathing,
            input,
            &at,
            None,
        )?;
    }
    if let Some(heart) = number(item, "heart_rate_avg").filter(|value| *value > 0.0) {
        let input = Some(SourceInput::written(heart, "bpm"));
        writer.summary(
            &source,
            &key("sleep_average_heart_rate"),
            "sleep_average_heart_rate",
            heart,
            "bpm",
            input,
            &at,
        )?;
    }
    if let Some(interval) = number(item, "beat_to_beat_avg").filter(|value| *value > 0.0) {
        let input = Some(SourceInput::written(interval, "ms"));
        writer.summary(&source, &key("beat_to_beat_average"), "beat_to_beat_average", interval, "ms", input, &at)?;
    }
    if let Some(status) = number(item, "nightly_recharge_status") {
        writer.score(&source, &key("nightly_recharge_status"), "nightly_recharge_status", status, "1-6", &at)?;
    }
    if let Some(charge) = number(item, "ans_charge") {
        writer.score(&source, &key("ans_charge"), "ans_charge", charge, "-10-10", &at)?;
    }
    if item.get("hrv_samples").is_some_and(|value| !value.is_null()) {
        writer
            .leave_out(format!("nightly_recharge {date}: the five-minute HRV and breathing readings were not stored"));
    }
    Ok(())
}

fn activity(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "start_time").and_then(|start| start.get(..10)).map(str::to_string) else {
        return Ok(());
    };
    let Some(at) = At::day(&date) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    let active = text(item, "active_duration").and_then(iso_duration_seconds);
    for (value, name, unit, written) in [
        (number(item, "steps"), "steps", "count", "count"),
        (number(item, "calories"), "total_calories", "kcal", "kcal"),
        (number(item, "active_calories"), "active_calories", "kcal", "kcal"),
        (number(item, "distance_from_steps"), "distance_from_steps", "m", "m"),
        (active, "active_seconds", "s", "s"),
    ] {
        let Some(value) = value.filter(|value| *value >= 0.0) else {
            continue;
        };
        let input = Some(SourceInput::written(value, written));
        writer.summary(&source, &format!("activity:{date}:{name}"), name, value, unit, input, &at)?;
    }
    Ok(())
}

fn cardio_load(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "date").map(str::to_string) else {
        return Ok(());
    };
    if text(item, "cardio_load_status") == Some("LOAD_STATUS_NOT_AVAILABLE") {
        return Ok(());
    }
    let Some(at) = At::day(&date) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    for (field, name) in [
        ("cardio_load", "cardio_load"),
        ("strain", "cardio_load_strain"),
        ("tolerance", "cardio_load_tolerance"),
        ("cardio_load_ratio", "cardio_load_ratio"),
    ] {
        let Some(value) = number(item, field) else {
            continue;
        };
        let input = Some(SourceInput::without_unit(value));
        writer.summary(&source, &format!("cardio_load:{date}:{name}"), name, value, "load", input, &at)?;
    }
    Ok(())
}

fn physical_info(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let changed = text(item, "modified").or_else(|| text(item, "created"));
    let at = changed
        .and_then(|text| At::text(text).or_else(|| text.get(..10).and_then(At::day)))
        .or_else(|| At::day(&writer.received_at()));
    let Some(at) = at else {
        return Ok(());
    };
    let day = at.utc[..10].to_string();
    if let Some(maximum) = connector::first_number(item, &["maximum_heart_rate", "maximum-heart-rate"]) {
        let note = "Polar's physical settings: maximum heart rate.";
        let key = format!("physical_info:{day}:setting:maximum_heart_rate");
        writer.setting(&key, IntensityQuantity::MaximumHeartRate, maximum, &at, note)?;
    }
    // Polar's anaerobic threshold is `threshold_heart_rate` and its aerobic
    // threshold `aerobic_threshold_heart_rate` (D323 rule 11). A threshold is
    // kept for a sport and machine, and these settings name none, so they are
    // left out, as the FIT reader leaves out a threshold in a file with no
    // sport.
    for (fields, quantity) in [
        (&["anaerobic_threshold", "anaerobic-threshold"][..], "threshold heart rate"),
        (&["aerobic_threshold", "aerobic-threshold"][..], "aerobic threshold heart rate"),
    ] {
        if connector::first_number(item, fields).is_some() {
            writer.leave_out(format!(
                "physical_info: the {quantity} setting was not saved, because Polar's physical settings name no sport"
            ));
        }
    }
    let source = writer.source(None)?;
    if let Some(vo2) = number(item, "vo2_max") {
        let input = Some(SourceInput::written(vo2, "ml/kg/min"));
        writer.point(
            &source,
            &format!("physical_info:{day}:vo2_max"),
            PointMeasurementType::Vo2Max,
            vo2,
            input,
            &at,
            None,
        )?;
    }
    if let Some(weight) = number(item, "weight") {
        let measured =
            text(item, "weight_source").is_some_and(|source| source.to_ascii_uppercase().contains("MEASURE"));
        let key = format!("physical_info:{day}:body_weight");
        if measured {
            let input = Some(SourceInput::written(weight, "kg"));
            writer.point(&source, &key, PointMeasurementType::BodyWeight, weight, input, &at, None)?;
        } else {
            writer.entered(&key, PointMeasurementType::BodyWeight, weight, SourceInput::written(weight, "kg"), &at)?;
        }
    }
    if let Some(height) = number(item, "height") {
        writer.entered(
            &format!("physical_info:{day}:height"),
            PointMeasurementType::Height,
            height,
            SourceInput::written(height, "cm"),
            &at,
        )?;
    }
    if number(item, "resting_heart_rate").is_some() {
        writer.leave_out(
            "physical_info: the resting heart rate setting was not stored, because a setting is not a measurement",
        );
    }
    Ok(())
}
