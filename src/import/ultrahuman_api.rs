//! Ultrahuman Partner API (D357, D360).
//!
//! Each page holds one response per day. Each metric becomes:
//!
//! - `Sleep`: the night as a sleep session keyed `sleep-<date>`, because
//!   Ultrahuman gives nights no ID, with its stages and time in bed. A stage
//!   Ultrahuman did not report stays out.
//! - `hrv`: each reading as `hrv_rmssd`, because Ultrahuman documents its
//!   HRV as RMSSD (D22).
//! - `hr` and `steps`: readings through the day as measurement samples.
//! - `temp`: skin temperature readings as measurements.
//! - `sleep_rhr`, `vo2_max`, and `temperature_deviation`: measurements.
//! - `recovery_index`, `movement_index`, and `metabolic_score`: Ultrahuman's
//!   scores; `active_minutes` a daily total.
//!
//! Ultrahuman writes times as seconds since 1970, read as UTC on every
//! computer. A day's value is placed at the start of the day Ultrahuman
//! reports. Ultrahuman gives no workouts.

use athleticstandard_connect::providers::ULTRAHUMAN;
use athleticstandard_connect::Page;

use crate::error::{Error, Result};
use crate::json::Value;
use crate::model::*;

use super::candidate::SourceInput;
use super::connector::{self, check_page, number, stage_minutes, text, At, Writer};
use super::provider::{CandidateSink, Route, RouteReader};

/// One page of Ultrahuman data.
pub struct UltrahumanApiReader {
    pub page: Page,
}

impl RouteReader for UltrahumanApiReader {
    fn route(&self) -> Route {
        connector::route(&ULTRAHUMAN, self.page.kind)
    }

    fn read(&self, sink: &mut CandidateSink<'_>) -> Result<()> {
        check_page(&self.page, &ULTRAHUMAN)?;
        if self.page.kind != "metrics" {
            return Err(Error::other(format!("Ultrahuman has no data kind {}", self.page.kind)));
        }
        let mut writer = Writer::new(sink, &ULTRAHUMAN);
        for item in &self.page.items {
            day(&mut writer, item)?;
        }
        Ok(())
    }
}

fn seconds_at(value: Option<f64>) -> Option<At> {
    let seconds = value?;
    At::epoch_millis((seconds * 1000.0).round() as i64, None, &format!("{seconds}"))
}

fn day(writer: &mut Writer<'_, '_>, item: &Value) -> Result<()> {
    let Some(date) = text(item, "date").map(str::to_string) else {
        return Ok(());
    };
    let source = writer.source(None)?;
    for metric in item.get("metrics").and_then(Value::as_array).into_iter().flatten() {
        let kind = text(metric, "type").unwrap_or_default().to_string();
        let object = metric.get("object").cloned().unwrap_or(Value::Null);
        match kind.as_str() {
            "Sleep" => sleep(writer, &source, &date, &object)?,
            "hrv" | "hr" | "steps" | "temp" => readings(writer, &source, &date, &kind, &object)?,
            "sleep_rhr" | "vo2_max" | "temperature_deviation" => {
                let quantity = match kind.as_str() {
                    "sleep_rhr" => PointMeasurementType::RestingHeartRate,
                    "vo2_max" => PointMeasurementType::Vo2Max,
                    _ => PointMeasurementType::TemperatureDeviation,
                };
                let (Some(value), Some(at)) =
                    (number(&object, "value"), seconds_at(number(&object, "day_start_timestamp")))
                else {
                    continue;
                };
                let input = Some(SourceInput::written(value, quantity.unit()));
                writer.point(&source, &format!("metrics:{date}:{kind}"), quantity, value, input, &at, None)?;
            }
            "recovery_index" | "movement_index" | "metabolic_score" => {
                let (Some(value), Some(at)) =
                    (number(&object, "value"), seconds_at(number(&object, "day_start_timestamp")))
                else {
                    continue;
                };
                writer.score(&source, &format!("metrics:{date}:{kind}"), &kind, value, "0-100", &at)?;
            }
            "active_minutes" => {
                let (Some(value), Some(at)) =
                    (number(&object, "value"), seconds_at(number(&object, "day_start_timestamp")))
                else {
                    continue;
                };
                let input = Some(SourceInput::written(value, "min"));
                writer.summary(
                    &source,
                    &format!("metrics:{date}:active_minutes"),
                    "active_minutes",
                    value,
                    "min",
                    input,
                    &at,
                )?;
            }
            other => writer.leave_out(format!("metrics {date}: Ultrahuman's {other} has no place in the format yet")),
        }
    }
    Ok(())
}

fn sleep(writer: &mut Writer<'_, '_>, source: &str, date: &str, object: &Value) -> Result<()> {
    let (Some(start), Some(end)) =
        (seconds_at(number(object, "bedtime_start")), seconds_at(number(object, "bedtime_end")))
    else {
        writer.leave_out(format!("sleep {date}: the night has no start and end, so it was left out"));
        return Ok(());
    };
    if end.millis() <= start.millis() {
        return Ok(());
    }
    let stage = |name: &str| {
        object
            .get("sleep_stages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|entry| text(entry, "type") == Some(name))
            .and_then(|entry| number(entry, "stage_time"))
    };
    let quick = |name: &str| {
        object
            .get("quick_metrics")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|entry| text(entry, "type") == Some(name))
            .and_then(|entry| number(entry, "value"))
    };
    let (deep, light, rem, awake) = (stage("deep_sleep"), stage("light_sleep"), stage("rem_sleep"), stage("awake"));
    let id = format!("sleep-{date}");
    let mut data = writer.session_base(source, &start, &end);
    data.insert("provider_record_id".into(), Value::String(id.clone()));
    let staged: Vec<f64> = [deep, light, rem].into_iter().flatten().collect();
    if !staged.is_empty() {
        data.insert("asleep_seconds".into(), serde_json::json!(staged.iter().sum::<f64>()));
    }
    if let Some(in_bed) = quick("time_in_bed") {
        data.insert("in_bed_seconds".into(), serde_json::json!(in_bed));
    }
    if let Some(stages) = stage_minutes(&[("deep", deep), ("light", light), ("rem", rem), ("awake", awake)]) {
        data.insert("stage_minutes".into(), stages);
    }
    writer.sleep(data, &id)?;
    if object.get("sleep_graph").is_some_and(|graph| !graph.is_null()) {
        writer.leave_out(format!("sleep {date}: the stage-by-stage timeline was not stored"));
    }
    Ok(())
}

fn readings(writer: &mut Writer<'_, '_>, source: &str, date: &str, kind: &str, object: &Value) -> Result<()> {
    for reading in object.get("values").and_then(Value::as_array).into_iter().flatten() {
        let (Some(value), Some(at)) = (number(reading, "value"), seconds_at(number(reading, "timestamp"))) else {
            continue;
        };
        let stamp = at.millis() / 1000;
        let key = format!("metrics:{date}:{kind}:{stamp}");
        match kind {
            "hrv" => {
                let input = Some(SourceInput::written(value, "ms"));
                writer.point(source, &key, PointMeasurementType::HrvRmssd, value, input, &at, None)?;
            }
            "temp" => {
                let input = Some(SourceInput::written(value, "°C"));
                writer.point(source, &key, PointMeasurementType::SkinTemperature, value, input, &at, None)?;
            }
            "hr" if value > 0.0 => {
                let input = Some(SourceInput::written(value, "bpm"));
                writer.sample(source, &key, SeriesQuantity::HeartRate, value, input, &at, None)?;
            }
            // Only counts above zero are kept: Ultrahuman repeats empty slots.
            "steps" if value > 0.0 => {
                let input = Some(SourceInput::written(value, "count"));
                writer.sample(source, &key, SeriesQuantity::Steps, value, input, &at, None)?;
            }
            _ => {}
        }
    }
    Ok(())
}
