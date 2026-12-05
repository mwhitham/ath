//! Garmin's Personal API in full (D353, D357, D360; #73).
//!
//! The pages come from `athleticstandard_connect::fetch`. Each kind becomes
//! these records:
//!
//! - `daily`: the day's totals as provider summaries: steps, distance,
//!   energy, floors, resting, lowest, and highest heart rate, stress,
//!   Body Battery charged and drained, intensity minutes, SpO2, and
//!   breathing. Each is placed at the start of Garmin's day.
//! - `sleep`: the night as a sleep session with its stages, and the sleep
//!   score as a provider score. Each nap is its own sleep session, keyed
//!   `nap-<start>` because Garmin gives naps no ID. A stage Garmin did not
//!   report stays out; it is not zero.
//! - `stress`: the day's highest and lowest Body Battery values from its
//!   readings. The highest value of the day is kept, as Open Wearables found
//!   that earlier figures can be lower.
//! - `hrv`: the overnight HRV summary as provider summaries under Garmin's
//!   own names. Garmin does not document which statistic it is, so it is not
//!   stored as RMSSD or SDNN (D22, D357).
//! - `activities`: each activity as a workout with its sport, machine, and
//!   Garmin's label. Its FIT file is read by the FIT reader, so the route,
//!   readings, laps, and device settings arrive (#73, D360).
//!
//! Garmin's GMT fields are UTC and are read as UTC on every computer.

use std::io::Read;

use athleticstandard_connect::providers::GARMIN;
use athleticstandard_connect::Page;

use crate::error::{Error, Result};
use crate::json::{Map, Value};
use crate::model::*;

use super::candidate::{source_reported_summaries, Aggregate, SourceInput};
use super::connector::{self, check_page, number, number_at, stage_minutes, text, total, when, At, Writer};
use super::fit::read_activity;
use super::fit_workout::{add_fit_children, add_fit_fields, plan_for_workout, FitFile};
use super::provider::{CandidateSink, Route, RouteReader};

/// One page of Garmin data.
pub struct GarminApiReader {
    pub page: Page,
}

impl RouteReader for GarminApiReader {
    fn route(&self) -> Route {
        connector::route(&GARMIN, self.page.kind)
    }

    fn read(&self, sink: &mut CandidateSink<'_>) -> Result<()> {
        check_page(&self.page, &GARMIN)?;
        let mut writer = Writer::new(sink, &GARMIN);
        for note in &self.page.notes {
            writer.leave_out(note.clone());
        }
        for item in &self.page.items {
            match self.page.kind {
                "daily" => daily(&mut writer, item)?,
                "sleep" => sleep(&mut writer, item)?,
                "stress" => stress(&mut writer, item)?,
                "hrv" => hrv(&mut writer, item)?,
                "activities" => activity(&mut writer, item, &self.page)?,
                other => return Err(Error::other(format!("Garmin has no data kind {other}"))),
            }
        }
        Ok(())
    }
}

/// Daily fields, their summary names, units, and how a value is scaled.
const DAILY: &[(&str, &str, &str, f64, &str)] = &[
    ("totalSteps", "steps", "count", 1.0, "count"),
    ("totalDistanceMeters", "distance", "m", 1.0, "m"),
    ("activeKilocalories", "active_calories", "kcal", 1.0, "kcal"),
    ("totalKilocalories", "total_calories", "kcal", 1.0, "kcal"),
    ("bmrKilocalories", "basal_energy_burned", "kcal", 1.0, "kcal"),
    ("floorsAscended", "floors_climbed", "count", 1.0, "floors"),
    ("restingHeartRate", "resting_heart_rate", "bpm", 1.0, "bpm"),
    ("minHeartRate", "min_heart_rate", "bpm", 1.0, "bpm"),
    ("maxHeartRate", "max_heart_rate", "bpm", 1.0, "bpm"),
    ("averageStressLevel", "average_stress_level", "0-100", 1.0, "level"),
    ("maxStressLevel", "max_stress_level", "0-100", 1.0, "level"),
    ("bodyBatteryChargedValue", "body_battery_charged", "0-100", 1.0, "level"),
    ("bodyBatteryDrainedValue", "body_battery_drained", "0-100", 1.0, "level"),
    ("moderateIntensityMinutes", "moderate_intensity_seconds", "s", 60.0, "min"),
    ("vigorousIntensityMinutes", "vigorous_intensity_seconds", "s", 60.0, "min"),
    ("averageSpo2", "average_spo2", "%", 1.0, "%"),
    ("avgWakingRespirationValue", "average_respiration", "brpm", 1.0, "brpm"),
];

/// The start of Garmin's day: its GMT start time, else the calendar date.
fn day_start(item: &Value, gmt_field: &str) -> Option<At> {
    text(item, gmt_field).and_then(At::utc_without_zone).or_else(|| text(item, "calendarDate").and_then(At::day))
}

fn daily(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "calendarDate").map(str::to_string) else {
        writer.leave_out("daily: a summary without a calendarDate was left out");
        return Ok(());
    };
    let Some(at) = day_start(item, "wellnessStartTimeGmt") else {
        writer.leave_out(format!("daily {date}: the day could not be placed in time"));
        return Ok(());
    };
    let source = writer.source(None)?;
    for (field, name, unit, scale, written) in DAILY {
        // Garmin writes -1 and similar when it had too little data.
        let Some(value) = number(item, field).filter(|value| *value >= 0.0) else {
            continue;
        };
        let input = Some(SourceInput::written(value, *written));
        writer.summary(&source, &format!("daily:{date}:{name}"), name, value * scale, unit, input, &at)?;
    }
    Ok(())
}

fn sleep(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let night = item.get("dailySleepDTO").unwrap_or(item);
    if let (Some(start), Some(end)) = (when(night, "sleepStartTimestampGMT"), when(night, "sleepEndTimestampGMT")) {
        if end.millis() > start.millis() {
            let date = text(night, "calendarDate").unwrap_or_default().to_string();
            let id = connector::id(night, "id").unwrap_or_else(|| format!("sleep-{date}"));
            let key = format!("sleep:{id}");
            let source = writer.source(None)?;
            let mut data = writer.session_base(&source, &start, &end);
            data.insert("provider_record_id".into(), Value::String(id.clone()));
            if let Some(asleep) = number(night, "sleepTimeSeconds") {
                data.insert("asleep_seconds".into(), serde_json::json!(asleep));
            }
            if let Some(count) = number(night, "awakeCount").filter(|count| *count >= 0.0) {
                data.insert("interruptions".into(), serde_json::json!(count.round() as u64));
            }
            let stages = stage_minutes(&[
                ("deep", number(night, "deepSleepSeconds")),
                ("light", number(night, "lightSleepSeconds")),
                ("rem", number(night, "remSleepSeconds")),
                ("awake", number(night, "awakeSleepSeconds")),
            ]);
            if let Some(stages) = stages {
                data.insert("stage_minutes".into(), stages);
            }
            if let Some(breathing) = number(night, "averageRespirationValue").filter(|value| *value > 0.0) {
                let entry = total("respiratory_rate", breathing, "brpm", Some(SourceInput::written(breathing, "brpm")));
                data.insert("source_reported_summaries".into(), Value::Array(vec![entry]));
                writer.sink.understood("respiratory_rate");
            }
            let mapped = [
                "id",
                "calendarDate",
                "sleepStartTimestampGMT",
                "sleepEndTimestampGMT",
                "sleepTimeSeconds",
                "awakeCount",
                "deepSleepSeconds",
                "lightSleepSeconds",
                "remSleepSeconds",
                "awakeSleepSeconds",
                "averageRespirationValue",
                "sleepScores",
            ];
            if let Some(fields) = connector::supplied(writer.sink, night, &mapped) {
                data.insert("supplied_fields".into(), fields);
            }
            writer.sleep(data, &key)?;
            if let Some(score) = number_at(night, "/sleepScores/overall/value") {
                writer.score(&source, &format!("{key}:sleep_score"), "sleep_score", score, "0-100", &end)?;
            }
        }
    }
    for nap in item.get("dailyNapDTOS").and_then(Value::as_array).into_iter().flatten() {
        let (Some(start), Some(end)) = (when(nap, "napStartTimestampGMT"), when(nap, "napEndTimestampGMT")) else {
            writer.leave_out("sleep: a nap without a start and an end was left out");
            continue;
        };
        if end.millis() <= start.millis() {
            continue;
        }
        let id = format!("nap-{}", start.utc);
        let source = writer.source(None)?;
        let mut data = writer.session_base(&source, &start, &end);
        data.insert("provider_record_id".into(), Value::String(id.clone()));
        if let Some(seconds) = number(nap, "napTimeSec") {
            data.insert("asleep_seconds".into(), serde_json::json!(seconds));
        }
        let mut fields = Map::new();
        fields.insert("nap".into(), Value::Bool(true));
        if let Some(Value::Object(rest)) =
            connector::supplied(writer.sink, nap, &["napStartTimestampGMT", "napEndTimestampGMT", "napTimeSec"])
        {
            fields.extend(rest);
        }
        data.insert("supplied_fields".into(), Value::Object(fields));
        writer.sleep(data, &id)?;
    }
    Ok(())
}

/// The day's Body Battery levels: the third entry of each reading.
fn body_battery_levels(item: &Value) -> Vec<f64> {
    item.get("bodyBatteryValuesArray")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|reading| reading.as_array())
        .filter_map(|reading| reading.iter().skip(1).find_map(Value::as_f64))
        .filter(|level| *level >= 0.0)
        .collect()
}

fn stress(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "calendarDate").map(str::to_string) else {
        return Ok(());
    };
    let Some(at) = day_start(item, "startTimestampGMT") else {
        return Ok(());
    };
    let levels = body_battery_levels(item);
    let source = writer.source(None)?;
    if let Some(highest) = levels.iter().copied().reduce(f64::max) {
        let input = Some(SourceInput::written(highest, "level"));
        writer.summary(
            &source,
            &format!("stress:{date}:body_battery_highest"),
            "body_battery_highest",
            highest,
            "0-100",
            input,
            &at,
        )?;
    }
    if let Some(lowest) = levels.iter().copied().reduce(f64::min) {
        let input = Some(SourceInput::written(lowest, "level"));
        writer.summary(
            &source,
            &format!("stress:{date}:body_battery_lowest"),
            "body_battery_lowest",
            lowest,
            "0-100",
            input,
            &at,
        )?;
    }
    if item.get("stressValuesArray").and_then(Value::as_array).is_some_and(|values| !values.is_empty()) {
        writer.sink.preserved("stressValuesArray");
    }
    Ok(())
}

fn hrv(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let summary = item.get("hrvSummary").unwrap_or(item);
    let date = text(summary, "calendarDate").or_else(|| text(item, "requestedDate")).map(str::to_string);
    let Some(date) = date else {
        return Ok(());
    };
    let Some(at) = At::day(&date) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    for (fields, name) in [
        (&["lastNightAvg", "LastNightAvg"][..], "last_night_hrv_average"),
        (&["weeklyAvg"][..], "hrv_weekly_average"),
        (&["lastNight5MinHigh"][..], "hrv_last_night_5_minute_high"),
    ] {
        let Some(value) = connector::first_number(summary, fields).filter(|value| *value > 0.0) else {
            continue;
        };
        let input = Some(SourceInput::written(value, "ms"));
        writer.summary(&source, &format!("hrv:{date}:{name}"), name, value, "ms", input, &at)?;
    }
    if item.get("hrvReadings").and_then(Value::as_array).is_some_and(|readings| !readings.is_empty()) {
        writer.leave_out(format!(
            "hrv {date}: the night's single readings were not stored, because Garmin does not say which statistic they are"
        ));
    }
    Ok(())
}

/// Activity fields read into the workout. Every other field stays in
/// `supplied_fields`.
const ACTIVITY_MAPPED: &[&str] = &[
    "activityId",
    "activityName",
    "description",
    "activityType",
    "startTimeGMT",
    "beginTimestamp",
    "duration",
    "elapsedDuration",
    "distance",
    "calories",
    "averageHR",
    "maxHR",
    "elevationGain",
    "elevationLoss",
    "averageSpeed",
    "maxSpeed",
    "avgPower",
    "maxPower",
];

fn activity(writer: &mut Writer<'_, '_>, item: &Value, page: &Page) -> Result<()> {
    let Some(id) = connector::id(item, "activityId") else {
        writer.leave_out("activities: an activity without an activityId was left out");
        return Ok(());
    };
    let start = number(item, "beginTimestamp")
        .and_then(|millis| At::epoch_millis(millis.round() as i64, None, &format!("{millis}")))
        .or_else(|| text(item, "startTimeGMT").and_then(At::utc_without_zone));
    let Some(start) = start else {
        writer.leave_out(format!("activity {id}: it has no start time, so it was left out"));
        return Ok(());
    };
    let seconds = connector::first_number(item, &["elapsedDuration", "duration"]).unwrap_or(0.0).max(0.0);
    let end_millis = start.millis() + (seconds * 1000.0).round() as i64;
    let end = At::computed(end_millis).ok_or_else(|| Error::other("activity end is out of range"))?;
    let key = format!("activity:{id}");
    let source = writer.source(None)?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    if let Some(name) = text(item, "activityName") {
        data.insert("name".into(), Value::String(name.into()));
    }
    if let Some(description) = text(item, "description") {
        data.insert("description".into(), Value::String(description.into()));
    }
    let type_key = item
        .get("activityType")
        .and_then(|kind| kind.get("typeKey").or(Some(kind)))
        .and_then(Value::as_str)
        .map(str::to_string);
    if let Some(type_key) = &type_key {
        data.insert("activity_type".into(), Value::String(type_key.clone()));
    }
    let mut aggregates = Vec::new();
    for (field, name, unit) in [
        ("distance", "distance_m", "m"),
        ("calories", "energy_kcal", "kcal"),
        ("averageHR", "avg_hr_bpm", "bpm"),
        ("maxHR", "max_hr_bpm", "bpm"),
        ("elevationGain", "elevation_gain_m", "m"),
        ("elevationLoss", "elevation_loss_m", "m"),
        ("averageSpeed", "average_speed_mps", "m/s"),
        ("maxSpeed", "max_speed_mps", "m/s"),
        ("avgPower", "average_power_w", "W"),
        ("maxPower", "max_power_w", "W"),
    ] {
        if let Some(value) = number(item, field).filter(|value| *value > 0.0) {
            aggregates.push(Aggregate { name: name.into(), value, input: Some(SourceInput::written(value, unit)) });
            writer.sink.understood(field);
        }
    }
    data.insert("source_reported_summaries".into(), crate::json::to_value(&source_reported_summaries(&aggregates)));
    if let Some(fields) = connector::supplied(writer.sink, item, ACTIVITY_MAPPED) {
        data.insert("supplied_fields".into(), fields);
    }
    let labels = type_key.as_deref().and_then(super::labels::garmin);
    let fit = page.file(&id).map(|bytes| fit_from_download(bytes, &id));
    let fit = match fit {
        Some(Ok((name, bytes))) => match read_activity(&bytes) {
            Ok(parsed) if plan_for_workout(&parsed).is_some() => Some((name, bytes, parsed)),
            Ok(_) => {
                writer.leave_out(format!("activity {id}: its FIT file had no record points"));
                None
            }
            Err(error) => {
                writer.leave_out(format!("activity {id}: its FIT file could not be read: {error}"));
                None
            }
        },
        Some(Err(message)) => {
            writer.leave_out(format!("activity {id}: {message}"));
            None
        }
        None => None,
    };
    let planned = fit.as_ref().and_then(|(name, bytes, parsed)| {
        let file = FitFile { name, bytes, in_zip: true, key: &key };
        let plan = plan_for_workout(parsed)?;
        // The device's own sport, machine, and totals win over the list's.
        add_fit_fields(&mut data, &file, parsed, plan.span, plan.session, plan.labels, 0);
        Some(plan)
    });
    let labels = planned.as_ref().and_then(|plan| plan.labels).or(labels);
    let workout_id = if planned.is_some() {
        writer.sink.begin_group(key.clone());
        if data.contains_key("activity_type") {
            if let Some(Value::Object(basis)) = data.get_mut("field_basis") {
                basis.insert("activity_type".into(), Value::String("provider_label".into()));
            }
        }
        if !data.contains_key("sport") {
            super::labels::fill(&mut data, labels);
        }
        writer.sink.add_with_id(super::shared::keyed_candidate(RecordType::WorkoutSession, data, &key)?)?
    } else {
        writer.workout(data, &key, labels)?
    };
    if let (Some((name, bytes, parsed)), Some(plan)) = (&fit, &planned) {
        let file = FitFile { name, bytes, in_zip: true, key: &key };
        let received_at = writer.received_at();
        add_fit_children(writer.sink, &source, &received_at, &file, parsed, plan, &key, &workout_id)?;
    }
    Ok(())
}

/// The FIT file in an activity download: Garmin sends a zip that holds it,
/// and a bare FIT file is read as it is.
fn fit_from_download(bytes: &[u8], id: &str) -> std::result::Result<(String, Vec<u8>), String> {
    if !bytes.starts_with(b"PK") {
        return Ok((format!("{id}.fit"), bytes.to_vec()));
    }
    let limit = crate::input_policy::MAX_PULL_FILE_BYTES;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| "its download was not a readable zip".to_string())?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|_| "its download was not a readable zip".to_string())?;
        let name = entry.name().map(|name| name.to_string()).unwrap_or_else(|_| format!("{id}.fit"));
        if !name.to_ascii_lowercase().ends_with(".fit") {
            continue;
        }
        if entry.size() > limit {
            return Err(format!("its FIT file is larger than {limit} bytes"));
        }
        let mut out = Vec::new();
        (&mut entry).take(limit + 1).read_to_end(&mut out).map_err(|_| "its FIT file could not be read".to_string())?;
        if out.len() as u64 > limit {
            return Err(format!("its FIT file is larger than {limit} bytes"));
        }
        return Ok((name, out));
    }
    Err("its download held no FIT file".into())
}
