//! What a calculation reads, and the interface its readers answer (D326).
//!
//! Each method names the data it needs as one of the requests below. Two
//! readers answer them: the desktop crate's SQLite reader runs the indexed
//! queries inside one read snapshot, and [`super::memory::RecordSnapshot`]
//! answers from records an app supplied. Both apply the same filters and
//! return rows in the same order, so the arithmetic and receipts, which live
//! in this crate, give the same results.

use super::definition::OneRecordCalculation;
use super::methods::Profile;
use super::range::RecordKind;
use super::record::{RecordedInputs, StoredRecord};
use super::window::{ThresholdRequest, ThresholdRun};
use crate::json::Value;
use crate::model::ProviderReportingPeriodType;

/// The table a session request reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionType {
    /// Sleep sessions.
    Sleep,
    /// Workout sessions.
    Workout,
}

/// The table a measurement request reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementType {
    /// Point measurements.
    Point,
    /// Measurement samples.
    Sample,
}

/// Other current records a one-record method compares with its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatedRequest<'a> {
    /// Current point measurements of one source and quantity, ordered by
    /// `recorded_at` (records without one first) and then record ID.
    PointsOfQuantity {
        /// The source's record ID.
        source_id: &'a str,
        /// The measurement quantity, such as `hrv_rmssd`.
        quantity: &'a str,
    },
    /// Current sessions of one source, ordered by creation time and then
    /// record ID.
    SessionsOfSource {
        /// Sleep or workout sessions.
        session_type: SessionType,
        /// The source's record ID.
        source_id: &'a str,
    },
    /// Current point measurements or samples of one source and quantity
    /// recorded from `from` to `to`, both included, ordered by `recorded_at`
    /// and then record ID.
    MeasurementsInWindow {
        /// Point measurements or measurement samples.
        measurement_type: MeasurementType,
        /// The source's record ID.
        source_id: &'a str,
        /// The measurement quantity, such as `hrv_rmssd`.
        quantity: &'a str,
        /// The earliest `recorded_at`, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        from: &'a str,
        /// The latest `recorded_at`, a UTC instant.
        to: &'a str,
    },
    /// Current sleep sessions of one source that start from `from` to `to`,
    /// both included, ordered by start and then record ID.
    SleepStartingInWindow {
        /// The source's record ID.
        source_id: &'a str,
        /// The earliest start, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        from: &'a str,
        /// The latest start, a UTC instant.
        to: &'a str,
    },
}

/// Current heart-rate samples of one source recorded from `start_at` to
/// `end_at`, both included, ordered by `recorded_at` and then record ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeartRateRequest<'a> {
    /// The source's record ID.
    pub source_id: &'a str,
    /// The earliest `recorded_at`, a UTC instant such as `2026-01-02T03:04:05.678Z`.
    pub start_at: &'a str,
    /// The latest `recorded_at`, a UTC instant.
    pub end_at: &'a str,
}

/// One heart-rate sample row. The core reads its time; a row whose time does
/// not read as an instant is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleRow {
    /// When the sample was recorded, a UTC instant such as `2026-01-02T03:04:05.678Z`.
    pub recorded_at: String,
    /// The heart rate in its standard unit, beats per minute.
    pub value: f64,
    /// The sample's record ID.
    pub record_id: String,
    /// The sample's current revision.
    pub revision: u64,
}

/// One accepted input row of a range calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeInput {
    /// The input's record ID.
    pub record_id: String,
    /// The input's current revision.
    pub revision: u64,
    /// The record ID of the input's source.
    pub source_id: String,
    /// The instant. For a provider-period input the core sets it to the
    /// period's sort key, so a reader leaves it empty.
    pub recorded_at: String,
    /// The value in its standard unit.
    pub value: f64,
    /// The standard unit, such as `ms` or `bpm`.
    pub unit: String,
    /// The provider reporting period, for a provider-period input.
    pub period: Option<Value>,
}

/// The instant inputs of a range calculation: current rows of one quantity
/// whose source exists and is not manual, with an instant, inside the bounds
/// when they are given. Rows are ordered by source, instant, and record ID.
/// A reader returns at most `limit` rows; the caller refuses a full answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputRequest<'a> {
    /// Which kind of record to read.
    pub record_kind: RecordKind,
    /// The measurement quantity, provider metric, or summary type.
    pub quantity: &'a str,
    /// Read only this source, by its record ID. Absent reads every source.
    pub source_id: Option<&'a str>,
    /// The earliest `recorded_at` to read, included. It is a UTC instant, or the
    /// request's own `from` when the calculation needs no calendar days. Absent means no start.
    pub from: Option<&'a str>,
    /// The latest `recorded_at` to read, included, in the same form as `from`. Absent
    /// means no end.
    pub to: Option<&'a str>,
    /// The most rows to return.
    pub limit: usize,
}

/// The provider-period inputs of a range calculation: current rows of one
/// quantity whose source exists and is not manual, one per reporting period
/// of `period_type`, with the period's date or start inside the bounds when
/// they are given. Rows are ordered by source, that date or start, and record
/// ID. A reader returns at most `limit` rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodRequest<'a> {
    /// Which kind of record to read.
    pub record_kind: RecordKind,
    /// The measurement quantity, provider metric, or summary type.
    pub quantity: &'a str,
    /// The provider reporting period type to read, such as `oura_sleep_day`.
    pub period_type: ProviderReportingPeriodType,
    /// Read only this source, by its record ID. Absent reads every source.
    pub source_id: Option<&'a str>,
    /// The earliest period date or start, included. Absent means no start.
    pub from: Option<&'a str>,
    /// The latest period date or start, included. Absent means no end.
    pub to: Option<&'a str>,
    /// The most rows to return.
    pub limit: usize,
}

/// The data a calculation reads. One reader answers every request of one
/// calculation from the same state of the records.
pub trait CalculationReader {
    /// The reader's error. The core's own errors convert into it.
    type Error: From<crate::Error>;

    /// A current record that is not deleted, or `None`.
    fn current_record(&self, record_id: &str) -> Result<Option<StoredRecord>, Self::Error>;

    /// Other current records a one-record method compares with its target, in the order
    /// the request names.
    fn related_records(&self, request: &RelatedRequest<'_>) -> Result<Vec<StoredRecord>, Self::Error>;

    /// Current heart-rate samples of one source inside a time span, as the request names.
    fn heart_rate_samples(&self, request: &HeartRateRequest<'_>) -> Result<Vec<SampleRow>, Self::Error>;

    /// The time zone, sex, and birth year of the first current athlete profile, ordered
    /// by creation time and then record ID. Empty without a profile.
    fn athlete_profile(&self) -> Result<Profile, Self::Error>;

    /// The default time zone of a current athlete profile, for calendar days.
    fn saved_time_zone(&self) -> Result<Option<String>, Self::Error>;

    /// The instant inputs of a range calculation, as the request names.
    fn range_inputs(&self, request: &InputRequest<'_>) -> Result<Vec<RangeInput>, Self::Error>;

    /// The provider-period inputs of a range calculation, as the request names.
    fn period_inputs(&self, request: &PeriodRequest<'_>) -> Result<Vec<RangeInput>, Self::Error>;

    /// What a 3.0.0 workout operation reads besides its record (D302): the
    /// workout's device recordings, the intensity references in effect on the
    /// workout's day in `profile`'s time zone, the latest measured resting
    /// heart rate, and for a planned session the workout that carried it out.
    /// A reference or reading that cannot be found is a problem in the answer,
    /// not an error.
    fn recorded_inputs(
        &self,
        calculation: &OneRecordCalculation,
        record: &StoredRecord,
        profile: &Profile,
    ) -> Result<RecordedInputs, Self::Error>;

    /// Run one threshold method or maximum heart-rate estimate (D322): read
    /// the window of workouts, the named workout, or the heart-rate recordings
    /// it needs, and return what it found with every record read.
    fn threshold(&self, request: &ThresholdRequest<'_>, profile: &Profile) -> Result<ThresholdRun, Self::Error>;

    /// Called after a one-record calculation read its target. The SQLite
    /// reader stops here in tests that write during a calculation.
    fn after_target_read(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Called after a range calculation read its inputs.
    fn after_inputs_read(&self) -> Result<(), Self::Error> {
        Ok(())
    }
}
