//! What the live provider readers share (D356, D357, D360).
//!
//! Each reader in `<provider>_api.rs` turns one page a provider connection
//! fetched into records through [`Writer`]. Every record:
//!
//! - comes from a `connector` source that names the writer, the route, and
//!   the device when the provider names one, with a `source_device` record
//!   for the device (D45, D52, D183);
//! - has `received_at_basis: connector_received_time`;
//! - keeps the provider's meaning, with `field_basis.value: provider`;
//! - is matched by a key that starts with the provider's own ID, so a second
//!   read of the same record is not stored twice (D97, D181, D182).
//!
//! Daily values become provider summaries, vendor scores provider scores,
//! readings device recordings, and device settings intensity references
//! (D303, D321). A day with no time is placed at noon UTC of that day, so it
//! stays on the provider's day in every time zone; its receipt says the
//! provider gave no time.

use std::collections::BTreeSet;

use athleticstandard_connect::Connection;
use serde_json::json;

use crate::error::{Error, Result};
use crate::json::{Map, Value};
use crate::model::*;

use super::candidate::{
    missing_timestamp_receipt, source_value, Candidate, CandidateRule, MatchKey, Section, SourceInput,
};
use super::provider::{CandidateSink, KeyedPolicy, MatchPolicy, ReportKind, Route};
use super::shared::{format_millis, keyed_candidate};

/// How a live connection's records are matched. A changed record replaces
/// the stored one whole, because the provider's newest answer is its record.
pub const CONNECTOR_POLICY: MatchPolicy = MatchPolicy::Keyed(KeyedPolicy {
    merge: false,
    keep_received_at: false,
    correction_basis: BecameKnownAtBasis::ProviderImport,
});

/// The route of one page of one provider.
pub fn route(connection: &Connection, kind: &str) -> Route {
    Route {
        provider: connection.id.as_str().to_string(),
        label: format!("{} connection", connection.label),
        vendor_label: connection.label.to_string(),
        data_route: connection.data_route.to_string(),
        container: String::new(),
        match_key_method: format!("{}/v1", connection.data_route),
        policy: CONNECTOR_POLICY,
        report: ReportKind::Connected { provider: connection.id.as_str().to_string(), kind: kind.to_string() },
    }
}

/// `{"value": "provider"}`.
pub fn provider_basis() -> FieldBasis {
    FieldBasis { activity_type: None, value: Some(ValueBasis::Provider), route_summaries: None, machine: None }
}

/// When a value happened, with the time text the provider wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct At {
    /// The stored UTC instant.
    pub utc: String,
    pub receipt: InputTimestampReceipt,
}

fn offset_text(seconds: i64) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

fn receipt(text: String, offset: Option<String>, basis: InputTimestampBasis) -> InputTimestampReceipt {
    InputTimestampReceipt {
        timestamp_text: Some(text),
        utc_offset_missing_reason: offset.is_none().then_some(MissingReason::NotProvidedBySource),
        utc_offset_meaning: offset.as_ref().map(|_| UtcOffsetMeaning::DocumentedRecordingOffset),
        utc_offset_text: offset,
        source_time_zone: None,
        source_time_zone_meaning: None,
        timestamp_basis: Some(basis),
        timestamp_missing_reason: None,
    }
}

impl At {
    /// An RFC 3339 time the provider wrote with its offset or `Z`.
    pub fn text(text: &str) -> Option<At> {
        let parsed = chrono::DateTime::parse_from_rfc3339(text.trim()).ok()?;
        let utc = super::shared::format_datetime(parsed.with_timezone(&chrono::Utc));
        let offset = super::candidate::offset_text(text.trim());
        let basis = if offset.as_deref() == Some("Z") {
            InputTimestampBasis::SourceInstant
        } else {
            InputTimestampBasis::SourceOffsetTimestamp
        };
        Some(At { utc, receipt: receipt(text.trim().to_string(), offset, basis) })
    }

    /// A UTC time written without a zone, such as Garmin's
    /// `2026-08-09T05:00:00.0` in a field named GMT. It is read as UTC on
    /// every computer.
    pub fn utc_without_zone(text: &str) -> Option<At> {
        let trimmed = text.trim().replace(' ', "T");
        let parsed = chrono::NaiveDateTime::parse_from_str(&trimmed, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
        let utc = super::shared::format_datetime(parsed.and_utc());
        Some(At { utc, receipt: receipt(text.trim().to_string(), None, InputTimestampBasis::SourceInstant) })
    }

    /// Seconds or milliseconds since 1970, with the provider's offset in
    /// seconds when it gives one.
    pub fn epoch_millis(millis: i64, offset_seconds: Option<i64>, written: &str) -> Option<At> {
        let utc = chrono::DateTime::from_timestamp_millis(millis)?;
        Some(At {
            utc: super::shared::format_datetime(utc),
            receipt: receipt(written.to_string(), offset_seconds.map(offset_text), InputTimestampBasis::SourceInstant),
        })
    }

    /// An instant worked out from the provider's start and duration. Its
    /// receipt holds the instant as text, as the file readers write it.
    pub fn computed(millis: i64) -> Option<At> {
        let utc = super::shared::format_datetime(chrono::DateTime::from_timestamp_millis(millis)?);
        Some(At { receipt: receipt(utc.clone(), Some("Z".into()), InputTimestampBasis::SourceInstant), utc })
    }

    /// A local time and the provider's offset from UTC in minutes. The
    /// offset is subtracted: UTC = local − offset (Polar).
    pub fn local_with_offset_minutes(local: &str, offset_minutes: i64) -> Option<At> {
        let trimmed = local.trim().replace(' ', "T");
        let parsed = chrono::NaiveDateTime::parse_from_str(&trimmed, "%Y-%m-%dT%H:%M:%S%.f")
            .or_else(|_| chrono::NaiveDateTime::parse_from_str(&trimmed, "%Y-%m-%dT%H:%M"))
            .ok()?;
        let utc = parsed - chrono::Duration::minutes(offset_minutes);
        Some(At {
            utc: super::shared::format_datetime(utc.and_utc()),
            receipt: receipt(
                local.trim().to_string(),
                Some(offset_text(offset_minutes * 60)),
                InputTimestampBasis::SourceLocalTimestampWithDocumentedOffset,
            ),
        })
    }

    /// A local time in a named time zone (Withings). The zone's offset at
    /// that time places it.
    pub fn zoned(local: chrono::NaiveDateTime, zone: &str, written: &str) -> Option<At> {
        use chrono::{Offset, TimeZone};
        let tz: chrono_tz::Tz = zone.parse().ok()?;
        let placed = tz.from_local_datetime(&local).earliest()?;
        let offset = placed.offset().fix().local_minus_utc() as i64;
        Some(At {
            utc: super::shared::format_datetime(placed.with_timezone(&chrono::Utc)),
            receipt: receipt(
                written.to_string(),
                Some(offset_text(offset)),
                InputTimestampBasis::SourceLocalTimestampWithDocumentedOffset,
            ),
        })
    }

    /// Seconds since 1970 with the provider's IANA time zone name, which
    /// gives the offset at that instant (Withings).
    pub fn epoch_zoned(seconds: i64, zone: Option<&str>) -> Option<At> {
        use chrono::Offset;
        let utc = chrono::DateTime::from_timestamp(seconds, 0)?;
        let offset = zone
            .and_then(|zone| zone.parse::<chrono_tz::Tz>().ok())
            .map(|tz| utc.with_timezone(&tz).offset().fix().local_minus_utc() as i64);
        At::epoch_millis(seconds * 1000, offset, &seconds.to_string())
    }

    /// A day the provider named with no time: noon UTC of that day.
    pub fn day(date: &str) -> Option<At> {
        let parsed = chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
        let noon = parsed.and_hms_opt(12, 0, 0)?.and_utc();
        Some(At { utc: super::shared::format_datetime(noon), receipt: missing_timestamp_receipt() })
    }

    /// Milliseconds since 1970.
    pub fn millis(&self) -> i64 {
        chrono::DateTime::parse_from_rfc3339(&self.utc).map(|time| time.timestamp_millis()).unwrap_or(0)
    }

    /// The receipt as JSON, for a record built as JSON.
    pub fn receipt_value(&self) -> Value {
        crate::json::to_value(&self.receipt)
    }
}

/// Writes the records of one page.
pub struct Writer<'s, 'a> {
    pub sink: &'s mut CandidateSink<'a>,
    pub connection: &'static Connection,
    devices: BTreeSet<String>,
}

impl<'s, 'a> Writer<'s, 'a> {
    pub fn new(sink: &'s mut CandidateSink<'a>, connection: &'static Connection) -> Self {
        Writer { sink, connection, devices: BTreeSet::new() }
    }

    pub fn received_at(&self) -> String {
        self.sink.received_at().to_string()
    }

    /// The source for one device, or for the provider when it names none. A
    /// named device also gets its `source_device` record, once per page.
    pub fn source(&mut self, device: Option<&str>) -> Result<String> {
        let device = device.map(str::trim).filter(|device| !device.is_empty());
        let source_id = self.sink.connector_source(self.connection.label, self.connection.vendor, device);
        if let Some(device) = device {
            if self.devices.insert(device.to_string()) {
                let data = json!({ "source_id": source_id, "name": device, "manufacturer": self.connection.label });
                let key = format!("device:{device}");
                self.sink.add(keyed_candidate(RecordType::SourceDevice, object(data), &key)?)?;
            }
        }
        Ok(source_id)
    }

    fn base(&self, source_id: &str) -> Map<String, Value> {
        let mut data = Map::new();
        data.insert("source_id".into(), Value::String(source_id.into()));
        data.insert("received_at".into(), Value::String(self.received_at()));
        data.insert("received_at_basis".into(), Value::String("connector_received_time".into()));
        data
    }

    /// A daily value or total the provider reported, as a provider summary.
    #[allow(clippy::too_many_arguments)]
    pub fn summary(
        &mut self,
        source_id: &str,
        key: &str,
        name: &str,
        value: f64,
        unit: &str,
        input: Option<SourceInput>,
        at: &At,
    ) -> Result<()> {
        if !value.is_finite() {
            return Ok(());
        }
        let mut data = self.base(source_id);
        data.insert("summary_type".into(), Value::String(name.into()));
        data.insert("value".into(), crate::json::to_value(&source_value(value, unit, input.as_ref())));
        data.insert("recorded_at".into(), Value::String(at.utc.clone()));
        data.insert("input_timestamp".into(), at.receipt_value());
        data.insert("field_basis".into(), crate::json::to_value(&provider_basis()));
        self.sink.understood(name.to_string());
        self.sink.add(keyed_candidate(RecordType::ProviderSummary, data, key)?)
    }

    /// A score the provider calculated, as a provider score.
    pub fn score(&mut self, source_id: &str, key: &str, metric: &str, value: f64, scale: &str, at: &At) -> Result<()> {
        self.score_in(source_id, key, metric, value, scale, at, None)
    }

    /// [`Writer::score`] with the provider's reporting period.
    #[allow(clippy::too_many_arguments)]
    pub fn score_in(
        &mut self,
        source_id: &str,
        key: &str,
        metric: &str,
        value: f64,
        scale: &str,
        at: &At,
        period: Option<&ProviderReportingPeriod>,
    ) -> Result<()> {
        if !value.is_finite() {
            return Ok(());
        }
        let mut data = self.base(source_id);
        data.insert("metric".into(), Value::String(metric.into()));
        data.insert(
            "value".into(),
            crate::json::to_value(&source_value(value, scale, Some(&SourceInput::without_unit(value)))),
        );
        data.insert("scale".into(), Value::String(scale.into()));
        data.insert("recorded_at".into(), Value::String(at.utc.clone()));
        data.insert("input_timestamp".into(), at.receipt_value());
        data.insert("field_basis".into(), crate::json::to_value(&provider_basis()));
        if let Some(period) = period {
            data.insert("provider_reporting_periods".into(), Value::Array(vec![crate::json::to_value(period)]));
        }
        self.sink.understood(metric.to_string());
        self.sink.add(keyed_candidate(RecordType::ProviderScore, data, key)?)
    }

    /// A measured value, as a point measurement. A value that is not above
    /// zero is a missed reading and is left out, except a temperature
    /// deviation.
    #[allow(clippy::too_many_arguments)]
    pub fn point(
        &mut self,
        source_id: &str,
        key: &str,
        quantity: PointMeasurementType,
        value: f64,
        input: Option<SourceInput>,
        at: &At,
        period: Option<&ProviderReportingPeriod>,
    ) -> Result<()> {
        if !value.is_finite() || (value <= 0.0 && quantity != PointMeasurementType::TemperatureDeviation) {
            return Ok(());
        }
        let mut data = self.base(source_id);
        data.insert("quantity".into(), Value::String(quantity.as_str().into()));
        data.insert(
            "value".into(),
            crate::json::to_value(&source_value(round(value, 3), quantity.unit(), input.as_ref())),
        );
        data.insert("recorded_at".into(), Value::String(at.utc.clone()));
        data.insert("input_timestamp".into(), at.receipt_value());
        data.insert("field_basis".into(), crate::json::to_value(&provider_basis()));
        if let Some(period) = period {
            data.insert("provider_reporting_periods".into(), Value::Array(vec![crate::json::to_value(period)]));
        }
        self.sink.understood(quantity.as_str().to_string());
        self.sink.add(keyed_candidate(RecordType::PointMeasurement, data, key)?)
    }

    /// One reading through the day, such as heart rate or steps over a few
    /// minutes, as a measurement sample.
    #[allow(clippy::too_many_arguments)]
    pub fn sample(
        &mut self,
        source_id: &str,
        key: &str,
        quantity: SeriesQuantity,
        value: f64,
        input: Option<SourceInput>,
        at: &At,
        duration_ms: Option<u64>,
    ) -> Result<()> {
        if !value.is_finite() || value < 0.0 {
            return Ok(());
        }
        let mut data = self.base(source_id);
        data.insert("quantity".into(), Value::String(quantity.as_str().into()));
        data.insert(
            "value".into(),
            crate::json::to_value(&source_value(round(value, 3), quantity.unit(), input.as_ref())),
        );
        data.insert("recorded_at".into(), Value::String(at.utc.clone()));
        data.insert("input_timestamp".into(), at.receipt_value());
        data.insert("field_basis".into(), crate::json::to_value(&provider_basis()));
        if let Some(duration) = duration_ms {
            data.insert("duration_ms".into(), json!(duration));
        }
        self.sink.understood(quantity.as_str().to_string());
        self.sink.add(keyed_candidate(RecordType::MeasurementSample, data, key)?)
    }

    /// A value the athlete typed into the provider's app, under the manual
    /// source: the provider measured nothing (D45, the two-tier wall).
    pub fn entered(
        &mut self,
        key: &str,
        quantity: PointMeasurementType,
        value: f64,
        input: SourceInput,
        at: &At,
    ) -> Result<()> {
        if !value.is_finite() || value <= 0.0 {
            return Ok(());
        }
        let source_id = self.sink.manual_source();
        let mut data = self.base(&source_id);
        data.insert("quantity".into(), Value::String(quantity.as_str().into()));
        data.insert(
            "value".into(),
            crate::json::to_value(&source_value(round(value, 3), quantity.unit(), Some(&input))),
        );
        data.insert("recorded_at".into(), Value::String(at.utc.clone()));
        data.insert("input_timestamp".into(), at.receipt_value());
        data.insert(
            "field_basis".into(),
            crate::json::to_value(&FieldBasis { value: Some(ValueBasis::EnteredByHand), ..provider_basis() }),
        );
        self.sink.add(keyed_candidate(RecordType::PointMeasurement, data, key)?)
    }

    /// A sleep, built by the reader as JSON from `self.sleep_base`.
    pub fn sleep(&mut self, data: Map<String, Value>, key: &str) -> Result<String> {
        self.sink.begin_group(key.to_string());
        self.sink.add_with_id(keyed_candidate(RecordType::SleepSession, data, key)?)
    }

    /// The fields every sleep and workout starts with.
    pub fn session_base(&self, source_id: &str, start: &At, end: &At) -> Map<String, Value> {
        let mut data = self.base(source_id);
        data.insert("start_at".into(), Value::String(start.utc.clone()));
        data.insert("end_at".into(), Value::String(end.utc.clone()));
        data.insert("input_start_timestamp".into(), start.receipt_value());
        data.insert("input_end_timestamp".into(), end.receipt_value());
        data.insert("source_reported_summaries".into(), Value::Array(Vec::new()));
        data.insert("field_basis".into(), crate::json::to_value(&provider_basis()));
        data
    }

    /// A workout. Its sport and machine come from the provider's label.
    pub fn workout(
        &mut self,
        mut data: Map<String, Value>,
        key: &str,
        labels: Option<(Sport, Machine)>,
    ) -> Result<String> {
        if data.contains_key("activity_type") {
            if let Some(Value::Object(basis)) = data.get_mut("field_basis") {
                basis.insert("activity_type".into(), Value::String("provider_label".into()));
            }
        }
        super::labels::fill(&mut data, labels);
        self.sink.begin_group(key.to_string());
        self.sink.add_with_id(keyed_candidate(RecordType::WorkoutSession, data, key)?)
    }

    /// A series of readings during a workout, as a device recording. `start`
    /// is the instant offset 0 stands for.
    #[allow(clippy::too_many_arguments)]
    pub fn recording(
        &mut self,
        source_id: &str,
        workout: (&str, &str),
        quantity: RecordingQuantity,
        unit: &str,
        kind: ReadingKind,
        start: &At,
        readings: Vec<Reading>,
    ) -> Result<()> {
        let (workout_key, workout_id) = workout;
        if readings.is_empty() {
            return Ok(());
        }
        let mut data = json!({
            "source_id": source_id,
            "received_at": self.received_at(),
            "received_at_basis": "connector_received_time",
            "field_basis": { "value": "provider" },
            "quantity": quantity.as_str(),
            "unit": unit,
            "reading_kind": kind.as_str(),
            "start_at": start.utc,
            "end_at": start.utc,
            "input_start_timestamp": start.receipt_value(),
            "window_ms": 1000,
            "reading_count": 0,
            "workout_session_id": workout_id,
            "blocks": [],
        });
        if let Value::Object(map) = &mut data {
            map.retain(|_, value| !value.is_null());
        }
        let RecordData::DeviceRecording(mut recording) = RecordData::decode(RecordType::DeviceRecording, &data)? else {
            unreachable!("a device recording decodes as one")
        };
        recording.fill_from_readings(&readings);
        self.sink.understood(quantity.as_str().to_string());
        let key = format!("{workout_key}:recording:{}", quantity.as_str());
        self.sink.add(
            Candidate::new(RecordData::DeviceRecording(recording), MatchKey::literal(key), Section::Sample)
                .with_readings(readings),
        )
    }

    /// A setting the provider's device or app holds, such as a maximum heart
    /// rate or a threshold, as an intensity reference with `basis: device`.
    /// It is written only when the setting changed, and a maximum heart rate
    /// never replaces one from a test, the recordings, or a person (D303,
    /// D321). `at` is when the setting was read or last changed.
    pub fn setting(&mut self, key: &str, quantity: IntensityQuantity, value: f64, at: &At, note: &str) -> Result<()> {
        if !value.is_finite() || value <= 0.0 {
            return Ok(());
        }
        let data = json!({
            "authorship": {
                "author": {
                    "author_type": "tool",
                    "tool": "ath",
                    "tool_version": crate::model::package::ATHLETIC_STANDARD_VERSION,
                    "calculation_version": SETTINGS_VERSION,
                },
                "authored_at": self.received_at(),
                "evidence": [],
                "content_version": 1,
                "status": "active",
            },
            "quantity": quantity.as_str(),
            "value": value,
            "unit": quantity.unit(),
            "effective_date": &at.utc[..10],
            "basis": "device",
            "method": format!("{}_settings", self.connection.id.as_str()),
            "note": note,
        });
        let record = RecordData::decode(RecordType::IntensityReference, &data)?;
        self.sink.understood(quantity.as_str().to_string());
        self.sink.add(
            Candidate::new(record, MatchKey::literal(key.to_string()), Section::Report)
                .with_rule(CandidateRule::DeviceSetting { at: at.utc.clone() }),
        )
    }

    /// Note a fixed sentence about something the page could not store.
    pub fn leave_out(&mut self, line: impl Into<String>) {
        self.sink.leave_out(line);
    }
}

/// The `calculation_version` of a setting `ath` copies from a provider.
const SETTINGS_VERSION: &str = "connect-settings/1";

/// A JSON value as an object.
pub fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// `value` rounded to `places` decimal places.
pub fn round(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round() / scale
}

/// A number field, read from a number or from numeric text.
pub fn number(value: &Value, field: &str) -> Option<f64> {
    match value.get(field)? {
        Value::Number(number) => number.as_f64().filter(|number| number.is_finite()),
        Value::String(text) => text.trim().parse::<f64>().ok().filter(|number| number.is_finite()),
        _ => None,
    }
}

/// A number at a JSON pointer, such as `/score/strain`.
pub fn number_at(value: &Value, pointer: &str) -> Option<f64> {
    value.pointer(pointer).and_then(|found| match found {
        Value::Number(number) => number.as_f64().filter(|number| number.is_finite()),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    })
}

/// A text field.
pub fn text<'v>(value: &'v Value, field: &str) -> Option<&'v str> {
    value.get(field).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

/// An ID field as text: a string as written, a number as written.
pub fn id(value: &Value, field: &str) -> Option<String> {
    match value.get(field)? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The fields of `item` not in `mapped`, kept under their own names on a
/// record. Each is noted as preserved.
pub fn supplied(sink: &mut CandidateSink<'_>, item: &Value, mapped: &[&str]) -> Option<Value> {
    let fields: Map<String, Value> = item
        .as_object()?
        .iter()
        .filter(|(key, value)| {
            !mapped.contains(&key.as_str()) && !value.is_null() && !key.is_empty() && *key != "__proto__"
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    for key in fields.keys() {
        sink.preserved(key.clone());
    }
    (!fields.is_empty()).then_some(Value::Object(fields))
}

/// A sleep session's stage minutes from seconds the provider reported. A
/// stage the provider left out stays out; it is not zero.
pub fn stage_minutes(stages: &[(&str, Option<f64>)]) -> Option<Value> {
    let map: Map<String, Value> = stages
        .iter()
        .filter_map(|(name, seconds)| {
            let seconds = (*seconds)?;
            (seconds.is_finite() && seconds >= 0.0).then(|| ((*name).to_string(), json!(round(seconds / 60.0, 2))))
        })
        .collect();
    (!map.is_empty()).then_some(Value::Object(map))
}

/// Refuse a page that names another provider or kind than its reader.
pub fn check_page(page: &athleticstandard_connect::Page, connection: &Connection) -> Result<()> {
    if page.provider != connection.id {
        return Err(Error::other(format!("a {} page was given to the {} reader", page.provider, connection.id)));
    }
    Ok(())
}

/// A reading at `offset_ms` with a number value.
pub fn reading(offset_ms: i64, value: f64) -> Reading {
    Reading { offset_ms: offset_ms.max(0) as u64, value: ReadingValue::Number(value), duration_ms: None }
}

/// Text for a UTC instant in milliseconds.
pub fn utc_text(millis: i64) -> String {
    format_millis(millis)
}

/// One total a provider reported on a workout or a sleep, under its
/// standard name, with the value and unit the provider wrote.
pub fn total(name: &str, value: f64, unit: &str, input: Option<SourceInput>) -> Value {
    let value = source_value(round(value, 3), unit, input.as_ref());
    let mut entry = Map::new();
    entry.insert("summary_type".into(), Value::String(name.into()));
    if let Value::Object(fields) = crate::json::to_value(&value) {
        entry.extend(fields);
    }
    Value::Object(entry)
}

/// Seconds in an ISO 8601 duration such as `PT1H2M3.5S` or `P1DT2H`.
pub fn iso_duration_seconds(text: &str) -> Option<f64> {
    let rest = text.trim().strip_prefix('P')?;
    let (days, time) = match rest.split_once('T') {
        Some((days, time)) => (days, time),
        None => (rest, ""),
    };
    let mut seconds = 0.0;
    let mut read = |part: &str, units: &[(char, f64)]| -> Option<()> {
        let mut number = String::new();
        for character in part.chars() {
            if character.is_ascii_digit() || character == '.' {
                number.push(character);
                continue;
            }
            let (_, scale) = units.iter().find(|(unit, _)| *unit == character)?;
            seconds += number.parse::<f64>().ok()? * scale;
            number.clear();
        }
        number.is_empty().then_some(())
    };
    read(days, &[('W', 604_800.0), ('D', 86_400.0)])?;
    read(time, &[('H', 3_600.0), ('M', 60.0), ('S', 1.0)])?;
    Some(seconds)
}

/// The first number among `fields`.
pub fn first_number(value: &Value, fields: &[&str]) -> Option<f64> {
    fields.iter().find_map(|field| number(value, field))
}

/// A time the provider wrote as milliseconds since 1970, as seconds since
/// 1970, or as text. Text without a zone is read as UTC, so this is only for
/// fields the provider documents as UTC, such as Garmin's GMT fields.
pub fn when(value: &Value, field: &str) -> Option<At> {
    match value.get(field)? {
        Value::Number(number) => {
            let raw = number.as_f64()?;
            let millis = if raw.abs() >= 1.0e11 { raw } else { raw * 1000.0 };
            At::epoch_millis(millis.round() as i64, None, &number.to_string())
        }
        Value::String(text) => At::text(text).or_else(|| At::utc_without_zone(text)),
        _ => None,
    }
}
