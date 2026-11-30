//! `ath calculate`: the eight named range calculations.
//!
//! Each calculation reads typed rows, never the complete stored JSON, except
//! for summaries a session reported, which live only in its JSON. Rules:
//!
//! - Manual sources never enter a device calculation.
//! - Sources are never pooled. Each result is per source, or names the two
//!   sources it compares.
//! - One request names one quantity, so RMSSD and SDNN, the temperature
//!   signals, and the distance types stay apart. Mixed units are refused.
//! - A provider period is never turned into a calendar day.
//! - More than 100,000 inputs is refused. The receipt lists at most 1,000
//!   input references and says when it was shortened; the arithmetic always
//!   uses every accepted input.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;

use super::definition::shipped_method;
use super::reader::{CalculationReader, InputRequest, PeriodRequest, RangeInput as Input};
use super::record::parse_millis;
use crate::calendar::{resolve_calendar_range_with, CalendarRangeRequest};
use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::model::{point_measurement_unit, series_quantity_unit, EvidenceReference, PointMeasurementType};
use crate::model::{ProviderReportingPeriodType, SeriesQuantity};

/// `ath-runtime-v2` adds daily means, trend precision, paired source days,
/// a correlation minimum, and drift sample counts (D244).
pub const CALCULATION_VERSION: &str = "ath-runtime-v2";
/// A correlation needs at least this many paired days (D244).
pub const MINIMUM_CORRELATION_DAYS: usize = 3;
/// A calculation that matches more inputs than this is refused.
pub const MAX_RUNTIME_INPUTS: usize = 100_000;
/// A receipt lists at most this many input references.
pub const MAX_RECEIPT_REFERENCES: usize = 1_000;

macro_rules! named_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $($variant:ident = $text:literal),* $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
        $(#[$meta])*
        pub enum $name { $($variant),* }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),*];

            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),* }
            }

            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some($name::$variant),)* _ => None }
            }

            /// Every name, joined with `, `.
            pub fn names() -> String {
                Self::ALL.iter().map(|item| item.as_str()).collect::<Vec<_>>().join(", ")
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }
    };
}

named_enum! {
    /// A named range calculation.
    #[cfg_attr(feature = "uniffi", uniffi(name = "CalculationOperation"))]
    pub enum Operation {
        Summary = "summary",
        Baseline = "baseline",
        Trend = "trend",
        Coverage = "coverage",
        CompareSources = "compare-sources",
        Correlation = "correlation",
        WorkoutDrift = "workout-drift",
        ProviderPeriodSummary = "provider-period-summary",
    }
}

named_enum! {
    /// Which typed rows a calculation reads.
    #[cfg_attr(feature = "uniffi", uniffi(name = "CalculationRecordKind"))]
    pub enum RecordKind {
        Measurement = "measurement",
        ProviderScore = "provider-score",
        ProviderSummary = "provider-summary",
        SessionSummary = "session-summary",
    }
}

named_enum! {
    /// Calendar grouping for summary and baseline.
    #[cfg_attr(feature = "uniffi", uniffi(name = "CalculationGroup"))]
    pub enum Group {
        None = "none",
        Day = "day",
        Week = "week",
        Month = "month",
    }
}

/// A range calculation request.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "uniffi", uniffi(name = "RangeRequest"))]
pub struct CalculateOptions {
    pub operation: Operation,
    /// A measurement quantity, provider metric, or summary type.
    pub quantity: String,
    pub record_kind: RecordKind,
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub provider_period_type: Option<ProviderReportingPeriodType>,
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub source_id: Option<String>,
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub compare_source_id: Option<String>,
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub other_quantity: Option<String>,
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub workout_session_id: Option<String>,
    /// A calendar day (`YYYY-MM-DD`) or an exact UTC instant.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub from: Option<String>,
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub to: Option<String>,
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub time_zone: Option<String>,
    pub group: Group,
}

impl CalculateOptions {
    pub fn new(operation: Operation, quantity: impl Into<String>) -> Self {
        CalculateOptions {
            operation,
            quantity: quantity.into(),
            record_kind: RecordKind::Measurement,
            provider_period_type: None,
            source_id: None,
            compare_source_id: None,
            other_quantity: None,
            workout_session_id: None,
            from: None,
            to: None,
            time_zone: None,
            group: Group::None,
        }
    }
}

/// The window a receipt reports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReceiptRange {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

/// The records a calculation used.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReceiptInput {
    pub record_count: u64,
    /// The exact record revisions used, in input order, at most 1,000.
    pub record_references: Vec<EvidenceReference>,
    /// True when `record_references` was shortened to the receipt limit.
    pub references_truncated: bool,
}

/// Count, minimum, maximum, mean, sum, and population standard deviation.
/// The mean, sum, and deviation are rounded to four decimal places.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct NumericSummary {
    pub count: u64,
    pub minimum: f64,
    pub maximum: f64,
    pub mean: f64,
    pub sum: f64,
    pub standard_deviation: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct GroupSummary {
    pub period: String,
    #[serde(flatten)]
    pub summary: NumericSummary,
}

/// A baseline of calendar-day means, so a source that reads many times a day
/// does not outweigh one that reads once (D244).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct DailySummary {
    pub time_zone: String,
    pub days: u64,
    pub mean: f64,
    pub standard_deviation: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(untagged)]
pub enum SourceSummary {
    Whole {
        source_id: String,
        #[serde(flatten)]
        summary: NumericSummary,
        #[serde(skip_serializing_if = "Option::is_none")]
        daily: Option<DailySummary>,
    },
    Grouped {
        source_id: String,
        groups: Vec<GroupSummary>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SourceTrend {
    pub source_id: String,
    pub count: u64,
    pub slope_per_day: f64,
    pub first_value: f64,
    pub last_value: f64,
    /// Days from the first to the last input.
    pub days_spanned: f64,
    /// The ordinary least-squares standard error of the slope. Null with fewer
    /// than three inputs.
    pub slope_standard_error: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SourceCoverage {
    pub source_id: String,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
    pub days_expected: u64,
    pub days_present: u64,
    pub missing_dates: Vec<String>,
    /// `days_present / days_expected`.
    pub coverage_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct NamedSummary {
    pub source_id: String,
    #[serde(flatten)]
    pub summary: NumericSummary,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CompareSourcesResult {
    pub source: NamedSummary,
    pub comparison_source: NamedSummary,
    pub mean_difference: f64,
    /// The mean of daily differences on days both sources read, when a time
    /// zone is known (D244).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paired: Option<PairedComparison>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PairedComparison {
    pub time_zone: String,
    pub days: u64,
    /// Null when no day has both sources.
    pub mean_difference: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CorrelationResult {
    pub other_quantity: String,
    pub paired_day_count: u64,
    /// Null when fewer than three days pair or a side does not vary.
    pub correlation: Option<f64>,
    pub paired_dates: Vec<String>,
    /// Why the correlation is null.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(untagged)]
pub enum SourceDrift {
    Available {
        source_id: String,
        available: bool,
        first_half_mean: f64,
        second_half_mean: f64,
        change: f64,
        change_percentage: f64,
        first_half_count: u64,
        second_half_count: u64,
    },
    Unavailable {
        source_id: String,
        available: bool,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct WorkoutDriftResult {
    pub workout_session_id: String,
    pub sources: Vec<SourceDrift>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PeriodSummary {
    /// The provider period exactly as stored.
    pub provider_period: crate::json::JsonValue,
    #[serde(flatten)]
    pub summary: NumericSummary,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SourcePeriods {
    pub source_id: String,
    pub periods: Vec<PeriodSummary>,
}

/// The operation-specific part of a receipt.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(untagged)]
pub enum CalculationResult {
    Summaries(Vec<SourceSummary>),
    Trends(Vec<SourceTrend>),
    Coverage(Vec<SourceCoverage>),
    CompareSources(CompareSourcesResult),
    Correlation(CorrelationResult),
    WorkoutDrift(WorkoutDriftResult),
    ProviderPeriods(Vec<SourcePeriods>),
}

/// The `ath calculate --json` receipt.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalculationReceipt {
    pub calculation_version: String,
    pub operation: Operation,
    pub record_kind: RecordKind,
    pub method: String,
    pub quantity: String,
    pub unit: String,
    pub range: ReceiptRange,
    pub sources: Vec<String>,
    pub input: ReceiptInput,
    pub exclusions: Vec<String>,
    pub result: CalculationResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_period_type: Option<ProviderReportingPeriodType>,
}

/// The fully resolved request the arithmetic runs on.
struct Request<'a> {
    options: &'a CalculateOptions,
    from: Option<String>,
    to: Option<String>,
    time_zone: Option<String>,
    expected_unit: Option<&'static str>,
    expected_other_unit: Option<&'static str>,
    method: String,
}

impl Request<'_> {
    fn range(&self) -> ReceiptRange {
        ReceiptRange { from: self.from.clone(), to: self.to.clone(), time_zone: self.time_zone.clone() }
    }

    fn time_zone(&self) -> Result<&str> {
        self.time_zone.as_deref().ok_or_else(|| Error::other("missing time_zone"))
    }

    fn method_or(&self, fallback: &str) -> String {
        if self.method.is_empty() {
            fallback.to_string()
        } else {
            self.method.clone()
        }
    }
}

/// The standard unit of a point or series quantity, or the published refusal.
pub fn known_measurement_unit(quantity: &str) -> Result<&'static str> {
    point_measurement_unit(quantity).or_else(|| series_quantity_unit(quantity)).ok_or_else(|| {
        let mut names: Vec<&str> = PointMeasurementType::ALL.iter().map(|item| item.as_str()).collect();
        for item in SeriesQuantity::ALL {
            if !names.contains(&item.as_str()) {
                names.push(item.as_str());
            }
        }
        Error::other(format!("Unknown quantity '{quantity}'. Known quantities: {}", names.join(", ")))
    })
}

/// Run a named range calculation on what `reader` holds. Reading never
/// writes athlete data. Every input comes from the one reader.
pub fn calculate<R: CalculationReader>(reader: &R, options: &CalculateOptions) -> Result<CalculationReceipt, R::Error> {
    let operation = options.operation;
    let kind = options.record_kind;
    let period_summary = operation == Operation::ProviderPeriodSummary;
    if !period_summary && kind == RecordKind::SessionSummary {
        return Err(Error::other("session-summary records require the provider-period-summary operation").into());
    }
    if period_summary && options.provider_period_type.is_none() {
        return Err(Error::other("provider-period-summary needs --period-type <provider-period-type>").into());
    }
    if options.provider_period_type.is_some() && !period_summary {
        return Err(Error::other("--period-type is used only with provider-period-summary").into());
    }
    if operation == Operation::WorkoutDrift && options.workout_session_id.is_none() {
        return Err(Error::other("workout-drift needs --session <workout-session-id>").into());
    }
    if operation == Operation::CompareSources && (options.source_id.is_none() || options.compare_source_id.is_none()) {
        return Err(Error::other("compare-sources needs --source and --compare-source").into());
    }
    if operation == Operation::Correlation && options.other_quantity.is_none() {
        return Err(Error::other("correlation needs --other-quantity").into());
    }
    let needs_calendar = !period_summary
        && operation != Operation::WorkoutDrift
        && (options.group != Group::None || operation == Operation::Coverage || operation == Operation::Correlation);
    let (from, to, time_zone) = if needs_calendar {
        let range = resolve_calendar_range_with(
            &CalendarRangeRequest {
                from: options.from.clone(),
                to: options.to.clone(),
                time_zone: options.time_zone.clone(),
                raw: false,
            },
            || reader.saved_time_zone(),
        )?;
        (range.from, range.to, range.time_zone.or_else(|| options.time_zone.clone()))
    } else {
        // Without calendar days the bounds are compared as given.
        (options.from.clone(), options.to.clone(), options.time_zone.clone())
    };
    let expected_unit = if !period_summary && kind == RecordKind::Measurement {
        Some(known_measurement_unit(&options.quantity)?)
    } else {
        None
    };
    let expected_other_unit = match &options.other_quantity {
        Some(other) if kind == RecordKind::Measurement => Some(known_measurement_unit(other)?),
        _ => None,
    };
    let request = Request {
        options,
        from,
        to,
        time_zone,
        expected_unit,
        expected_other_unit,
        method: shipped_method(operation.as_str()),
    };
    run(reader, &request)
}

fn run<R: CalculationReader>(reader: &R, request: &Request<'_>) -> Result<CalculationReceipt, R::Error> {
    let options = request.options;
    let quantity = options.quantity.as_str();
    let kind = options.record_kind;
    if let Some(period_type) = options.provider_period_type {
        let inputs = read_period(reader, request, quantity, period_type)?;
        if inputs.is_empty() {
            return Err(Error::other(format!(
                "No current {} {quantity} records matched {}",
                kind.as_str(),
                period_type.as_str()
            ))
            .into());
        }
        let unit = one_unit(&inputs, None)?;
        let method = request.method_or(
            "count, minimum, maximum, mean, and sum per exact provider period and source; no calendar boundary conversion",
        );
        return Ok(receipt(
            request,
            unit,
            &inputs,
            request.range(),
            method,
            CalculationResult::ProviderPeriods(period_summaries(&inputs)),
            &[
                "manual sources excluded",
                &format!("records without {} excluded", period_type.as_str()),
                "provider periods were not converted to calendar days",
            ],
        ));
    }
    if options.operation == Operation::WorkoutDrift {
        return workout_drift(reader, request);
    }
    let inputs = read_inputs(reader, request, quantity, options.source_id.as_deref(), None)?;
    if inputs.is_empty() {
        return Err(Error::other(format!(
            "No current {} {quantity} records with an instant matched. Date-only records require provider-period-summary.",
            kind.as_str()
        )).into());
    }
    let unit = one_unit(&inputs, request.expected_unit)?;
    let manual = ["manual sources excluded"];
    match options.operation {
        Operation::Summary | Operation::Baseline => {
            let mut result = Vec::new();
            let daily_zone = if options.operation == Operation::Baseline && options.group == Group::None {
                day_zone(reader, request)?
            } else {
                None
            };
            for (source_id, values) in by_source(&inputs) {
                if options.group == Group::None {
                    let numbers: Vec<f64> = values.iter().map(|input| input.value).collect();
                    let daily = match &daily_zone {
                        Some(zone) => Some(daily_summary(&values, zone)?),
                        None => None,
                    };
                    result.push(SourceSummary::Whole { source_id, summary: summarize(&numbers), daily });
                } else {
                    result.push(SourceSummary::Grouped {
                        source_id,
                        groups: grouped(&values, options.group, request.time_zone()?)?,
                    });
                }
            }
            let method = if options.operation == Operation::Baseline {
                request.method_or("population mean and population standard deviation per source")
            } else if options.group == Group::None {
                request.method_or("count, minimum, maximum, mean, and sum per source")
            } else {
                format!("{} calendar groups per source", options.group.as_str())
            };
            let no_zone = "no daily-mean summary: it needs --timezone or a default time zone in the athlete profile";
            let exclusions: &[&str] =
                if options.operation == Operation::Baseline && options.group == Group::None && daily_zone.is_none() {
                    &["manual sources excluded", no_zone]
                } else {
                    &manual
                };
            Ok(receipt(
                request,
                unit,
                &inputs,
                request.range(),
                method,
                CalculationResult::Summaries(result),
                exclusions,
            ))
        }
        Operation::Trend => {
            let result = by_source(&inputs)
                .into_iter()
                .map(|(source_id, values)| trend(source_id, &values))
                .collect::<Result<Vec<_>>>()?;
            let method = request
                .method_or("ordinary least-squares slope against elapsed days, calculated separately per source");
            Ok(receipt(request, unit, &inputs, request.range(), method, CalculationResult::Trends(result), &manual))
        }
        Operation::Coverage => Ok(coverage(request, unit, &inputs)?),
        Operation::CompareSources => compare_sources(reader, request, unit, inputs),
        Operation::Correlation => correlate(reader, request, unit, inputs),
        Operation::WorkoutDrift | Operation::ProviderPeriodSummary => {
            Err(Error::other(format!("Unsupported calculation operation: {}", options.operation.as_str())).into())
        }
    }
}

fn workout_drift<R: CalculationReader>(reader: &R, request: &Request<'_>) -> Result<CalculationReceipt, R::Error> {
    let options = request.options;
    let session_id = options.workout_session_id.clone().unwrap_or_default();
    let not_a_session = || Error::other(format!("{session_id} is not a current workout session"));
    let Some(session) = reader.current_record(&session_id)? else {
        return Err(not_a_session().into());
    };
    if session.record_type != "workout_session" {
        return Err(not_a_session().into());
    }
    let data = session.data;
    let start = data.get("start_at").and_then(Value::as_str).unwrap_or("").to_string();
    let end = data.get("end_at").and_then(Value::as_str).unwrap_or("").to_string();
    let window = (Some(start.clone()), Some(end.clone()));
    let inputs = read_inputs(reader, request, &options.quantity, options.source_id.as_deref(), Some(window))?;
    if inputs.len() < 2 {
        return Err(Error::other("workout-drift needs at least two samples inside the session").into());
    }
    let unit = one_unit(&inputs, request.expected_unit)?;
    let start_ms = parse_ms(&start);
    let end_ms = parse_ms(&end);
    let midpoint = start_ms + (end_ms - start_ms) / 2;
    let sources = by_source(&inputs)
        .into_iter()
        .map(|(source_id, values)| {
            let first: Vec<f64> = values
                .iter()
                .filter(|input| parse_ms(&input.recorded_at) < midpoint)
                .map(|input| input.value)
                .collect();
            let second: Vec<f64> = values
                .iter()
                .filter(|input| parse_ms(&input.recorded_at) >= midpoint)
                .map(|input| input.value)
                .collect();
            if first.is_empty() || second.is_empty() {
                return SourceDrift::Unavailable {
                    source_id,
                    available: false,
                    reason: ("one half has no samples").to_string(),
                };
            }
            let first_mean = summarize(&first).mean;
            let second_mean = summarize(&second).mean;
            SourceDrift::Available {
                source_id,
                available: true,
                first_half_mean: first_mean,
                second_half_mean: second_mean,
                change: round4(second_mean - first_mean),
                change_percentage: round4(((second_mean - first_mean) / first_mean) * 100.0),
                first_half_count: first.len() as u64,
                second_half_count: second.len() as u64,
            }
        })
        .collect();
    let range = ReceiptRange { from: Some(start), to: Some(end), time_zone: None };
    let method = request.method_or("difference between means in equal-duration first and second workout halves");
    Ok(receipt(
        request,
        unit,
        &inputs,
        range,
        method,
        CalculationResult::WorkoutDrift(WorkoutDriftResult { workout_session_id: session_id, sources }),
        &["manual sources excluded", "samples outside the workout session excluded"],
    ))
}

fn coverage(request: &Request<'_>, unit: String, inputs: &[Input]) -> Result<CalculationReceipt> {
    let zone = request.time_zone()?;
    let options = request.options;
    let first_ten = |value: &Option<String>| value.as_ref().map(|text| text.chars().take(10).collect::<String>());
    let from = first_ten(&options.from.clone().or_else(|| request.from.clone()));
    let to = first_ten(&options.to.clone().or_else(|| request.to.clone()));
    let result = by_source(inputs)
        .into_iter()
        .map(|(source_id, values)| {
            let mut present =
                values.iter().map(|input| calendar_date(&input.recorded_at, zone)).collect::<Result<Vec<_>>>()?;
            present.sort();
            present.dedup();
            let start = from.clone().unwrap_or_else(|| present.first().cloned().unwrap_or_default());
            let end = to.clone().unwrap_or_else(|| present.last().cloned().unwrap_or_default());
            let expected = calendar_dates(&start, &end);
            let present_set: BTreeSet<&String> = present.iter().collect();
            let missing = expected.iter().filter(|date| !present_set.contains(date)).cloned().collect();
            let ratio = if expected.is_empty() { 0.0 } else { round4(present.len() as f64 / expected.len() as f64) };
            Ok(SourceCoverage {
                source_id,
                first_date: expected.first().cloned(),
                last_date: expected.last().cloned(),
                days_expected: expected.len() as u64,
                days_present: present.len() as u64,
                missing_dates: missing,
                coverage_ratio: ratio,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(receipt(
        request,
        unit,
        inputs,
        request.range(),
        "calendar dates containing at least one record, calculated separately per source".into(),
        CalculationResult::Coverage(result),
        &["manual sources excluded"],
    ))
}

fn compare_sources<R: CalculationReader>(
    reader: &R,
    request: &Request<'_>,
    unit: String,
    mut inputs: Vec<Input>,
) -> Result<CalculationReceipt, R::Error> {
    let options = request.options;
    let source_id = options.source_id.clone().unwrap_or_default();
    let compare_id = options.compare_source_id.clone().unwrap_or_default();
    let other = read_inputs(reader, request, &options.quantity, Some(&compare_id), None)?;
    if other.is_empty() {
        return Err(Error::other(format!("No {} records matched --compare-source", options.quantity)).into());
    }
    one_unit(&other, Some(&unit)).or_else(|_| one_unit(&other, request.expected_unit))?;
    let left = summarize(&inputs.iter().map(|input| input.value).collect::<Vec<_>>());
    let right = summarize(&other.iter().map(|input| input.value).collect::<Vec<_>>());
    let paired = match day_zone(reader, request)? {
        Some(zone) => {
            let left_days = daily_means(&inputs, &zone)?;
            let right_days = daily_means(&other, &zone)?;
            let differences: Vec<f64> =
                left_days.iter().filter_map(|(date, value)| right_days.get(date).map(|other| value - other)).collect();
            Some(PairedComparison {
                time_zone: zone,
                days: differences.len() as u64,
                mean_difference: (!differences.is_empty())
                    .then(|| round4(differences.iter().sum::<f64>() / differences.len() as f64)),
            })
        }
        None => None,
    };
    inputs.extend(other);
    let difference = round4(left.mean - right.mean);
    Ok(receipt(
        request,
        unit,
        &inputs,
        request.range(),
        "separate source summaries and difference between their means".into(),
        CalculationResult::CompareSources(CompareSourcesResult {
            source: NamedSummary { source_id, summary: left },
            comparison_source: NamedSummary { source_id: compare_id, summary: right },
            mean_difference: difference,
            paired,
        }),
        &["manual sources excluded", "records are not paired by timestamp"],
    ))
}

fn correlate<R: CalculationReader>(
    reader: &R,
    request: &Request<'_>,
    unit: String,
    mut inputs: Vec<Input>,
) -> Result<CalculationReceipt, R::Error> {
    let options = request.options;
    let other_quantity = options.other_quantity.clone().unwrap_or_default();
    let zone = request.time_zone()?;
    let other_source = options.compare_source_id.as_deref().or(options.source_id.as_deref());
    let other = read_inputs(reader, request, &other_quantity, other_source, None)?;
    one_unit(&other, request.expected_other_unit)?;
    let left = daily_means(&inputs, zone)?;
    let right = daily_means(&other, zone)?;
    let dates: Vec<String> = left.keys().filter(|date| right.contains_key(*date)).cloned().collect();
    inputs.extend(other);
    let correlation = if dates.len() >= MINIMUM_CORRELATION_DAYS {
        pearson(
            &dates.iter().map(|date| left[date]).collect::<Vec<_>>(),
            &dates.iter().map(|date| right[date]).collect::<Vec<_>>(),
        )
    } else {
        None
    };
    let reason = match correlation {
        Some(_) => None,
        None if dates.len() < MINIMUM_CORRELATION_DAYS => {
            Some(format!("{} paired days; a correlation needs at least {MINIMUM_CORRELATION_DAYS}", dates.len()))
        }
        None => Some("one quantity does not vary on the paired days".to_string()),
    };
    Ok(receipt(
        request,
        unit,
        &inputs,
        request.range(),
        "Pearson correlation of same-calendar-day means".into(),
        CalculationResult::Correlation(CorrelationResult {
            other_quantity,
            paired_day_count: dates.len() as u64,
            correlation,
            paired_dates: dates,
            reason,
        }),
        &["manual sources excluded", "days missing either quantity excluded"],
    ))
}

/// Current, non-manual rows with an instant, ordered by source, time, and ID.
fn read_inputs<R: CalculationReader>(
    reader: &R,
    request: &Request<'_>,
    quantity: &str,
    source: Option<&str>,
    window: Option<(Option<String>, Option<String>)>,
) -> Result<Vec<Input>, R::Error> {
    let (from, to) = window.unwrap_or_else(|| (request.from.clone(), request.to.clone()));
    let rows = reader.range_inputs(&InputRequest {
        record_kind: request.options.record_kind,
        quantity,
        source_id: source,
        from: from.as_deref(),
        to: to.as_deref(),
        limit: MAX_RUNTIME_INPUTS + 1,
    })?;
    refuse_too_many(rows.len())?;
    reader.after_inputs_read()?;
    Ok(rows)
}

/// The published refusal for more than `MAX_RUNTIME_INPUTS` inputs.
pub fn refuse_too_many(count: usize) -> Result<()> {
    if count > MAX_RUNTIME_INPUTS {
        return Err(Error::refused(format!(
            "Calculation matched more than {MAX_RUNTIME_INPUTS} records. Narrow --from and --to."
        )));
    }
    Ok(())
}

/// Current, non-manual rows that carry the requested provider period type.
fn read_period<R: CalculationReader>(
    reader: &R,
    request: &Request<'_>,
    quantity: &str,
    period_type: ProviderReportingPeriodType,
) -> Result<Vec<Input>, R::Error> {
    let mut rows = reader.period_inputs(&PeriodRequest {
        record_kind: request.options.record_kind,
        quantity,
        period_type,
        source_id: request.options.source_id.as_deref(),
        from: request.from.as_deref(),
        to: request.to.as_deref(),
        limit: MAX_RUNTIME_INPUTS + 1,
    })?;
    refuse_too_many(rows.len())?;
    for row in &mut rows {
        row.recorded_at = row.period.as_ref().map(period_sort).unwrap_or_default();
    }
    Ok(rows)
}

fn summarize(values: &[f64]) -> NumericSummary {
    let count = values.len() as f64;
    let sum = values.iter().sum::<f64>();
    let mean = sum / count;
    let variance = values.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / count;
    NumericSummary {
        count: values.len() as u64,
        minimum: values.iter().copied().fold(f64::INFINITY, f64::min),
        maximum: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        mean: round4(mean),
        sum: round4(sum),
        standard_deviation: round4(variance.sqrt()),
    }
}

fn trend(source_id: String, inputs: &[&Input]) -> Result<SourceTrend> {
    if inputs.len() < 2 {
        return Err(Error::other("A trend needs at least two inputs"));
    }
    let start = parse_ms(&inputs[0].recorded_at);
    let points: Vec<(f64, f64)> = inputs
        .iter()
        .map(|input| ((parse_ms(&input.recorded_at) - start) as f64 / 86_400_000.0, input.value))
        .collect();
    let x_mean = points.iter().map(|point| point.0).sum::<f64>() / points.len() as f64;
    let y_mean = points.iter().map(|point| point.1).sum::<f64>() / points.len() as f64;
    let numerator = points.iter().map(|point| (point.0 - x_mean) * (point.1 - y_mean)).sum::<f64>();
    let denominator = points.iter().map(|point| (point.0 - x_mean).powi(2)).sum::<f64>();
    if denominator == 0.0 {
        return Err(Error::other("A trend needs inputs at more than one instant"));
    }
    let slope = numerator / denominator;
    let intercept = y_mean - slope * x_mean;
    let standard_error = (points.len() > 2).then(|| {
        let residuals = points.iter().map(|point| (point.1 - intercept - slope * point.0).powi(2)).sum::<f64>();
        round4((residuals / (points.len() - 2) as f64 / denominator).sqrt())
    });
    Ok(SourceTrend {
        source_id,
        count: points.len() as u64,
        slope_per_day: round4(slope),
        first_value: inputs[0].value,
        last_value: inputs[inputs.len() - 1].value,
        days_spanned: round4(points[points.len() - 1].0 - points[0].0),
        slope_standard_error: standard_error,
    })
}

/// A period's grouping key, the stored period, and its values.
type PeriodGroup = (String, Value, Vec<f64>);

fn period_summaries(inputs: &[Input]) -> Vec<SourcePeriods> {
    let mut sources: Vec<(String, Vec<PeriodGroup>)> = Vec::new();
    for input in inputs {
        let period = input.period.clone().unwrap_or(Value::Null);
        let field = |name: &str| period.get(name).cloned().unwrap_or(Value::Null);
        let key = json::to_string(&Value::Array(vec![
            field("provider_period_id"),
            field("provider_date"),
            field("start_at"),
            field("end_at"),
        ]));
        match sources.iter_mut().find(|group| group.0 == input.source_id) {
            Some(group) => match group.1.iter_mut().find(|item| item.0 == key) {
                Some(period_group) => period_group.2.push(input.value),
                None => group.1.push((key, period, vec![input.value])),
            },
            None => sources.push((input.source_id.clone(), vec![(key, period, vec![input.value])])),
        }
    }
    sources.sort_by(|left, right| left.0.cmp(&right.0));
    sources
        .into_iter()
        .map(|(source_id, mut periods)| {
            periods.sort_by_key(|item| period_sort(&item.1));
            SourcePeriods {
                source_id,
                periods: periods
                    .into_iter()
                    .map(|(_, period, values)| PeriodSummary {
                        provider_period: period.into(),
                        summary: summarize(&values),
                    })
                    .collect(),
            }
        })
        .collect()
}

fn by_source(inputs: &[Input]) -> Vec<(String, Vec<&Input>)> {
    let mut groups: Vec<(String, Vec<&Input>)> = Vec::new();
    for input in inputs {
        match groups.iter_mut().find(|group| group.0 == input.source_id) {
            Some(group) => group.1.push(input),
            None => groups.push((input.source_id.clone(), vec![input])),
        }
    }
    groups
}

fn grouped(inputs: &[&Input], group: Group, zone: &str) -> Result<Vec<GroupSummary>> {
    let mut groups: Vec<(String, Vec<f64>)> = Vec::new();
    for input in inputs {
        let date = calendar_date(&input.recorded_at, zone)?;
        let key = match group {
            Group::Day => date,
            Group::Week => start_of_week(&date),
            Group::Month => date.chars().take(7).collect(),
            Group::None => "all".into(),
        };
        match groups.iter_mut().find(|item| item.0 == key) {
            Some(existing) => existing.1.push(input.value),
            None => groups.push((key, vec![input.value])),
        }
    }
    groups.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(groups.into_iter().map(|(period, values)| GroupSummary { period, summary: summarize(&values) }).collect())
}

/// The time zone for calendar days: the request's, else the athlete
/// profile's. None when neither is set.
fn day_zone<R: CalculationReader>(reader: &R, request: &Request<'_>) -> Result<Option<String>, R::Error> {
    match &request.time_zone {
        Some(zone) => Ok(Some(zone.clone())),
        None => reader.saved_time_zone(),
    }
}

/// The population mean and standard deviation of one source's day means.
fn daily_summary(inputs: &[&Input], zone: &str) -> Result<DailySummary> {
    let mut days: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for input in inputs {
        days.entry(calendar_date(&input.recorded_at, zone)?).or_default().push(input.value);
    }
    let means: Vec<f64> = days.values().map(|values| values.iter().sum::<f64>() / values.len() as f64).collect();
    let summary = summarize(&means);
    Ok(DailySummary {
        time_zone: zone.to_string(),
        days: means.len() as u64,
        mean: summary.mean,
        standard_deviation: summary.standard_deviation,
    })
}

fn daily_means(inputs: &[Input], zone: &str) -> Result<BTreeMap<String, f64>> {
    let mut days: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for input in inputs {
        days.entry(calendar_date(&input.recorded_at, zone)?).or_default().push(input.value);
    }
    Ok(days.into_iter().map(|(date, values)| (date, values.iter().sum::<f64>() / values.len() as f64)).collect())
}

fn pearson(left: &[f64], right: &[f64]) -> Option<f64> {
    if left.len() != right.len() || left.len() < 2 {
        return None;
    }
    let left_mean = left.iter().sum::<f64>() / left.len() as f64;
    let right_mean = right.iter().sum::<f64>() / right.len() as f64;
    let mut numerator = 0.0;
    let mut left_squares = 0.0;
    let mut right_squares = 0.0;
    for index in 0..left.len() {
        let left_difference = left[index] - left_mean;
        let right_difference = right[index] - right_mean;
        numerator += left_difference * right_difference;
        left_squares += left_difference.powi(2);
        right_squares += right_difference.powi(2);
    }
    let denominator = (left_squares * right_squares).sqrt();
    if denominator == 0.0 {
        None
    } else {
        Some(round4(numerator / denominator))
    }
}

fn receipt(
    request: &Request<'_>,
    unit: String,
    inputs: &[Input],
    range: ReceiptRange,
    method: String,
    result: CalculationResult,
    exclusions: &[&str],
) -> CalculationReceipt {
    let mut sources: Vec<String> = inputs.iter().map(|input| input.source_id.clone()).collect();
    sources.sort();
    sources.dedup();
    let record_references = inputs
        .iter()
        .take(MAX_RECEIPT_REFERENCES)
        .map(|input| EvidenceReference { record_id: input.record_id.clone(), revision: input.revision })
        .collect();
    CalculationReceipt {
        calculation_version: CALCULATION_VERSION.to_string(),
        operation: request.options.operation,
        record_kind: request.options.record_kind,
        method,
        quantity: request.options.quantity.clone(),
        unit,
        range,
        sources,
        input: ReceiptInput {
            record_count: inputs.len() as u64,
            record_references,
            references_truncated: inputs.len() > MAX_RECEIPT_REFERENCES,
        },
        exclusions: exclusions.iter().map(|text| text.to_string()).collect(),
        result,
        provider_period_type: request.options.provider_period_type,
    }
}

fn one_unit(inputs: &[Input], expected: Option<&str>) -> Result<String> {
    let mut units: Vec<&str> = inputs.iter().map(|input| input.unit.as_str()).collect();
    units.sort_unstable();
    units.dedup();
    if units.len() != 1 {
        // With no units the 2.1.0 message ended at the colon.
        let message = format!("Calculation matched incompatible units: {}", units.join(", "));
        return Err(Error::refused(message.trim_end()));
    }
    if let Some(expected) = expected {
        if units[0] != expected {
            return Err(Error::refused(format!("Calculation expected {expected} but matched {}", units[0])));
        }
    }
    Ok(units[0].to_string())
}

/// The local date of an instant. The 2.1.0 range arithmetic read the
/// timezone name exactly, so a name in another letter case is refused here.
fn calendar_date(timestamp: &str, zone: &str) -> Result<String> {
    let tz: Tz = zone.parse().map_err(|_| crate::calendar::not_a_time_zone(zone))?;
    let instant = DateTime::parse_from_rfc3339(timestamp).map_err(|error| Error::other(error.to_string()))?;
    Ok(instant.with_timezone(&tz).format("%Y-%m-%d").to_string())
}

fn calendar_dates(from: &str, to: &str) -> Vec<String> {
    let part = |text: &str, range: std::ops::Range<usize>, default: u32| {
        text.get(range).and_then(|value| value.parse::<u32>().ok()).unwrap_or(default)
    };
    let date = |text: &str| {
        Utc.with_ymd_and_hms(part(text, 0..4, 1970) as i32, part(text, 5..7, 1), part(text, 8..10, 1), 0, 0, 0).single()
    };
    let mut current = date(from).unwrap_or_else(Utc::now);
    let end = date(to).unwrap_or(current);
    let mut dates = Vec::new();
    while current <= end {
        dates.push(current.format("%Y-%m-%d").to_string());
        current += chrono::Duration::days(1);
    }
    dates
}

fn start_of_week(date: &str) -> String {
    let parsed = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap_or_default();
    let day = parsed.weekday().num_days_from_monday();
    (parsed - chrono::Duration::days(i64::from(day))).format("%Y-%m-%d").to_string()
}

/// The sort key of a provider reporting period: its date, else its start,
/// else its provider ID.
pub fn period_sort(period: &Value) -> String {
    ["provider_date", "start_at", "provider_period_id"]
        .iter()
        .find_map(|key| period.get(*key).and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

fn parse_ms(value: &str) -> i64 {
    parse_millis(value).unwrap_or(0)
}

/// Rounded to four decimal places, halves away from zero.
fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

/// The human text `ath calculate` printed.
pub fn render_calculation(receipt: &CalculationReceipt) -> String {
    render_calculation_value(&json::to_value(receipt))
}

/// The same text from a receipt's JSON form, which is what the JavaScript
/// `renderCalculation` receives. A missing field prints as JavaScript
/// template text does.
pub fn render_calculation_value(receipt: &Value) -> String {
    fn text(value: Option<&Value>) -> String {
        match value {
            None => "undefined".to_string(),
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => json::format_number(json::number_as_f64(number)),
            Some(Value::Array(items)) => items.iter().map(|item| text(Some(item))).collect::<Vec<_>>().join(","),
            Some(Value::Object(_)) => "[object Object]".to_string(),
            Some(other) => json::to_string(other),
        }
    }
    let field = |key: &str| text(receipt.get(key));
    let mut lines =
        vec![format!("{}: {} {} ({})", field("operation"), field("record_kind"), field("quantity"), field("unit"))];
    if let Some(period_type) = receipt.get("provider_period_type") {
        lines.push(format!("provider period: {}", text(Some(period_type))));
    }
    lines.push(format!("method: {}", field("method")));
    let count = receipt.get("input").and_then(|input| input.get("record_count"));
    let plural = if count.and_then(Value::as_f64) == Some(1.0) { "" } else { "s" };
    lines.push(format!("inputs: {} record{plural}", text(count)));
    let sources = match receipt.get("sources") {
        Some(Value::Array(items)) => items.iter().map(|item| text(Some(item))).collect::<Vec<_>>().join(", "),
        other => text(other),
    };
    lines.push(format!("sources: {sources}"));
    lines.push(match receipt.get("result") {
        Some(result) => json::to_pretty(result),
        None => "undefined".to_string(),
    });
    lines.join("\n")
}
