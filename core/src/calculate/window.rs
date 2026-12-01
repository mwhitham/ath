//! What a threshold method or maximum heart-rate estimate is asked, and what
//! it found (3.0.0 spec section 6; D302, D318, D320, D322).
//!
//! A reader answers a [`ThresholdRequest`]: the desktop crate's
//! `calculate::window` reads the window of workouts or the named workout from
//! SQLite and runs the arithmetic in `thresholds`. Nothing is saved. The
//! outcome lists the intensity references a person may save, each with its
//! basis and method, and what they must confirm first.

use std::collections::BTreeMap;

use serde::Serialize;

use super::record::StoredRecord;
use super::recorded::WindowEffort;
use crate::model::EvidenceReference;
use crate::thresholds::{self as t, EffortLabels};

/// An intensity reference a person may save from the outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReferenceToSave {
    /// The intensity reference quantity, such as `threshold_power` or `maximum_heart_rate`.
    pub quantity: String,
    /// The value, in `unit`.
    pub value: f64,
    /// The unit the quantity fixes: `W`, `bpm`, `m/s`, `kJ`, or `m`.
    pub unit: String,
    /// The sport the value is for, such as `cycling`. Absent for a maximum heart rate
    /// that no sport limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sport: Option<String>,
    /// The machine the value is for, such as `none` or `stationary_bike`. Absent for a
    /// maximum heart rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// The calendar day the value takes effect, `YYYY-MM-DD`: the `end_date` parameter,
    /// or the day of the test workout.
    pub effective_date: String,
    /// How the value was found: `test`, `model`, or `recorded`.
    pub basis: String,
    /// The operation that found the value, such as `critical_power_hyperbolic`.
    pub method: String,
    /// The records the saved reference cites: the test workout for a `test` value, the
    /// workout and recording of a peak power, the recordings of the best efforts for the
    /// two fraction rules, and the workout for a held heart rate. Empty for the fitted
    /// methods and the age formula, whose value cites the saved calculation result.
    pub evidence: Vec<EvidenceReference>,
    /// A note to save with the value, such as `efforts not confirmed as maximal`. Absent
    /// when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Saved only when the person asks for it specifically (supplement 6).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_when_asked: bool,
}

/// A threshold method's own result, one variant for each kind of method. It is
/// written as the method's result object alone, as before.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ThresholdResult {
    /// The result of `critical_power_linear_work_time`, `critical_power_linear_inverse_time`,
    /// or `critical_power_hyperbolic`.
    CriticalPower(t::CriticalPowerResult),
    /// The result of `critical_power_three_parameter`.
    CriticalPowerThreeParameter(t::CriticalPowerThreeParameterResult),
    /// The result of `critical_speed_linear_distance_time`,
    /// `critical_speed_linear_inverse_time`, or `critical_speed_hyperbolic`.
    CriticalSpeed(t::CriticalSpeedResult),
    /// The result of `critical_speed_three_parameter`.
    CriticalSpeedThreeParameter(t::CriticalSpeedThreeParameterResult),
    /// The result of `fraction_of_best_20_minute_power`.
    FractionOf20Minute(t::FractionOf20MinuteResult),
    /// The result of `fraction_of_best_8_minute_power`.
    FractionOf8Minute(t::FractionOf8MinuteResult),
    /// The result of `three_minute_all_out_cycling_test`.
    ThreeMinuteCycling(t::ThreeMinuteCyclingResult),
    /// The result of `three_minute_all_out_rowing_test`.
    ThreeMinuteRowing(t::ThreeMinuteRowingResult),
    /// The result of `three_minute_all_out_running_test`.
    ThreeMinuteRunning(t::ThreeMinuteRunningResult),
    /// The result of `critical_swim_speed_400_and_200_m`.
    CriticalSwimSpeed(t::CriticalSwimSpeedResult),
    /// The result of `thirty_minute_running_time_trial`.
    ThirtyMinuteTimeTrial(t::ThirtyMinuteTimeTrialResult),
    /// The result of `best_1_second_power` or `best_5_second_power`.
    PeakPower(t::PeakPowerResult),
    /// The result of `age_formula_208_minus_0_7_age`.
    AgeFormula(t::AgeFormulaResult),
    /// The result of `highest_heart_rate_held_5_s`.
    HeldHeartRate(t::HeldHeartRateResult),
}

impl From<t::CriticalPowerResult> for ThresholdResult {
    fn from(result: t::CriticalPowerResult) -> Self {
        ThresholdResult::CriticalPower(result)
    }
}

impl From<t::CriticalPowerThreeParameterResult> for ThresholdResult {
    fn from(result: t::CriticalPowerThreeParameterResult) -> Self {
        ThresholdResult::CriticalPowerThreeParameter(result)
    }
}

impl From<t::CriticalSpeedResult> for ThresholdResult {
    fn from(result: t::CriticalSpeedResult) -> Self {
        ThresholdResult::CriticalSpeed(result)
    }
}

impl From<t::CriticalSpeedThreeParameterResult> for ThresholdResult {
    fn from(result: t::CriticalSpeedThreeParameterResult) -> Self {
        ThresholdResult::CriticalSpeedThreeParameter(result)
    }
}

impl From<t::FractionOf20MinuteResult> for ThresholdResult {
    fn from(result: t::FractionOf20MinuteResult) -> Self {
        ThresholdResult::FractionOf20Minute(result)
    }
}

impl From<t::FractionOf8MinuteResult> for ThresholdResult {
    fn from(result: t::FractionOf8MinuteResult) -> Self {
        ThresholdResult::FractionOf8Minute(result)
    }
}

impl From<t::ThreeMinuteCyclingResult> for ThresholdResult {
    fn from(result: t::ThreeMinuteCyclingResult) -> Self {
        ThresholdResult::ThreeMinuteCycling(result)
    }
}

impl From<t::ThreeMinuteRowingResult> for ThresholdResult {
    fn from(result: t::ThreeMinuteRowingResult) -> Self {
        ThresholdResult::ThreeMinuteRowing(result)
    }
}

impl From<t::ThreeMinuteRunningResult> for ThresholdResult {
    fn from(result: t::ThreeMinuteRunningResult) -> Self {
        ThresholdResult::ThreeMinuteRunning(result)
    }
}

impl From<t::CriticalSwimSpeedResult> for ThresholdResult {
    fn from(result: t::CriticalSwimSpeedResult) -> Self {
        ThresholdResult::CriticalSwimSpeed(result)
    }
}

impl From<t::ThirtyMinuteTimeTrialResult> for ThresholdResult {
    fn from(result: t::ThirtyMinuteTimeTrialResult) -> Self {
        ThresholdResult::ThirtyMinuteTimeTrial(result)
    }
}

impl From<t::PeakPowerResult> for ThresholdResult {
    fn from(result: t::PeakPowerResult) -> Self {
        ThresholdResult::PeakPower(result)
    }
}

impl From<t::AgeFormulaResult> for ThresholdResult {
    fn from(result: t::AgeFormulaResult) -> Self {
        ThresholdResult::AgeFormula(result)
    }
}

impl From<t::HeldHeartRateResult> for ThresholdResult {
    fn from(result: t::HeldHeartRateResult) -> Self {
        ThresholdResult::HeldHeartRate(result)
    }
}

/// What a threshold method found.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ThresholdOutcome {
    /// The threshold method or maximum heart-rate estimate that ran, such as
    /// `critical_power_hyperbolic`.
    pub operation: String,
    /// The parameters the method used, by name, with the defaults it filled in.
    pub parameters: crate::json::JsonObject,
    /// The first calendar day the method read, `YYYY-MM-DD`. Absent for the age formula.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_start: Option<String>,
    /// The last calendar day the method read, `YYYY-MM-DD`: the `end_date` parameter, or
    /// the day of the test workout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_end: Option<String>,
    /// The method's own result, with the names and units of its study.
    pub result: ThresholdResult,
    /// The best efforts a fitted method or fraction rule used, with where each came
    /// from. Empty for every other method.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<WindowEffort>,
    /// How many workouts, overlapping efforts, and sources the best efforts came from.
    /// Present only for the fitted methods and fraction rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<EffortLabels>,
    /// What a person must confirm before a value becomes the one in effect.
    pub confirm_before_saving: Vec<String>,
    /// The intensity references a person may save. Empty when a fit is not acceptable
    /// or the method found no value.
    pub references_to_save: Vec<ReferenceToSave>,
}

/// What `ath apply` passed in.
pub struct ThresholdRequest<'a> {
    /// The threshold method or maximum heart-rate estimate to run, such as
    /// `critical_power_hyperbolic`.
    pub operation: &'a str,
    /// The test workout a field test reads. Absent for every other method.
    pub record: Option<&'a StoredRecord>,
    /// The `name=value` parameters given with `--set`, without `operation`.
    pub parameters: &'a BTreeMap<String, String>,
    /// The longest time one reading holds its value, in seconds, from the calculation file.
    pub max_gap_s: u64,
}

/// The outcome, or the plain reason the method refused, and every record read.
pub struct ThresholdRun {
    /// What the method found, or the plain reason it refused.
    pub outcome: std::result::Result<ThresholdOutcome, String>,
    /// Every record and revision the method read.
    pub evidence: Vec<EvidenceReference>,
}

/// The field tests, which read one workout a person names.
const TESTS: [&str; 5] = [
    t::THREE_MINUTE_ALL_OUT_CYCLING_TEST,
    t::THREE_MINUTE_ALL_OUT_ROWING_TEST,
    t::THREE_MINUTE_ALL_OUT_RUNNING_TEST,
    t::CRITICAL_SWIM_SPEED_400_AND_200_M,
    t::THIRTY_MINUTE_RUNNING_TIME_TRIAL,
];

/// True when `operation` is one a threshold skill may name.
pub fn is_threshold_operation(operation: &str) -> bool {
    t::THRESHOLD_OPERATIONS.contains(&operation)
        || operation == t::AGE_FORMULA_208_MINUS_0_7_AGE
        || operation == t::HIGHEST_HEART_RATE_HELD_5_S
}

/// True when the operation reads one workout a person names.
pub fn needs_record(operation: &str) -> bool {
    TESTS.contains(&operation)
}
