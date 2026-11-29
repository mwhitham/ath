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
use crate::json::Value;
use crate::model::EvidenceReference;
use crate::thresholds::{self as t, EffortLabels};

/// An intensity reference a person may save from the outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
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

/// What a threshold method found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThresholdOutcome {
    pub operation: String,
    pub parameters: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period_end: Option<String>,
    /// The method's own result, with the names and units of its study.
    pub result: Value,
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
