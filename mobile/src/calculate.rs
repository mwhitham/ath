//! Calculations on a phone (D326).
//!
//! A `RecordSnapshotBuilder` takes batches of current records and gives an
//! immutable `RecordSnapshot`. `apply`, `apply_with`, and `calculate` on the
//! snapshot run the desktop calculations on those records. `Database` runs the
//! same calls on an open file. Results are typed: the `ath apply --json`
//! object as `ApplyResult` and the `ath calculate --json` receipt as
//! `CalculationReceipt`.
//!
//! A snapshot does not hold device recordings yet, so it refuses the 3.0.0
//! methods that read recordings or the intensity references in effect, with a
//! message that says to run them on a database (D326).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use athleticstandard_core::calculate::{self, ApplyResult, CalculateOptions, CalculationReceipt};
use athleticstandard_core::json::{self, Value};
use athleticstandard_core::model::CurrentRecord;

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
    Shipped {
        /// The skill's name.
        name: String,
    },
    /// The complete text of a skill file, such as an edited copy.
    Text {
        /// The skill file's text.
        text: String,
    },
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

/// Collects batches of current records for a `RecordSnapshot`. A refused
/// batch leaves the builder as it was. After `finish`, the builder is spent.
#[derive(uniffi::Object)]
pub struct RecordSnapshotBuilder {
    builder: Mutex<Option<calculate::SnapshotBuilder>>,
}

impl RecordSnapshotBuilder {
    fn add_batch(&self, batch: &Value) -> Result<u64, AthleticStandardError> {
        let mut guard = self.builder.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let builder = guard
            .as_mut()
            .ok_or_else(|| AthleticStandardError::Closed { detail: "this snapshot builder already finished".into() })?;
        Ok(builder.add_batch(batch)? as u64)
    }
}

#[uniffi::export]
impl RecordSnapshotBuilder {
    /// An empty builder.
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(RecordSnapshotBuilder { builder: Mutex::new(Some(calculate::SnapshotBuilder::new())) })
    }

    /// Add a batch of current records, such as those `listRecords` returns.
    /// Include sources, the athlete profile, and the samples a calculation
    /// reads. Deleted records may be included. Returns the number of records
    /// held after the batch.
    pub fn add_records(&self, records: Vec<CurrentRecord>) -> Result<u64, AthleticStandardError> {
        self.add_batch(&Value::Array(records.iter().map(CurrentRecord::to_value).collect()))
    }

    /// Add a batch given as UTF-8 JSON: an array of current records, or an
    /// object that holds that array under `records`, as the host's record list
    /// and `ath records list --json` do.
    pub fn add_records_json(&self, records: Vec<u8>) -> Result<u64, AthleticStandardError> {
        let mut batch = parse_json(&records)?;
        if let json::Value::Object(map) = &mut batch {
            if let Some(list @ json::Value::Array(_)) = map.remove("records") {
                batch = list;
            }
        }
        self.add_batch(&batch)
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

    /// Run a calculation skill on one current record.
    pub fn apply(&self, record_id: String, skill: CalculationSkill) -> Result<ApplyResult, AthleticStandardError> {
        let text = skill.text()?;
        Ok(calculate::apply_text(&self.snapshot, &text, &record_id)?)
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
    ) -> Result<ApplyResult, AthleticStandardError> {
        let text = skill.text()?;
        Ok(calculate::apply_with(
            &self.snapshot,
            &text,
            record_id.as_deref(),
            &crate::calculate::parameters(parameters),
        )?)
    }

    /// Run a named range calculation.
    pub fn calculate(&self, request: CalculateOptions) -> Result<CalculationReceipt, AthleticStandardError> {
        Ok(calculate::calculate_range(&self.snapshot, &request)?)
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
