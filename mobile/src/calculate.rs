//! Calculations on a phone (D326).
//!
//! A `RecordSnapshotBuilder` takes batches of current records as UTF-8 JSON
//! and gives an immutable `RecordSnapshot`. `apply`, `apply_with`, and
//! `calculate` on the snapshot run the desktop calculations on those records.
//! `Database` runs the same calls on an open file. Results are the desktop
//! JSON: the `ath apply --json` object and the `ath calculate --json` receipt.
//!
//! A snapshot does not hold device recordings yet, so it refuses the 3.0.0
//! methods that read recordings or the intensity references in effect, with a
//! message that says to run them on a database (D326).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use athleticstandard_core::calculate::{self, CalculateOptions, Group, Operation, RecordKind};
use athleticstandard_core::json;
use athleticstandard_core::model::ProviderReportingPeriodType;

use crate::error::AthleticStandardError;
use crate::validate::parse_json;

impl From<athleticstandard_core::Error> for AthleticStandardError {
    fn from(error: athleticstandard_core::Error) -> Self {
        let detail = error.to_string();
        match error {
            athleticstandard_core::Error::Invalid(validation) => validation.into(),
            athleticstandard_core::Error::NotFound(_) => AthleticStandardError::NotFound { detail },
            athleticstandard_core::Error::Refused(_) => AthleticStandardError::Refused { detail },
            athleticstandard_core::Error::Other(_) => AthleticStandardError::Failed { detail },
        }
    }
}

/// Which calculation skill to run on one record.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum CalculationSkill {
    /// A skill shipped with this library, such as `hrv-change`, named as
    /// `ath apply` names it.
    Shipped { name: String },
    /// The complete text of a skill file, such as an edited copy.
    Text { text: String },
}

/// The `--set name=value` parameters of `ath apply`, in a fixed order.
pub(crate) fn parameters(parameters: HashMap<String, String>) -> BTreeMap<String, String> {
    parameters.into_iter().collect()
}

impl CalculationSkill {
    pub(crate) fn text(&self) -> Result<String, AthleticStandardError> {
        match self {
            CalculationSkill::Shipped { name } => {
                Ok(athleticstandard_core::assets::resolve_shipped_calculation(name)?.to_string())
            }
            CalculationSkill::Text { text } => Ok(text.clone()),
        }
    }
}

/// A named range calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RangeOperation {
    Summary,
    Baseline,
    Trend,
    Coverage,
    CompareSources,
    Correlation,
    WorkoutDrift,
    ProviderPeriodSummary,
}

/// Which typed rows a range calculation reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RangeRecordKind {
    Measurement,
    ProviderScore,
    ProviderSummary,
    SessionSummary,
}

/// Calendar grouping for summary and baseline. `Ungrouped` is the desktop's
/// `none`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RangeGroup {
    Ungrouped,
    Day,
    Week,
    Month,
}

/// A range calculation request, with the options `ath calculate` takes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RangeRequest {
    pub operation: RangeOperation,
    /// A measurement quantity, provider metric, or summary type.
    pub quantity: String,
    pub record_kind: RangeRecordKind,
    pub group: RangeGroup,
    /// A calendar day (`YYYY-MM-DD`) or an exact UTC instant.
    #[uniffi(default = None)]
    pub from: Option<String>,
    #[uniffi(default = None)]
    pub to: Option<String>,
    #[uniffi(default = None)]
    pub time_zone: Option<String>,
    #[uniffi(default = None)]
    pub source_id: Option<String>,
    #[uniffi(default = None)]
    pub compare_source_id: Option<String>,
    #[uniffi(default = None)]
    pub other_quantity: Option<String>,
    #[uniffi(default = None)]
    pub workout_session_id: Option<String>,
    /// A provider reporting period type, such as `oura_sleep_day`.
    #[uniffi(default = None)]
    pub provider_period_type: Option<String>,
}

impl RangeRequest {
    pub(crate) fn options(&self) -> Result<CalculateOptions, AthleticStandardError> {
        let operation = match self.operation {
            RangeOperation::Summary => Operation::Summary,
            RangeOperation::Baseline => Operation::Baseline,
            RangeOperation::Trend => Operation::Trend,
            RangeOperation::Coverage => Operation::Coverage,
            RangeOperation::CompareSources => Operation::CompareSources,
            RangeOperation::Correlation => Operation::Correlation,
            RangeOperation::WorkoutDrift => Operation::WorkoutDrift,
            RangeOperation::ProviderPeriodSummary => Operation::ProviderPeriodSummary,
        };
        let mut options = CalculateOptions::new(operation, self.quantity.clone());
        options.record_kind = match self.record_kind {
            RangeRecordKind::Measurement => RecordKind::Measurement,
            RangeRecordKind::ProviderScore => RecordKind::ProviderScore,
            RangeRecordKind::ProviderSummary => RecordKind::ProviderSummary,
            RangeRecordKind::SessionSummary => RecordKind::SessionSummary,
        };
        options.group = match self.group {
            RangeGroup::Ungrouped => Group::None,
            RangeGroup::Day => Group::Day,
            RangeGroup::Week => Group::Week,
            RangeGroup::Month => Group::Month,
        };
        options.from = self.from.clone();
        options.to = self.to.clone();
        options.time_zone = self.time_zone.clone();
        options.source_id = self.source_id.clone();
        options.compare_source_id = self.compare_source_id.clone();
        options.other_quantity = self.other_quantity.clone();
        options.workout_session_id = self.workout_session_id.clone();
        options.provider_period_type = match &self.provider_period_type {
            None => None,
            Some(name) => {
                Some(ProviderReportingPeriodType::parse(name).ok_or_else(|| AthleticStandardError::Failed {
                    detail: format!(
                        "Unknown provider period type '{name}'. Known types: {}",
                        ProviderReportingPeriodType::NAMES.join(", ")
                    ),
                })?)
            }
        };
        Ok(options)
    }
}

/// Collects batches of current records for a `RecordSnapshot`. A refused
/// batch leaves the builder as it was. After `finish`, the builder is spent.
#[derive(uniffi::Object)]
pub struct RecordSnapshotBuilder {
    builder: Mutex<Option<calculate::SnapshotBuilder>>,
}

#[uniffi::export]
impl RecordSnapshotBuilder {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(RecordSnapshotBuilder { builder: Mutex::new(Some(calculate::SnapshotBuilder::new())) })
    }

    /// Add a batch: a UTF-8 JSON array of current records, the shape
    /// `listRecords` returns, or an object that holds that array under
    /// `records`, as the host's record list and `ath records list --json` do.
    /// Include sources, the athlete profile, and the samples a calculation
    /// reads. Deleted records may be included. Returns the number of records
    /// held after the batch.
    pub fn add_records(&self, records: Vec<u8>) -> Result<u64, AthleticStandardError> {
        let mut batch = parse_json(&records)?;
        // The host's record list and `ath records list --json` hold the array
        // under `records`.
        if let json::Value::Object(map) = &mut batch {
            if let Some(list @ json::Value::Array(_)) = map.remove("records") {
                batch = list;
            }
        }
        let mut guard = self.builder.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let builder = guard
            .as_mut()
            .ok_or_else(|| AthleticStandardError::Closed { detail: "this snapshot builder already finished".into() })?;
        Ok(builder.add_batch(&batch)? as u64)
    }

    /// The number of records added so far.
    pub fn record_count(&self) -> u64 {
        let guard = self.builder.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.as_ref().map_or(0, |builder| builder.len() as u64)
    }

    /// The finished, immutable snapshot.
    pub fn finish(&self) -> Result<Arc<RecordSnapshot>, AthleticStandardError> {
        let builder =
            self.builder.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take().ok_or_else(|| {
                AthleticStandardError::Closed { detail: "this snapshot builder already finished".into() }
            })?;
        Ok(Arc::new(RecordSnapshot { snapshot: builder.finish() }))
    }
}

/// Records an app supplied, ready for calculations. It cannot change, and
/// several threads may calculate on it at once.
#[derive(uniffi::Object)]
pub struct RecordSnapshot {
    snapshot: calculate::RecordSnapshot,
}

#[uniffi::export]
impl RecordSnapshot {
    /// The number of records supplied, deleted ones included.
    pub fn record_count(&self) -> u64 {
        self.snapshot.len() as u64
    }

    /// Run a calculation skill on one current record: the `ath apply --json`
    /// object as UTF-8 JSON.
    pub fn apply(&self, record_id: String, skill: CalculationSkill) -> Result<Vec<u8>, AthleticStandardError> {
        let text = skill.text()?;
        let result = calculate::apply_text(&self.snapshot, &text, &record_id)?;
        Ok(json::encode(&result).into_bytes())
    }

    /// Run a calculation skill with the options of `ath apply --set`: a
    /// threshold method may run without a record, and takes `name=value`
    /// parameters such as `operation` and `end_date`. Every other skill needs
    /// a record and takes none. A snapshot refuses the methods that read
    /// device recordings or intensity references; run those on a `Database`.
    pub fn apply_with(
        &self,
        record_id: Option<String>,
        skill: CalculationSkill,
        parameters: HashMap<String, String>,
    ) -> Result<Vec<u8>, AthleticStandardError> {
        let text = skill.text()?;
        let result = calculate::apply_with(
            &self.snapshot,
            &text,
            record_id.as_deref(),
            &crate::calculate::parameters(parameters),
        )?;
        Ok(json::encode(&result).into_bytes())
    }

    /// Run a named range calculation: the `ath calculate --json` receipt as
    /// UTF-8 JSON.
    pub fn calculate(&self, request: RangeRequest) -> Result<Vec<u8>, AthleticStandardError> {
        let receipt = calculate::calculate_range(&self.snapshot, &request.options()?)?;
        Ok(json::encode(&receipt).into_bytes())
    }
}

/// The names of the calculation skills shipped with this library, sorted.
#[uniffi::export]
pub fn shipped_calculation_names() -> Vec<String> {
    athleticstandard_core::assets::shipped_calculation_names().into_iter().map(str::to_string).collect()
}

/// The shipped text of `skills/<name>/SKILL.md`, for any shipped skill,
/// including coaching skills.
#[uniffi::export]
pub fn shipped_skill_text(name: String) -> Option<String> {
    athleticstandard_core::assets::shipped_calculation(&name).map(str::to_string)
}
