//! Withings Public API (D358, D361).
//!
//! The pages come from `athleticstandard_connect::fetch`. Each kind becomes
//! these records:
//!
//! - `measures`: each measure as a point measurement: weight, height, lean
//!   mass, body fat, blood pressure, SpO2, temperature, and VO2max. A value is
//!   `value × 10^unit`. A measure the athlete typed in goes under the manual
//!   source (the two-tier wall). Measures with no type in the format are
//!   counted as left out.
//! - `activity`: daily totals as provider summaries, placed at the start of
//!   the athlete's day in Withings' time zone. Rows another app wrote into
//!   Withings are left out.
//! - `sleep`: each night as a sleep session with its stages, totals, and the
//!   sleep score. A stage Withings left empty stays out.
//! - `sleep_hrv`: each overnight HRV reading as `hrv_rmssd` (`rmssd`) or
//!   `hrv_sdnn` (`sdnn_1`), because Withings names the statistic (D22). A
//!   reading of 0 is a missed reading.
//! - `workouts`: each workout with its sport, machine, label, and totals.
//!   Withings' "no activity" marker is not a workout.

use athleticstandard_connect::providers::WITHINGS;
use athleticstandard_connect::Page;

use crate::error::{Error, Result};
use crate::json::Value;
use crate::model::*;

use super::candidate::{source_reported_summaries, Aggregate, SourceInput};
use super::connector::{self, check_page, number, stage_minutes, text, total, At, Writer};
use super::provider::{CandidateSink, Route, RouteReader};

/// One page of Withings data.
pub struct WithingsApiReader {
    pub page: Page,
}

impl RouteReader for WithingsApiReader {
    fn route(&self) -> Route {
        connector::route(&WITHINGS, self.page.kind)
    }

    fn read(&self, sink: &mut CandidateSink<'_>) -> Result<()> {
        check_page(&self.page, &WITHINGS)?;
        let mut writer = Writer::new(sink, &WITHINGS);
        for item in &self.page.items {
            match self.page.kind {
                "measures" => measures(&mut writer, item)?,
                "activity" => activity(&mut writer, item)?,
                "sleep" => sleep(&mut writer, item)?,
                "sleep_hrv" => sleep_hrv(&mut writer, item)?,
                "workouts" => workout(&mut writer, item)?,
                other => return Err(Error::other(format!("Withings has no data kind {other}"))),
            }
        }
        Ok(())
    }
}

/// Withings measure types with a point quantity, the unit Withings writes,
/// and the scale to the standard unit.
fn measure_type(code: i64) -> Option<(PointMeasurementType, &'static str, f64)> {
    Some(match code {
        1 => (PointMeasurementType::BodyWeight, "kg", 1.0),
        4 => (PointMeasurementType::Height, "m", 100.0),
        5 => (PointMeasurementType::LeanBodyMass, "kg", 1.0),
        6 => (PointMeasurementType::BodyFatPercentage, "%", 1.0),
        9 => (PointMeasurementType::BloodPressureDiastolic, "mmHg", 1.0),
        10 => (PointMeasurementType::BloodPressureSystolic, "mmHg", 1.0),
        54 => (PointMeasurementType::OxygenSaturation, "%", 1.0),
        71 => (PointMeasurementType::BodyTemperature, "°C", 1.0),
        73 => (PointMeasurementType::SkinTemperature, "°C", 1.0),
        123 => (PointMeasurementType::Vo2Max, "ml/kg/min", 1.0),
        _ => return None,
    })
}

/// `attrib` values for a measure the athlete typed in.
const ENTERED_BY_HAND: [i64; 2] = [2, 4];

/// Withings' `brand` for data another app wrote into Withings.
const EXTERNAL_BRAND: i64 = 18;

fn measures(writer: &mut Writer<'_, '_>, group: &Value) -> Result<()> {
    let Some(id) = connector::id(group, "grpid") else {
        return Ok(());
    };
    let Some(at) = number(group, "date").and_then(|date| At::epoch_zoned(date as i64, text(group, "timezone"))) else {
        return Ok(());
    };
    let entered = number(group, "attrib").is_some_and(|attrib| ENTERED_BY_HAND.contains(&(attrib as i64)));
    let model = text(group, "model").map(str::to_string);
    for measure in group.get("measures").and_then(Value::as_array).into_iter().flatten() {
        let (Some(code), Some(raw), Some(unit)) =
            (number(measure, "type"), number(measure, "value"), number(measure, "unit"))
        else {
            continue;
        };
        let code = code as i64;
        let Some((quantity, written, scale)) = measure_type(code) else {
            writer.leave_out(format!(
                "measure group {id}: Withings measure type {code} has no measurement in the format"
            ));
            continue;
        };
        let value = raw * 10f64.powi(unit as i32);
        let key = format!("measure:{id}:{code}");
        let input = SourceInput::written(value, written);
        if entered {
            writer.entered(&key, quantity, value * scale, input, &at)?;
        } else {
            let source = writer.source(model.as_deref())?;
            writer.point(&source, &key, quantity, value * scale, Some(input), &at, None)?;
        }
    }
    Ok(())
}

/// The start of a Withings day in its time zone, else noon UTC.
fn day_start(item: &Value, date: &str) -> Option<At> {
    let midnight = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0)?;
    text(item, "timezone").and_then(|zone| At::zoned(midnight, zone, date)).or_else(|| At::day(date))
}

fn activity(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "date").map(str::to_string) else {
        return Ok(());
    };
    if number(item, "brand").is_some_and(|brand| brand as i64 == EXTERNAL_BRAND) {
        writer.leave_out(format!("activity {date}: another app wrote this day into Withings, so it was left out"));
        return Ok(());
    }
    let Some(at) = day_start(item, &date) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    for (field, name, unit) in [
        ("steps", "steps", "count"),
        ("distance", "distance", "m"),
        ("calories", "active_calories", "kcal"),
        ("totalcalories", "total_calories", "kcal"),
        ("active", "active_seconds", "s"),
        ("hr_average", "average_heart_rate", "bpm"),
        ("hr_min", "min_heart_rate", "bpm"),
        ("hr_max", "max_heart_rate", "bpm"),
    ] {
        let Some(value) = number(item, field).filter(|value| *value >= 0.0) else {
            continue;
        };
        let input = Some(SourceInput::written(value, unit));
        writer.summary(&source, &format!("activity:{date}:{name}"), name, value, unit, input, &at)?;
    }
    Ok(())
}

fn sleep(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(id) = connector::id(item, "id") else {
        return Ok(());
    };
    let zone = text(item, "timezone");
    let start = number(item, "startdate").and_then(|seconds| At::epoch_zoned(seconds as i64, zone));
    let end = number(item, "enddate").and_then(|seconds| At::epoch_zoned(seconds as i64, zone));
    let (Some(start), Some(end)) = (start, end) else {
        return Ok(());
    };
    if end.millis() <= start.millis() {
        return Ok(());
    }
    let data_fields = item.get("data").cloned().unwrap_or(Value::Null);
    let field = |name: &str| number(&data_fields, name);
    let key = format!("sleep:{id}");
    let source = writer.source(text(item, "model"))?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let (deep, light, rem) = (field("deepsleepduration"), field("lightsleepduration"), field("remsleepduration"));
    // Stage durations are empty for a night another source wrote, so the
    // total falls back to Withings' own totals, then to the stages.
    let asleep = field("total_sleep_time").or_else(|| field("asleepduration")).or_else(|| {
        let stages: Vec<f64> = [deep, light, rem].into_iter().flatten().collect();
        (!stages.is_empty()).then(|| stages.iter().sum())
    });
    if let Some(asleep) = asleep {
        data.insert("asleep_seconds".into(), serde_json::json!(asleep));
    }
    if let Some(in_bed) = field("total_timeinbed") {
        data.insert("in_bed_seconds".into(), serde_json::json!(in_bed));
    }
    if let Some(count) = field("wakeupcount").filter(|count| *count >= 0.0) {
        data.insert("interruptions".into(), serde_json::json!(count.round() as u64));
    }
    if let Some(stages) =
        stage_minutes(&[("deep", deep), ("light", light), ("rem", rem), ("awake", field("wakeupduration"))])
    {
        data.insert("stage_minutes".into(), stages);
    }
    let mut totals = Vec::new();
    for (name, summary, unit) in [
        ("hr_average", "average_heart_rate", "bpm"),
        ("hr_min", "lowest_heart_rate", "bpm"),
        ("rr_average", "respiratory_rate", "brpm"),
        ("sleep_latency", "latency_seconds", "s"),
    ] {
        if let Some(value) = field(name).filter(|value| *value > 0.0) {
            totals.push(total(summary, value, unit, Some(SourceInput::written(value, unit))));
            writer.sink.understood(summary);
        }
    }
    data.insert("source_reported_summaries".into(), Value::Array(totals));
    if let Some(efficiency) = field("sleep_efficiency") {
        let mut fields = crate::json::Map::new();
        fields.insert("sleep_efficiency".into(), serde_json::json!(efficiency));
        data.insert("supplied_fields".into(), Value::Object(fields));
        writer.sink.preserved("sleep_efficiency");
    }
    writer.sleep(data, &key)?;
    if let Some(score) = field("sleep_score") {
        writer.score(&source, &format!("{key}:sleep_score"), "sleep_score", score, "0-100", &end)?;
    }
    Ok(())
}

fn sleep_hrv(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let segments: Vec<&Value> = match item.get("series") {
        Some(Value::Array(segments)) => segments.iter().collect(),
        Some(segment @ Value::Object(_)) => vec![segment],
        _ => Vec::new(),
    };
    let source = writer.source(None)?;
    for segment in segments {
        for (field, quantity) in [("rmssd", PointMeasurementType::HrvRmssd), ("sdnn_1", PointMeasurementType::HrvSdnn)]
        {
            let Some(Value::Object(readings)) = segment.get(field) else {
                continue;
            };
            for (epoch, value) in readings {
                let (Ok(seconds), Some(value)) = (epoch.parse::<i64>(), value.as_f64()) else {
                    continue;
                };
                // 0 ms is a missed reading.
                if value <= 0.0 {
                    continue;
                }
                let Some(at) = At::epoch_millis(seconds * 1000, None, epoch) else {
                    continue;
                };
                let key = format!("sleep_hrv:{seconds}:{field}");
                writer.point(&source, &key, quantity, value, Some(SourceInput::written(value, "ms")), &at, None)?;
            }
        }
    }
    Ok(())
}

fn workout(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(id) = connector::id(item, "id") else {
        return Ok(());
    };
    let category = number(item, "category").map(|category| category as i64);
    if category == Some(128) {
        return Ok(());
    }
    let zone = text(item, "timezone");
    let start = number(item, "startdate").and_then(|seconds| At::epoch_zoned(seconds as i64, zone));
    let end = number(item, "enddate").and_then(|seconds| At::epoch_zoned(seconds as i64, zone));
    let (Some(start), Some(end)) = (start, end) else {
        return Ok(());
    };
    let key = format!("workout:{id}");
    let source = writer.source(text(item, "model"))?;
    let mut data = writer.session_base(&source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    if let Some(category) = category {
        data.insert("activity_type".into(), Value::String(format!("category {category}")));
    }
    let fields = item.get("data").cloned().unwrap_or(Value::Null);
    let mut aggregates = Vec::new();
    for (field, name, unit) in [
        ("calories", "energy_kcal", "kcal"),
        ("distance", "distance_m", "m"),
        ("elevation", "elevation_gain_m", "m"),
        ("hr_average", "avg_hr_bpm", "bpm"),
        ("hr_max", "max_hr_bpm", "bpm"),
    ] {
        if let Some(value) = number(&fields, field).filter(|value| *value > 0.0) {
            aggregates.push(Aggregate { name: name.into(), value, input: Some(SourceInput::written(value, unit)) });
        }
    }
    let mut totals = crate::json::to_value(&source_reported_summaries(&aggregates));
    if let (Some(steps), Value::Array(entries)) = (number(&fields, "steps").filter(|steps| *steps > 0.0), &mut totals) {
        entries.push(total("steps", steps, "count", Some(SourceInput::written(steps, "count"))));
    }
    data.insert("source_reported_summaries".into(), totals);
    let labels = category.and_then(super::labels::withings);
    writer.workout(data, &key, labels)?;
    Ok(())
}
