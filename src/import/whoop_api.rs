//! WHOOP API v2 (D357, D360).
//!
//! The pages come from `athleticstandard_connect::fetch`. Each kind becomes
//! the records the WHOOP export file gives, under the same names (D360):
//!
//! - `cycles`: day strain as the `strain` score, with the cycle as a WHOOP
//!   reporting period. A cycle goes on the local day of its midpoint, because
//!   cycles run from sleep onset to sleep onset. A cycle WHOOP has not scored,
//!   or one still running, is left out.
//! - `recovery`: the recovery score, and resting heart rate, HRV as
//!   `hrv_rmssd` (WHOOP names it `hrv_rmssd_milli`, D22), SpO2, and skin
//!   temperature as measurements.
//! - `sleep`: each sleep and nap as a sleep session with its stages, and the
//!   sleep performance, consistency, and efficiency scores. A stage WHOOP did
//!   not report stays out.
//! - `workouts`: each workout with its sport, machine, label, and totals,
//!   and its strain as the `activity_strain` score.
//! - `body`: the maximum heart rate setting as a device setting (D303,
//!   D321); height and weight, which the athlete typed in, under the manual
//!   source.
//!
//! WHOOP writes energy in kilojoules; it is stored in kilocalories with what
//! WHOOP wrote beside it.

use athleticstandard_connect::providers::WHOOP;
use athleticstandard_connect::Page;

use crate::error::{Error, Result};
use crate::json::Value;
use crate::model::*;

use super::candidate::{source_reported_summaries, Aggregate, SourceInput};
use super::connector::{self, check_page, number, number_at, stage_minutes, text, total, At, Writer};
use super::provider::{CandidateSink, Route, RouteReader};

/// Kilocalories in one kilojoule.
const KCAL_PER_KJ: f64 = 0.239_006;

/// One page of WHOOP data.
pub struct WhoopApiReader {
    pub page: Page,
}

impl RouteReader for WhoopApiReader {
    fn route(&self) -> Route {
        connector::route(&WHOOP, self.page.kind)
    }

    fn read(&self, sink: &mut CandidateSink<'_>) -> Result<()> {
        check_page(&self.page, &WHOOP)?;
        let mut writer = Writer::new(sink, &WHOOP);
        for item in &self.page.items {
            match self.page.kind {
                "cycles" => cycle(&mut writer, item)?,
                "recovery" => recovery(&mut writer, item)?,
                "sleep" => sleep(&mut writer, item)?,
                "workouts" => workout(&mut writer, item)?,
                "body" => body(&mut writer, item)?,
                other => return Err(Error::other(format!("WHOOP has no data kind {other}"))),
            }
        }
        Ok(())
    }
}

fn scored(item: &Value) -> bool {
    text(item, "score_state") == Some("SCORED")
}

/// The local day of a cycle's midpoint.
fn local_midpoint_day(start: &At, end: &At, offset: Option<&str>) -> Option<String> {
    let midpoint = (start.millis() + end.millis()) / 2;
    let seconds = offset.and_then(offset_seconds).unwrap_or(0);
    let local = chrono::DateTime::from_timestamp_millis(midpoint + seconds * 1000)?;
    Some(local.format("%Y-%m-%d").to_string())
}

/// `-05:00` as seconds.
fn offset_seconds(text: &str) -> Option<i64> {
    let text = text.trim();
    if text == "Z" {
        return Some(0);
    }
    let sign = match text.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let (hours, minutes) = text[1..].split_once(':').unwrap_or((&text[1..3.min(text.len())], "0"));
    Some(sign * (hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60))
}

fn cycle(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let id = connector::id(item, "id").unwrap_or_default();
    let start = text(item, "start").and_then(At::text);
    let end = text(item, "end").and_then(At::text);
    let (Some(start), Some(end)) = (start, end) else {
        // A missing end marks a cycle that is still running.
        writer.leave_out(format!("cycle {id}: it is still running, so it was left out"));
        return Ok(());
    };
    if !scored(item) {
        writer.leave_out(format!("cycle {id}: WHOOP has not scored it yet, so it was left out"));
        return Ok(());
    }
    let offset = text(item, "timezone_offset");
    let period = ProviderReportingPeriod {
        period_type: ProviderReportingPeriodType::WhoopPhysiologicalCycle,
        provider_period_id: Some(id.clone()),
        provider_date: local_midpoint_day(&start, &end, offset),
        start_at: Some(start.utc.clone()),
        end_at: Some(end.utc.clone()),
        input_start_timestamp: Some(start.receipt.clone()),
        input_end_timestamp: Some(end.receipt.clone()),
        timezone_offset_text: offset.map(str::to_string),
        timezone_offset_meaning: offset.map(|_| UtcOffsetMeaning::ProviderCycleOffset),
        timezone_offset_missing_reason: offset.is_none().then_some(MissingReason::NotProvidedBySource),
    };
    let source = writer.source(None)?;
    if let Some(strain) = number_at(item, "/score/strain") {
        writer.score_in(
            &source,
            &format!("cycle:{id}:strain"),
            "strain",
            connector::round(strain, 2),
            "0-21",
            &start,
            Some(&period),
        )?;
    }
    if let Some(kilojoules) = number_at(item, "/score/kilojoule").filter(|value| *value > 0.0) {
        let input = Some(SourceInput::written(kilojoules, "kJ"));
        let kcal = connector::round(kilojoules * KCAL_PER_KJ, 1);
        writer.summary(
            &source,
            &format!("cycle:{id}:total_calories"),
            "total_calories",
            kcal,
            "kcal",
            input,
            &start,
        )?;
    }
    for (pointer, name) in
        [("/score/average_heart_rate", "average_heart_rate"), ("/score/max_heart_rate", "max_heart_rate")]
    {
        if let Some(value) = number_at(item, pointer).filter(|value| *value > 0.0) {
            let input = Some(SourceInput::written(value, "bpm"));
            writer.summary(&source, &format!("cycle:{id}:{name}"), name, value, "bpm", input, &start)?;
        }
    }
    Ok(())
}

fn recovery(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let id = connector::id(item, "cycle_id").or_else(|| connector::id(item, "sleep_id")).unwrap_or_default();
    if !scored(item) {
        writer.leave_out(format!("recovery {id}: WHOOP has not scored it yet, so it was left out"));
        return Ok(());
    }
    let Some(at) = text(item, "created_at").and_then(At::text) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    let key = |name: &str| format!("recovery:{id}:{name}");
    if let Some(score) = number_at(item, "/score/recovery_score") {
        writer.score(&source, &key("recovery"), "recovery", score, "0-100", &at)?;
    }
    for (pointer, quantity, unit) in [
        ("/score/resting_heart_rate", PointMeasurementType::RestingHeartRate, "bpm"),
        ("/score/hrv_rmssd_milli", PointMeasurementType::HrvRmssd, "ms"),
        ("/score/spo2_percentage", PointMeasurementType::OxygenSaturation, "%"),
        ("/score/skin_temp_celsius", PointMeasurementType::SkinTemperature, "°C"),
    ] {
        if let Some(value) = number_at(item, pointer) {
            let input = Some(SourceInput::written(value, unit));
            writer.point(&source, &key(quantity.as_str()), quantity, value, input, &at, None)?;
        }
    }
    Ok(())
}

fn sleep(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(id) = connector::id(item, "id") else {
        return Ok(());
    };
    let (Some(start), Some(end)) = (text(item, "start").and_then(At::text), text(item, "end").and_then(At::text))
    else {
        writer.leave_out(format!("sleep {id}: it has no start and end, so it was left out"));
        return Ok(());
    };
    if end.millis() <= start.millis() {
        return Ok(());
    }
    let key = format!("sleep:{id}");
    let source = writer.source(None)?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let seconds = |pointer: &str| number_at(item, pointer).map(|milli| milli / 1000.0);
    let light = seconds("/score/stage_summary/total_light_sleep_time_milli");
    let deep = seconds("/score/stage_summary/total_slow_wave_sleep_time_milli");
    let rem = seconds("/score/stage_summary/total_rem_sleep_time_milli");
    let awake = seconds("/score/stage_summary/total_awake_time_milli");
    let in_bed = seconds("/score/stage_summary/total_in_bed_time_milli")
        .or_else(|| Some((end.millis() - start.millis()) as f64 / 1000.0));
    if [light, deep, rem].iter().any(Option::is_some) {
        data.insert("asleep_seconds".into(), serde_json::json!([light, deep, rem].iter().flatten().sum::<f64>()));
    }
    if let Some(in_bed) = in_bed {
        data.insert("in_bed_seconds".into(), serde_json::json!(in_bed));
    }
    if let Some(count) = number_at(item, "/score/stage_summary/disturbance_count").filter(|count| *count >= 0.0) {
        data.insert("interruptions".into(), serde_json::json!(count.round() as u64));
    }
    if let Some(stages) = stage_minutes(&[("light", light), ("deep", deep), ("rem", rem), ("awake", awake)]) {
        data.insert("stage_minutes".into(), stages);
    }
    if let Some(breathing) = number_at(item, "/score/respiratory_rate").filter(|value| *value > 0.0) {
        let entry = total("respiratory_rate", breathing, "brpm", Some(SourceInput::written(breathing, "brpm")));
        data.insert("source_reported_summaries".into(), Value::Array(vec![entry]));
        writer.sink.understood("respiratory_rate");
    }
    let mut fields = crate::json::Map::new();
    if item.get("nap").and_then(Value::as_bool) == Some(true) {
        fields.insert("nap".into(), Value::Bool(true));
    }
    if let Some(offset) = text(item, "timezone_offset") {
        fields.insert("timezone_offset".into(), Value::String(offset.into()));
    }
    if !fields.is_empty() {
        data.insert("supplied_fields".into(), Value::Object(fields));
    }
    writer.sleep(data, &key)?;
    if scored(item) {
        for (pointer, metric) in [
            ("/score/sleep_performance_percentage", "sleep_performance"),
            ("/score/sleep_consistency_percentage", "sleep_consistency"),
            ("/score/sleep_efficiency_percentage", "sleep_efficiency"),
        ] {
            if let Some(value) = number_at(item, pointer) {
                writer.score(&source, &format!("{key}:{metric}"), metric, value, "0-100", &end)?;
            }
        }
    }
    Ok(())
}

fn workout(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(id) = connector::id(item, "id") else {
        return Ok(());
    };
    let (Some(start), Some(end)) = (text(item, "start").and_then(At::text), text(item, "end").and_then(At::text))
    else {
        writer.leave_out(format!("workout {id}: it has no start and end, so it was left out"));
        return Ok(());
    };
    let key = format!("workout:{id}");
    let source = writer.source(None)?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let label = text(item, "sport_name").map(str::to_lowercase);
    if let Some(label) = &label {
        data.insert("activity_type".into(), Value::String(label.clone()));
    }
    let mut aggregates = Vec::new();
    for (pointer, name, unit) in [
        ("/score/average_heart_rate", "avg_hr_bpm", "bpm"),
        ("/score/max_heart_rate", "max_hr_bpm", "bpm"),
        ("/score/distance_meter", "distance_m", "m"),
        ("/score/altitude_gain_meter", "elevation_gain_m", "m"),
    ] {
        if let Some(value) = number_at(item, pointer).filter(|value| *value > 0.0) {
            aggregates.push(Aggregate { name: name.into(), value, input: Some(SourceInput::written(value, unit)) });
        }
    }
    if let Some(kilojoules) = number_at(item, "/score/kilojoule").filter(|value| *value > 0.0) {
        aggregates.push(Aggregate {
            name: "energy_kcal".into(),
            value: connector::round(kilojoules * KCAL_PER_KJ, 1),
            input: Some(SourceInput::written(kilojoules, "kJ")),
        });
    }
    data.insert("source_reported_summaries".into(), crate::json::to_value(&source_reported_summaries(&aggregates)));
    let mut fields = crate::json::Map::new();
    for name in ["sport_id", "timezone_offset", "score_state"] {
        if let Some(value) = item.get(name).filter(|value| !value.is_null()) {
            fields.insert(name.into(), value.clone());
            writer.sink.preserved(name);
        }
    }
    for name in ["percent_recorded", "altitude_change_meter", "zone_durations"] {
        if let Some(value) = item.pointer(&format!("/score/{name}")).filter(|value| !value.is_null()) {
            fields.insert(name.into(), value.clone());
            writer.sink.preserved(name);
        }
    }
    if !fields.is_empty() {
        data.insert("supplied_fields".into(), Value::Object(fields));
    }
    let labels = label.as_deref().and_then(super::labels::whoop);
    writer.workout(data, &key, labels)?;
    if let Some(strain) = number_at(item, "/score/strain") {
        writer.score(
            &source,
            &format!("{key}:activity_strain"),
            "activity_strain",
            connector::round(strain, 2),
            "0-21",
            &start,
        )?;
    }
    Ok(())
}

fn body(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(at) = At::day(&writer.received_at()) else {
        return Ok(());
    };
    let day = at.utc[..10].to_string();
    if let Some(maximum) = number(item, "max_heart_rate") {
        let note = "WHOOP's maximum heart rate setting, which WHOOP uses for heart rate zones.";
        writer.setting(
            &format!("body:{day}:setting:maximum_heart_rate"),
            IntensityQuantity::MaximumHeartRate,
            maximum,
            &at,
            note,
        )?;
    }
    if let Some(weight) = number(item, "weight_kilogram") {
        writer.entered(
            &format!("body:{day}:body_weight"),
            PointMeasurementType::BodyWeight,
            weight,
            SourceInput::written(weight, "kg"),
            &at,
        )?;
    }
    if let Some(height) = number(item, "height_meter") {
        let centimetres = connector::round(height * 100.0, 1);
        writer.entered(
            &format!("body:{day}:height"),
            PointMeasurementType::Height,
            centimetres,
            SourceInput::written(height, "m"),
            &at,
        )?;
    }
    Ok(())
}
