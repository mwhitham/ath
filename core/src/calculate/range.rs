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
use crate::calendar::{looks_like_calendar_date, resolve_calendar_range_with, CalendarRangeRequest};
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
    ($(#[$meta:meta])* pub enum $name:ident { $($(#[$variant_meta:meta])* $variant:ident = $text:literal),* $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
        $(#[$meta])*
        pub enum $name {
            $($(#[$variant_meta])* $variant),*
        }

        impl $name {
            /// Every value, in published order.
            pub const ALL: &'static [$name] = &[$($name::$variant),*];

            /// The value's name, as `ath calculate` writes it.
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),* }
            }

            /// The value with this name, or `None`.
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
        /// Count, minimum, maximum, mean, sum, and standard deviation for each source.
        /// Written as `summary`.
        Summary = "summary",
        /// Mean and standard deviation for each source, with day means when a time zone is known.
        /// Written as `baseline`.
        Baseline = "baseline",
        /// The least-squares slope per day for each source.
        /// Written as `trend`.
        Trend = "trend",
        /// The calendar days with and without a reading, for each source.
        /// Written as `coverage`.
        Coverage = "coverage",
        /// Two sources' summaries and the difference between their means.
        /// Written as `compare-sources`.
        CompareSources = "compare-sources",
        /// The Pearson correlation of two quantities' same-day means.
        /// Written as `correlation`.
        Correlation = "correlation",
        /// The change in mean from the first half of one workout to the second half.
        /// Written as `workout-drift`.
        WorkoutDrift = "workout-drift",
        /// A summary for each exact provider reporting period, such as an Oura sleep day.
        /// Written as `provider-period-summary`.
        ProviderPeriodSummary = "provider-period-summary",
    }
}

named_enum! {
    /// Which typed rows a calculation reads.
    #[cfg_attr(feature = "uniffi", uniffi(name = "CalculationRecordKind"))]
    pub enum RecordKind {
        /// Point measurements and measurement samples.
        /// Written as `measurement`.
        Measurement = "measurement",
        /// A provider's composite scores, such as a recovery or readiness score.
        /// Written as `provider-score`.
        ProviderScore = "provider-score",
        /// A provider's reported totals or durations, such as active energy.
        /// Written as `provider-summary`.
        ProviderSummary = "provider-summary",
        /// Summaries a sleep or workout session reported, read only by `provider-period-summary`.
        /// Written as `session-summary`.
        SessionSummary = "session-summary",
    }
}

named_enum! {
    /// Calendar grouping for summary and baseline.
    #[cfg_attr(feature = "uniffi", uniffi(name = "CalculationGroup"))]
    pub enum Group {
        /// No grouping: one result for the whole window.
        /// Written as `none`.
        None = "none",
        /// Written as `day`.
        Day = "day",
        /// Calendar weeks that start on Monday.
        /// Written as `week`.
        Week = "week",
        /// Written as `month`.
        Month = "month",
    }
}

/// A range calculation request.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "uniffi", uniffi(name = "RangeRequest"))]
pub struct CalculateOptions {
    /// The calculation to run.
    pub operation: Operation,
    /// A measurement quantity, provider metric, or summary type.
    pub quantity: String,
    /// Which kind of record to read.
    pub record_kind: RecordKind,
    /// The provider reporting period type to group by, such as `oura_sleep_day`.
    /// Required for `provider-period-summary` and refused for every other operation.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub provider_period_type: Option<ProviderReportingPeriodType>,
    /// Read only this source, by its record ID. Required for `compare-sources`.
    /// Absent reads every source that is not manual.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub source_id: Option<String>,
    /// The second source, by its record ID. Required for `compare-sources`. For
    /// `correlation`, the source of `other_quantity`.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub compare_source_id: Option<String>,
    /// The second quantity. Required for `correlation`.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub other_quantity: Option<String>,
    /// The record ID of the workout session to read. Required for `workout-drift`.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub workout_session_id: Option<String>,
    /// The start of the window: a calendar day (`YYYY-MM-DD`), read from its first
    /// moment in the time zone, or an exact UTC instant. Absent means no start.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub from: Option<String>,
    /// The end of the window: a calendar day (`YYYY-MM-DD`), read to its last moment in
    /// the time zone, or an exact UTC instant. Absent means no end.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub to: Option<String>,
    /// The IANA time zone name for calendar days, such as `Europe/London`. Absent
    /// uses the athlete profile's default time zone. A calendar day with neither is
    /// refused.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub time_zone: Option<String>,
    /// The calendar grouping for `summary` and `baseline`.
    pub group: Group,
}

impl CalculateOptions {
    /// A request for `operation` on `quantity` that reads measurements from every
    /// source, with no dates, no time zone, and no grouping.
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
    /// The start of the window read, included: a UTC instant, or for a provider period
    /// summary the day given. For `workout-drift`, the workout's start. Absent when the
    /// window has no start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The end of the window read, included: a UTC instant, or for a provider period
    /// summary the day given. For `workout-drift`, the workout's end. Absent when the
    /// window has no end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The IANA time zone name used for calendar days. Absent when none was used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

/// The records a calculation used.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReceiptInput {
    /// The number of records used.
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
    /// The number of values.
    pub count: u64,
    /// The smallest value, in the receipt's unit.
    pub minimum: f64,
    /// The largest value, in the receipt's unit.
    pub maximum: f64,
    /// The mean of the values.
    pub mean: f64,
    /// The sum of the values.
    pub sum: f64,
    /// The population standard deviation of the values.
    pub standard_deviation: f64,
}

/// The summary of one calendar period, for `summary` or `baseline` with a grouping.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct GroupSummary {
    /// The period: a day (`YYYY-MM-DD`), the Monday that starts a week (`YYYY-MM-DD`),
    /// or a month (`YYYY-MM`).
    pub period: String,
    /// The summary of the values in the period.
    #[serde(flatten)]
    pub summary: NumericSummary,
}

/// A baseline of calendar-day means, so a source that reads many times a day
/// does not outweigh one that reads once (D244).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct DailySummary {
    /// The IANA time zone name that set the calendar days.
    pub time_zone: String,
    /// The number of calendar days with at least one value.
    pub days: u64,
    /// The mean of the day means, rounded to four decimal places.
    pub mean: f64,
    /// The population standard deviation of the day means, rounded to four decimal places.
    pub standard_deviation: f64,
}

/// One source's result for `summary` or `baseline`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(untagged)]
pub enum SourceSummary {
    /// One summary for the whole window, when the request has no grouping.
    Whole {
        /// The source's record ID.
        source_id: String,
        /// The summary with every value counted once.
        #[serde(flatten)]
        summary: NumericSummary,
        /// The summary of calendar-day means. Present only for `baseline` when a time
        /// zone is known.
        #[serde(skip_serializing_if = "Option::is_none")]
        daily: Option<DailySummary>,
    },
    /// One summary for each calendar period, when the request names a grouping.
    Grouped {
        /// The source's record ID.
        source_id: String,
        /// The summaries, one for each period with a value, in date order.
        groups: Vec<GroupSummary>,
    },
}

/// One source's result for `trend`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SourceTrend {
    /// The source's record ID.
    pub source_id: String,
    /// The number of values the line is fitted to.
    pub count: u64,
    /// The fitted change per day, in the receipt's unit, rounded to four decimal places.
    pub slope_per_day: f64,
    /// The value of the earliest input.
    pub first_value: f64,
    /// The value of the latest input.
    pub last_value: f64,
    /// Days from the first to the last input.
    pub days_spanned: f64,
    /// The ordinary least-squares standard error of the slope. Null with fewer
    /// than three inputs.
    pub slope_standard_error: Option<f64>,
}

/// One source's result for `coverage`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SourceCoverage {
    /// The source's record ID.
    pub source_id: String,
    /// The first calendar day checked, `YYYY-MM-DD`. Absent when no day was checked.
    pub first_date: Option<String>,
    /// The last calendar day checked, `YYYY-MM-DD`. Absent when no day was checked.
    pub last_date: Option<String>,
    /// The number of calendar days checked.
    pub days_expected: u64,
    /// The number of calendar days with at least one reading.
    pub days_present: u64,
    /// The checked days with no reading, `YYYY-MM-DD`, in date order.
    pub missing_dates: Vec<String>,
    /// `days_present / days_expected`.
    pub coverage_ratio: f64,
}

/// One source's summary, for `compare-sources`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct NamedSummary {
    /// The source's record ID.
    pub source_id: String,
    /// The summary with every value of the source counted once.
    #[serde(flatten)]
    pub summary: NumericSummary,
}

/// The result of `compare-sources`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CompareSourcesResult {
    /// The summary of the first source, the request's `source_id`.
    pub source: NamedSummary,
    /// The summary of the second source, the request's `compare_source_id`.
    pub comparison_source: NamedSummary,
    /// The first source's mean minus the second source's mean, over all values, rounded
    /// to four decimal places. The values are not paired by day.
    pub mean_difference: f64,
    /// The mean of daily differences on days both sources read, when a time
    /// zone is known (D244).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paired: Option<PairedComparison>,
}

/// The difference between two sources on the calendar days both have values.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PairedComparison {
    /// The IANA time zone name that set the calendar days.
    pub time_zone: String,
    /// The number of calendar days on which both sources have values.
    pub days: u64,
    /// Null when no day has both sources.
    pub mean_difference: Option<f64>,
}

/// The result of `correlation`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CorrelationResult {
    /// The second quantity, compared with the receipt's `quantity`.
    pub other_quantity: String,
    /// The number of calendar days with values of both quantities.
    pub paired_day_count: u64,
    /// Null when fewer than three days pair or a side does not vary.
    pub correlation: Option<f64>,
    /// The calendar days with values of both quantities, `YYYY-MM-DD`, in date order.
    pub paired_dates: Vec<String>,
    /// Why the correlation is null.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// One source's result for `workout-drift`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(untagged)]
pub enum SourceDrift {
    /// Both halves of the workout have samples from this source.
    Available {
        /// The source's record ID.
        source_id: String,
        /// Always true.
        available: bool,
        /// The mean of the samples in the first half, rounded to four decimal places.
        first_half_mean: f64,
        /// The mean of the samples in the second half, rounded to four decimal places.
        second_half_mean: f64,
        /// The second half's mean minus the first half's mean, rounded to four decimal
        /// places.
        change: f64,
        /// The change as a percentage of the first half's mean, rounded to four decimal
        /// places.
        change_percentage: f64,
        /// The number of samples in the first half.
        first_half_count: u64,
        /// The number of samples in the second half.
        second_half_count: u64,
    },
    /// One half of the workout has no samples from this source.
    Unavailable {
        /// The source's record ID.
        source_id: String,
        /// Always false.
        available: bool,
        /// Why there is no result, such as `one half has no samples`.
        reason: String,
    },
}

/// The result of `workout-drift`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct WorkoutDriftResult {
    /// The record ID of the workout session read.
    pub workout_session_id: String,
    /// One result for each source with samples inside the workout.
    pub sources: Vec<SourceDrift>,
}

/// The summary of one provider reporting period.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PeriodSummary {
    /// The provider period exactly as stored.
    pub provider_period: crate::json::JsonValue,
    /// The summary of the values in the period.
    #[serde(flatten)]
    pub summary: NumericSummary,
}

/// One source's result for `provider-period-summary`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SourcePeriods {
    /// The source's record ID.
    pub source_id: String,
    /// One summary for each stored period, ordered by the period's provider date, else
    /// its start, else its provider ID.
    pub periods: Vec<PeriodSummary>,
}

/// The operation-specific part of a receipt.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(untagged)]
pub enum CalculationResult {
    /// The results of `summary` or `baseline`, one for each source.
    Summaries(Vec<SourceSummary>),
    /// The results of `trend`, one for each source.
    Trends(Vec<SourceTrend>),
    /// The results of `coverage`, one for each source.
    Coverage(Vec<SourceCoverage>),
    /// The result of `compare-sources`.
    CompareSources(CompareSourcesResult),
    /// The result of `correlation`.
    Correlation(CorrelationResult),
    /// The result of `workout-drift`.
    WorkoutDrift(WorkoutDriftResult),
    /// The results of `provider-period-summary`, one for each source.
    ProviderPeriods(Vec<SourcePeriods>),
}

/// The `ath calculate --json` receipt.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalculationReceipt {
    /// The version of the calculation rules that made the receipt, such as `ath-runtime-v2`.
    pub calculation_version: String,
    /// The calculation that ran.
    pub operation: Operation,
    /// The kind of record read.
    pub record_kind: RecordKind,
    /// The method in words, such as `count, minimum, maximum, mean, and sum per source`.
    pub method: String,
    /// The measurement quantity, provider metric, or summary type read.
    pub quantity: String,
    /// The standard unit of the values read, such as `ms` or `bpm`.
    pub unit: String,
    /// The window read, and the time zone used for calendar days.
    pub range: ReceiptRange,
    /// The record IDs of the sources the inputs came from, sorted.
    pub sources: Vec<String>,
    /// How many records were used, and which revisions.
    pub input: ReceiptInput,
    /// What the calculation left out, in words, such as `manual sources excluded`.
    pub exclusions: Vec<String>,
    /// The operation's own result.
    pub result: CalculationResult,
    /// The provider reporting period type that `provider-period-summary` grouped by.
    /// Absent for every other operation.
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
    // A provider period summary compares provider dates, and a workout drift reads one
    // session, so neither turns a bound into instants.
    let instant_range = !period_summary && operation != Operation::WorkoutDrift;
    let needs_calendar = instant_range
        && (options.group != Group::None || operation == Operation::Coverage || operation == Operation::Correlation);
    // A calendar-day bound covers that whole day in the request's time zone, else the
    // profile's (D335). An exact instant stays as given.
    let day_bound = instant_range
        && [&options.from, &options.to].into_iter().flatten().any(|bound| looks_like_calendar_date(bound));
    let (from, to, time_zone) = if needs_calendar || day_bound {
        let range = resolve_calendar_range_with(
            &CalendarRangeRequest {
                from: options.from.clone(),
                to: options.to.clone(),
                time_zone: options.time_zone.clone(),
                raw: !needs_calendar,
            },
            || reader.saved_time_zone(),
        )?;
        (range.from, range.to, range.time_zone.or_else(|| options.time_zone.clone()))
    } else {
        // Exact instants are compared as given.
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
