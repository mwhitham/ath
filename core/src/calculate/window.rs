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
    pub quantity: String,
    pub value: f64,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sport: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    pub effective_date: String,
    pub basis: String,
    pub method: String,
    /// The records a saved reference cites; a `model` value cites the saved
    /// calculation result instead.
    pub evidence: Vec<EvidenceReference>,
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
    CriticalPower(t::CriticalPowerResult),
    CriticalPowerThreeParameter(t::CriticalPowerThreeParameterResult),
    CriticalSpeed(t::CriticalSpeedResult),
    CriticalSpeedThreeParameter(t::CriticalSpeedThreeParameterResult),
    FractionOf20Minute(t::FractionOf20MinuteResult),
    FractionOf8Minute(t::FractionOf8MinuteResult),
    ThreeMinuteCycling(t::ThreeMinuteCyclingResult),
    ThreeMinuteRowing(t::ThreeMinuteRowingResult),
    ThreeMinuteRunning(t::ThreeMinuteRunningResult),
    CriticalSwimSpeed(t::CriticalSwimSpeedResult),
    ThirtyMinuteTimeTrial(t::ThirtyMinuteTimeTrialResult),
    PeakPower(t::PeakPowerResult),
    AgeFormula(t::AgeFormulaResult),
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
    pub operation: String,
    pub parameters: crate::json::JsonObject,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_end: Option<String>,
    /// The method's own result, with the names and units of its study.
    pub result: ThresholdResult,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<WindowEffort>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<EffortLabels>,
    /// What a person must confirm before a value becomes the one in effect.
    pub confirm_before_saving: Vec<String>,
    pub references_to_save: Vec<ReferenceToSave>,
}

/// What `ath apply` passed in.
pub struct ThresholdRequest<'a> {
    pub operation: &'a str,
    pub record: Option<&'a StoredRecord>,
    pub parameters: &'a BTreeMap<String, String>,
    pub max_gap_s: u64,
}

/// The outcome, or the plain reason the method refused, and every record read.
pub struct ThresholdRun {
    pub outcome: std::result::Result<ThresholdOutcome, String>,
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

/// Every operation a threshold skill may name.
pub fn is_threshold_operation(operation: &str) -> bool {
    t::THRESHOLD_OPERATIONS.contains(&operation)
        || operation == t::AGE_FORMULA_208_MINUS_0_7_AGE
        || operation == t::HIGHEST_HEART_RATE_HELD_5_S
}

/// True when the operation reads one workout a person names.
pub fn needs_record(operation: &str) -> bool {
    TESTS.contains(&operation)
}
