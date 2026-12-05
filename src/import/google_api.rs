//! Google Health API v4, which replaced the Fitbit Web API (D352, D357).
//!
//! Each data point names its type in `dataType`, which the fetch adds. They
//! become:
//!
//! - Daily totals by civil day (`dailyRollUp`): steps and distance as
//!   provider summaries. Google's windowed roll-ups shift with the request,
//!   so they are not used. Distance arrives in millimetres.
//! - Daily resting heart rate, breathing rate, SpO2, and sleep temperature as
//!   measurements; the daily HRV average as `hrv_rmssd`, because Google
//!   documents it as RMSSD (D22).
//! - HRV readings as `hrv_rmssd` and `hrv_sdnn`, from the fields that name
//!   each statistic. Google sends 0 for a statistic the device does not
//!   measure, so 0 is left out.
//! - Weight (in grams) and body fat as measurements; VO2max as a measurement.
//! - Sleep as sleep sessions with their stages; exercise as workouts with
//!   their sport, machine, label, and totals.

use athleticstandard_connect::providers::GOOGLE;
use athleticstandard_connect::Page;

use crate::error::{Error, Result};
use crate::json::Value;
use crate::model::*;

use super::candidate::{source_reported_summaries, Aggregate, SourceInput};
use super::connector::{self, check_page, number, stage_minutes, text, total, At, Writer};
use super::provider::{CandidateSink, Route, RouteReader};

/// One page of Google Health data.
pub struct GoogleApiReader {
    pub page: Page,
}

impl RouteReader for GoogleApiReader {
    fn route(&self) -> Route {
        connector::route(&GOOGLE, self.page.kind)
    }

    fn read(&self, sink: &mut CandidateSink<'_>) -> Result<()> {
        check_page(&self.page, &GOOGLE)?;
        let mut writer = Writer::new(sink, &GOOGLE);
        for item in &self.page.items {
            let data_type = text(item, "dataType").unwrap_or_default().to_string();
            match data_type.as_str() {
                "steps" | "distance" if self.page.kind == "daily_activity" => roll_up(&mut writer, item, &data_type)?,
                "daily-resting-heart-rate"
                | "daily-heart-rate-variability"
                | "daily-respiratory-rate"
                | "daily-oxygen-saturation"
                | "daily-sleep-temperature-derivations" => daily(&mut writer, item, &data_type)?,
                "heart-rate-variability" | "vo2-max" | "weight" | "body-fat" => sample(&mut writer, item, &data_type)?,
                "sleep" => sleep(&mut writer, item)?,
                "exercise" => exercise(&mut writer, item)?,
                other => return Err(Error::other(format!("Google Health data type {other} has no reader"))),
            }
        }
        Ok(())
    }
}

/// `{year, month, day}` as `YYYY-MM-DD`.
fn civil_date(value: Option<&Value>) -> Option<String> {
    let value = value?;
    let part = |name: &str| number(value, name).map(|number| number as u32);
    Some(format!("{:04}-{:02}-{:02}", part("year")?, part("month")?, part("day")?))
}

/// A duration such as `-25200s` as `-07:00`.
fn offset_text(duration: &str) -> Option<String> {
    let seconds: i64 = duration.trim().strip_suffix('s')?.parse::<f64>().ok()?.round() as i64;
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    Some(format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60))
}

/// An instant Google wrote, with the offset it gave beside it.
fn google_at(time: Option<&str>, offset: Option<&str>) -> Option<At> {
    let mut at = At::text(time?)?;
    if let Some(offset) = offset.and_then(offset_text) {
        at.receipt.utc_offset_text = Some(offset);
        at.receipt.utc_offset_meaning = Some(UtcOffsetMeaning::DocumentedRecordingOffset);
        at.receipt.utc_offset_missing_reason = None;
    }
    Some(at)
}

/// The device Google names for a data point.
fn device(item: &Value) -> Option<String> {
    item.pointer("/dataSource/device/displayName").and_then(Value::as_str).map(str::to_string)
}

fn roll_up(writer: &mut Writer<'_, '_>, item: &Value, data_type: &str) -> Result<()> {
    let Some(date) = civil_date(item.pointer("/civilStartTime/date")) else {
        return Ok(());
    };
    let Some(at) = At::day(&date) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    match data_type {
        "steps" => {
            if let Some(count) = item.get("steps").and_then(|steps| number(steps, "countSum")) {
                let input = Some(SourceInput::written(count, "count"));
                writer.summary(
                    &source,
                    &format!("daily_activity:{date}:steps"),
                    "steps",
                    count,
                    "count",
                    input,
                    &at,
                )?;
            }
        }
        _ => {
            if let Some(millimetres) = item.get("distance").and_then(|distance| number(distance, "millimetersSum")) {
                let input = Some(SourceInput::written(millimetres, "mm"));
                let metres = connector::round(millimetres / 1000.0, 3);
                writer.summary(
                    &source,
                    &format!("daily_activity:{date}:distance"),
                    "distance",
                    metres,
                    "m",
                    input,
                    &at,
                )?;
            }
        }
    }
    Ok(())
}

fn daily(writer: &mut Writer<'_, '_>, item: &Value, data_type: &str) -> Result<()> {
    let (key_name, field, value_field, quantity) = match data_type {
        "daily-resting-heart-rate" => {
            ("resting_heart_rate", "dailyRestingHeartRate", "beatsPerMinute", PointMeasurementType::RestingHeartRate)
        }
        "daily-heart-rate-variability" => (
            "hrv_rmssd",
            "dailyHeartRateVariability",
            "averageHeartRateVariabilityMilliseconds",
            PointMeasurementType::HrvRmssd,
        ),
        "daily-respiratory-rate" => {
            ("respiratory_rate", "dailyRespiratoryRate", "breathsPerMinute", PointMeasurementType::RespiratoryRate)
        }
        "daily-oxygen-saturation" => {
            ("oxygen_saturation", "dailyOxygenSaturation", "averagePercentage", PointMeasurementType::OxygenSaturation)
        }
        _ => (
            "skin_temperature",
            "dailySleepTemperatureDerivations",
            "nightlyTemperatureCelsius",
            PointMeasurementType::SkinTemperature,
        ),
    };
    let Some(object) = item.get(field) else {
        return Ok(());
    };
    let Some(date) = civil_date(object.get("date")) else {
        return Ok(());
    };
    let (Some(value), Some(at)) = (number(object, value_field), At::day(&date)) else {
        return Ok(());
    };
    let source = writer.source(device(item).as_deref())?;
    let input = Some(SourceInput::written(value, quantity.unit()));
    writer.point(&source, &format!("{data_type}:{date}:{key_name}"), quantity, value, input, &at, None)
}

fn sample(writer: &mut Writer<'_, '_>, item: &Value, data_type: &str) -> Result<()> {
    let field = match data_type {
        "heart-rate-variability" => "heartRateVariability",
        "vo2-max" => "vo2Max",
        "weight" => "weight",
        _ => "bodyFat",
    };
    let Some(object) = item.get(field) else {
        return Ok(());
    };
    let time = object.pointer("/sampleTime/physicalTime").and_then(Value::as_str);
    let offset = object.pointer("/sampleTime/utcOffset").and_then(Value::as_str);
    let Some(at) = google_at(time, offset) else {
        return Ok(());
    };
    let name = text(item, "name").map(str::to_string).unwrap_or_else(|| at.utc.clone());
    let source = writer.source(device(item).as_deref())?;
    let values: Vec<(&str, PointMeasurementType, f64, &str)> = match data_type {
        "heart-rate-variability" => [
            ("rootMeanSquareOfSuccessiveDifferencesMilliseconds", PointMeasurementType::HrvRmssd),
            ("standardDeviationMilliseconds", PointMeasurementType::HrvSdnn),
        ]
        .into_iter()
        .filter_map(|(field, quantity)| Some((field, quantity, number(object, field)?, "ms")))
        .collect(),
        "vo2-max" => number(object, "vo2Max")
            .map(|value| ("vo2Max", PointMeasurementType::Vo2Max, value, "ml/kg/min"))
            .into_iter()
            .collect(),
        "weight" => number(object, "weightGrams")
            .map(|value| ("weightGrams", PointMeasurementType::BodyWeight, value, "g"))
            .into_iter()
            .collect(),
        _ => number(object, "percentage")
            .map(|value| ("percentage", PointMeasurementType::BodyFatPercentage, value, "%"))
            .into_iter()
            .collect(),
    };
    for (field, quantity, written, unit) in values {
        // Google sends 0 for a statistic the device does not measure.
        if written == 0.0 {
            continue;
        }
        let value = if unit == "g" { written / 1000.0 } else { written };
        let input = Some(SourceInput::written(written, unit));
        writer.point(&source, &format!("{data_type}:{name}:{field}"), quantity, value, input, &at, None)?;
    }
    Ok(())
}

fn sleep(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(sleep) = item.get("sleep") else {
        return Ok(());
    };
    let offset = sleep.pointer("/interval/startUtcOffset").and_then(Value::as_str);
    let start = google_at(sleep.pointer("/interval/startTime").and_then(Value::as_str), offset);
    let end = google_at(sleep.pointer("/interval/endTime").and_then(Value::as_str), offset);
    let (Some(start), Some(end)) = (start, end) else {
        return Ok(());
    };
    if end.millis() <= start.millis() {
        return Ok(());
    }
    let id = text(item, "name").map(str::to_string).unwrap_or_else(|| start.utc.clone());
    let key = format!("sleep:{id}");
    let source = writer.source(device(item).as_deref())?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let summary = sleep.get("summary").cloned().unwrap_or(Value::Null);
    if let Some(minutes) = number(&summary, "minutesAsleep") {
        data.insert("asleep_seconds".into(), serde_json::json!(minutes * 60.0));
    }
    if let Some(minutes) = number(&summary, "minutesInSleepPeriod") {
        data.insert("in_bed_seconds".into(), serde_json::json!(minutes * 60.0));
    }
    let stage = |name: &str| {
        summary
            .get("stagesSummary")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|entry| text(entry, "type") == Some(name))
            .and_then(|entry| number(entry, "minutes"))
            .map(|minutes| minutes * 60.0)
    };
    let awake = stage("AWAKE").or_else(|| number(&summary, "minutesAwake").map(|minutes| minutes * 60.0));
    if let Some(stages) =
        stage_minutes(&[("deep", stage("DEEP")), ("light", stage("LIGHT")), ("rem", stage("REM")), ("awake", awake)])
    {
        data.insert("stage_minutes".into(), stages);
    }
    if sleep.pointer("/metadata/nap").and_then(Value::as_bool) == Some(true) {
        let mut fields = crate::json::Map::new();
        fields.insert("nap".into(), Value::Bool(true));
        data.insert("supplied_fields".into(), Value::Object(fields));
    }
    writer.sleep(data, &key)?;
    if sleep.get("stages").and_then(Value::as_array).is_some_and(|stages| !stages.is_empty()) {
        writer.leave_out(format!("sleep {id}: the stage-by-stage timeline was not stored"));
    }
    Ok(())
}

fn exercise(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(exercise) = item.get("exercise") else {
        return Ok(());
    };
    let offset = exercise.pointer("/interval/startUtcOffset").and_then(Value::as_str);
    let start = google_at(exercise.pointer("/interval/startTime").and_then(Value::as_str), offset);
    let end = google_at(exercise.pointer("/interval/endTime").and_then(Value::as_str), offset);
    let (Some(start), Some(end)) = (start, end) else {
        return Ok(());
    };
    let id = text(item, "name").map(str::to_string).unwrap_or_else(|| start.utc.clone());
    let key = format!("exercise:{id}");
    let source = writer.source(device(item).as_deref())?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let label = text(exercise, "exerciseType").map(str::to_string);
    if let Some(label) = &label {
        data.insert("activity_type".into(), Value::String(label.clone()));
    }
    let metrics = exercise.get("metricsSummary").cloned().unwrap_or(Value::Null);
    let mut aggregates = Vec::new();
    for (field, name, scale, unit) in [
        ("caloriesKcal", "energy_kcal", 1.0, "kcal"),
        ("distanceMillimeters", "distance_m", 0.001, "mm"),
        ("averageHeartRateBeatsPerMinute", "avg_hr_bpm", 1.0, "bpm"),
        ("averageSpeedMillimetersPerSecond", "average_speed_mps", 0.001, "mm/s"),
        ("elevationGainMillimeters", "elevation_gain_m", 0.001, "mm"),
    ] {
        if let Some(written) = number(&metrics, field).filter(|value| *value > 0.0) {
            aggregates.push(Aggregate {
                name: name.into(),
                value: connector::round(written * scale, 3),
                input: Some(SourceInput::written(written, unit)),
            });
        }
    }
    let mut totals = crate::json::to_value(&source_reported_summaries(&aggregates));
    if let (Some(steps), Value::Array(entries)) = (number(&metrics, "steps").filter(|steps| *steps > 0.0), &mut totals)
    {
        entries.push(total("steps", steps, "count", Some(SourceInput::written(steps, "count"))));
    }
    data.insert("source_reported_summaries".into(), totals);
    if let Some(active) = text(exercise, "activeDuration") {
        let mut fields = crate::json::Map::new();
        fields.insert("activeDuration".into(), Value::String(active.into()));
        data.insert("supplied_fields".into(), Value::Object(fields));
        writer.sink.preserved("activeDuration");
    }
    let labels = label.as_deref().and_then(super::labels::google);
    writer.workout(data, &key, labels)?;
    Ok(())
}
