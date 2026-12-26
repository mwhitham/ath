//! Records, revisions, deletions, erasure markers, and provider import keys.

use std::sync::LazyLock;

use super::common::*;
use super::data::*;
use super::extensions;
use super::recording::*;
use super::schema::{
    custom, decode, from_checked_value, leak, literal, Field, Issue, Kind, PathSegment, Schema, SchemaRef, Shape,
    ValidationError,
};
use super::training::*;
use crate::json::{Map, Value};
use crate::model_object;

macro_rules! record_types {
    ($($(#[$meta:meta])* $variant:ident => $data:ident),* $(,)?) => {
        /// The data object of a record, by record type.
        ///
        /// A workout is the largest variant. Records are built and read one
        /// at a time, so boxing it would add a heap allocation to every read
        /// and change every match for no measured gain.
        #[derive(Debug, Clone, PartialEq)]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
        #[allow(clippy::large_enum_variant)]
        pub enum RecordData {
            $($(#[$meta])* $variant($data)),*
        }

        impl RecordData {
            /// The record type this data belongs to.
            pub fn record_type(&self) -> RecordType {
                match self {
                    $(RecordData::$variant(_) => RecordType::$variant),*
                }
            }

            /// The data as a JSON value with fields in published order.
            pub fn to_value(&self) -> Value {
                match self {
                    $(RecordData::$variant(data) => crate::json::to_value(data)),*
                }
            }

            /// Validate and decode a data object for a record type.
            pub fn decode(record_type: RecordType, value: &Value) -> Result<Self, ValidationError> {
                Ok(match record_type {
                    $(RecordType::$variant => RecordData::$variant(decode::<$data>(value)?)),*
                })
            }

            /// Decode a data object that already passed validation.
            fn from_checked(record_type: RecordType, value: &Value) -> Result<Self, ValidationError> {
                Ok(match record_type {
                    $(RecordType::$variant => RecordData::$variant(from_checked_value::<$data>(value)?)),*
                })
            }
        }

        /// The data shape for a record type.
        pub fn data_schema(record_type: RecordType) -> SchemaRef {
            match record_type {
                $(RecordType::$variant => <$data as Shape>::schema()),*
            }
        }
    };
}

record_types! {
    /// The data of an `athlete_profile` record: the athlete's profile.
    AthleteProfile => AthleteProfileData,
    /// The data of a `source` record: who wrote measured data and by which route.
    Source => SourceData,
    /// The data of a `source_device` record: a device behind a source's data.
    SourceDevice => SourceDeviceData,
    /// The data of a `point_measurement` record: one measured value.
    PointMeasurement => PointMeasurementData,
    /// The data of a `measurement_sample` record: one sample in a dense series.
    MeasurementSample => MeasurementSampleData,
    /// The data of a `sleep_session` record: one sleep.
    SleepSession => SleepSessionData,
    /// The data of a `workout_session` record: one workout.
    WorkoutSession => WorkoutSessionData,
    /// The data of a `benchmark_result` record: the score of one benchmark attempt.
    BenchmarkResult => BenchmarkResultData,
    /// The data of a `provider_summary` record: a total or duration a source reported.
    ProviderSummary => ProviderSummaryData,
    /// The data of a `provider_score` record: a composite score from a provider.
    ProviderScore => ProviderScoreData,
    /// The data of an `athlete_report` record: something the athlete said.
    AthleteReport => AthleteReportData,
    /// The data of a `nutrition_entry` record: what the athlete said they ate or drank.
    NutritionEntry => NutritionEntryData,
    /// The data of an `attachment` record: a file the athlete attached.
    Attachment => AttachmentData,
    /// The data of a `benchmark_definition` record: a named test and its scoring.
    BenchmarkDefinition => BenchmarkDefinitionData,
    /// The data of a `prediction` record: a predicted benchmark score.
    Prediction => PredictionData,
    /// The data of a `prediction_result_link` record: a prediction and its result.
    PredictionResultLink => PredictionResultLinkData,
    /// The data of a `prediction_grade` record: a prediction graded against its result.
    PredictionGrade => PredictionGradeData,
    /// The data of a `prediction_error_analysis` record: why a prediction missed.
    PredictionErrorAnalysis => PredictionErrorAnalysisData,
    /// The data of a `training_plan` record.
    TrainingPlan => TrainingPlanData,
    /// The data of a `planned_session` record: one planned training session.
    PlannedSession => PlannedSessionData,
    /// The data of a `coaching_note` record.
    CoachingNote => CoachingNoteData,
    /// The data of a `saved_training_review` record: a review of training over a range of dates.
    SavedTrainingReview => SavedTrainingReviewData,
    /// The data of a `goal` record.
    Goal => GoalData,
    /// The data of a `nutrition_model_interpretation` record: a reading of a nutrition entry.
    NutritionModelInterpretation => NutritionModelInterpretationData,
    /// The data of an `intensity_reference` record, such as a threshold.
    IntensityReference => IntensityReferenceData,
    /// The data of an `event` record: a race or competition.
    Event => EventData,
    /// The data of an `approval` record: the exact record versions approved.
    Approval => ApprovalData,
    /// The data of a `calculation_result` record: one saved calculation result.
    CalculationResult => CalculationResultData,
    /// The data of a `device_recording` record: one device's recording of one quantity.
    DeviceRecording => DeviceRecordingData,
    /// The data of a `nutrition_target` record: one daily amount of a nutrient.
    NutritionTarget => NutritionTargetData,
}

/// Which class of record a type belongs to: measured, athlete-reported, authored, or
/// reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordClass {
    /// Device or provider data. Requires a source.
    Measured,
    /// What the athlete said. Cannot claim a source.
    AthleteReported,
    /// Plans, predictions, grades, and other authored work.
    Authored,
    /// Sources, devices, and the athlete profile.
    Reference,
}

impl RecordType {
    /// The class this record type belongs to.
    pub fn class(self) -> RecordClass {
        use RecordType::*;
        match self {
            PointMeasurement | MeasurementSample | SleepSession | WorkoutSession | BenchmarkResult
            | ProviderSummary | ProviderScore | DeviceRecording => RecordClass::Measured,
            AthleteReport | NutritionEntry | Attachment => RecordClass::AthleteReported,
            BenchmarkDefinition
            | Prediction
            | PredictionResultLink
            | PredictionGrade
            | PredictionErrorAnalysis
            | TrainingPlan
            | PlannedSession
            | CoachingNote
            | SavedTrainingReview
            | Goal
            | NutritionModelInterpretation
            | IntensityReference
            | Event
            | Approval
            | CalculationResult
            | NutritionTarget => RecordClass::Authored,
            AthleteProfile | Source | SourceDevice => RecordClass::Reference,
        }
    }
}

/// The record types a coach may author and change (D255, spec section 4.12).
/// A coach writes advice, like an agent. A coach never writes a measured
/// record or an athlete report, so the two-tier wall holds.
pub const COACH_RECORD_TYPES: &[RecordType] = &[
    RecordType::CoachingNote,
    RecordType::TrainingPlan,
    RecordType::PlannedSession,
    RecordType::Approval,
    RecordType::IntensityReference,
    RecordType::Event,
    RecordType::NutritionTarget,
];

impl RecordType {
    /// Whether a coach may author this type or change one of its records.
    pub fn coach_may_write(self) -> bool {
        COACH_RECORD_TYPES.contains(&self)
    }
}

/// The refusal for a coach named on any other record type.
pub fn coach_record_type_message(record_type: &str) -> String {
    format!(
        "A coach may write only coaching_note, training_plan, planned_session, approval, intensity_reference, event, and nutrition_target records, not {record_type}"
    )
}

/// The refusal for a deletion by a coach. A coach cannot delete history (D255).
pub const COACH_DELETION_MESSAGE: &str = "A coach cannot delete a record";

/// The refusal for an actor who cannot change a record of this type.
pub fn actor_problem(actor: &RecordActor, record_type: RecordType) -> Option<String> {
    (actor.is_coach() && !record_type.coach_may_write()).then(|| coach_record_type_message(record_type.as_str()))
}

/// Whether a JSON actor or author names a coach.
pub fn names_coach(value: Option<&Value>) -> bool {
    value.and_then(|value| value.get("author_type")).and_then(Value::as_str) == Some("coach")
}

/// The places in a record, revision, or deletion where an actor or author
/// is written: a revision's `changed_by`, a deletion's `deleted_by`, an
/// authored record's author, and a link's `created_by`.
pub const ACTOR_PATHS: &[&[&str]] =
    &[&["changed_by"], &["deleted_by"], &["data", "authorship", "author"], &["data", "created_by"]];

/// The actor paths of `value` that name a coach.
pub fn coach_paths(value: &Value) -> impl Iterator<Item = &'static [&'static str]> + '_ {
    ACTOR_PATHS
        .iter()
        .copied()
        .filter(move |path| names_coach(path.iter().try_fold(value, |current, key| current.get(*key))))
}

impl RecordData {
    /// The measured-record source, when the type has one.
    pub fn source_id(&self) -> Option<&str> {
        match self {
            RecordData::PointMeasurement(data) => Some(&data.source_id),
            RecordData::MeasurementSample(data) => Some(&data.source_id),
            RecordData::SleepSession(data) => Some(&data.source_id),
            RecordData::WorkoutSession(data) => Some(&data.source_id),
            RecordData::BenchmarkResult(data) => Some(&data.source_id),
            RecordData::ProviderSummary(data) => Some(&data.source_id),
            RecordData::ProviderScore(data) => Some(&data.source_id),
            RecordData::SourceDevice(data) => Some(&data.source_id),
            RecordData::DeviceRecording(data) => Some(&data.source_id),
            _ => None,
        }
    }

    /// The provider reporting periods, for measured types.
    pub fn provider_reporting_periods(&self) -> &[ProviderReportingPeriod] {
        let periods = match self {
            RecordData::PointMeasurement(data) => &data.provider_reporting_periods,
            RecordData::MeasurementSample(data) => &data.provider_reporting_periods,
            RecordData::SleepSession(data) => &data.provider_reporting_periods,
            RecordData::WorkoutSession(data) => &data.provider_reporting_periods,
            RecordData::BenchmarkResult(data) => &data.provider_reporting_periods,
            RecordData::ProviderSummary(data) => &data.provider_reporting_periods,
            RecordData::ProviderScore(data) => &data.provider_reporting_periods,
            RecordData::DeviceRecording(data) => &data.provider_reporting_periods,
            _ => return &[],
        };
        periods.as_deref().unwrap_or(&[])
    }

    /// Authorship metadata, for authored types that carry it.
    pub fn authorship(&self) -> Option<&AuthoredRecordMetadata> {
        match self {
            RecordData::BenchmarkDefinition(data) => Some(&data.authorship),
            RecordData::Prediction(data) => Some(&data.authorship),
            RecordData::PredictionGrade(data) => Some(&data.authorship),
            RecordData::PredictionErrorAnalysis(data) => Some(&data.authorship),
            RecordData::TrainingPlan(data) => Some(&data.authorship),
            RecordData::PlannedSession(data) => Some(&data.authorship),
            RecordData::CoachingNote(data) => Some(&data.authorship),
            RecordData::SavedTrainingReview(data) => Some(&data.authorship),
            RecordData::Goal(data) => Some(&data.authorship),
            RecordData::NutritionModelInterpretation(data) => Some(&data.authorship),
            RecordData::IntensityReference(data) => Some(&data.authorship),
            RecordData::Event(data) => Some(&data.authorship),
            RecordData::Approval(data) => Some(&data.authorship),
            RecordData::CalculationResult(data) => Some(&data.authorship),
            RecordData::NutritionTarget(data) => Some(&data.authorship),
            _ => None,
        }
    }

    /// The references this record makes to other records from inside its
    /// data, in data order. They are stored in `record_links` (SQL schema 8).
    pub fn record_links(&self) -> Vec<RecordLink> {
        match self {
            RecordData::IntensityReference(data) => data.record_links(),
            RecordData::Event(data) => data.record_links(),
            RecordData::Approval(data) => data.record_links(),
            RecordData::PlannedSession(data) => {
                let mut links = Vec::new();
                for block in &data.blocks {
                    super::training::block_target_links(&crate::json::to_value(block), &mut links);
                }
                links
            }
            _ => Vec::new(),
        }
    }

    /// Attachment IDs referenced by athlete-reported types.
    pub fn attachment_ids(&self) -> &[String] {
        match self {
            RecordData::AthleteReport(data) => data.attachment_ids.as_deref().unwrap_or(&[]),
            RecordData::NutritionEntry(data) => data.attachment_ids.as_deref().unwrap_or(&[]),
            _ => &[],
        }
    }

    /// The compact stored JSON text for this data.
    pub fn to_json(&self) -> String {
        crate::json::to_string(&self.to_value())
    }
}

/// Optional record extensions, validated against the published limits.
pub type Extensions = crate::json::JsonObject;

/// The current state of a record.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CurrentRecord {
    /// The record's ID, a lowercase UUID version 7. It never changes.
    pub record_id: String,
    /// When the record was created, a UTC instant such as `2026-01-02T03:04:05.678Z`.
    pub created_at: String,
    /// The number of the latest retained revision, from 1 up.
    pub current_revision: u64,
    /// True when a normal deletion hides the record from current views. Its data and
    /// history remain.
    pub is_deleted: bool,
    /// Namespaced extension values, with keys such as `org.example/widget`. Absent when
    /// the record has none.
    pub extensions: Option<Extensions>,
    /// The record's complete current data. Its variant gives the record type.
    pub data: RecordData,
}

impl CurrentRecord {
    /// The record's type, read from its data.
    pub fn record_type(&self) -> RecordType {
        self.data.record_type()
    }

    /// Validate and decode a current record.
    pub fn from_value(value: &Value) -> Result<Self, ValidationError> {
        current_record_schema().validate(value)?;
        Self::from_checked(value)
    }

    /// Validate a current record that must not be a measurement sample.
    pub fn from_value_non_sample(value: &Value) -> Result<Self, ValidationError> {
        non_sample_record_schema().validate(value)?;
        Self::from_checked(value)
    }

    /// Decode a value that already passed this record's published shape, for
    /// example an item of a package file whose schema checked every item.
    /// The check is not repeated.
    pub fn from_checked(value: &Value) -> Result<Self, ValidationError> {
        let record_type = record_type_of(value)?;
        Ok(CurrentRecord {
            record_id: string_field(value, "record_id"),
            created_at: string_field(value, "created_at"),
            current_revision: value["current_revision"].as_f64().unwrap_or(0.0) as u64,
            is_deleted: value["is_deleted"].as_bool().unwrap_or(false),
            extensions: value.get("extensions").and_then(Value::as_object).cloned().map(crate::json::JsonObject),
            data: RecordData::from_checked(record_type, &value["data"])?,
        })
    }

    /// The record with fields in published order.
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("record_id".into(), Value::String(self.record_id.clone()));
        map.insert("created_at".into(), Value::String(self.created_at.clone()));
        map.insert("current_revision".into(), Value::from(self.current_revision));
        map.insert("is_deleted".into(), Value::Bool(self.is_deleted));
        if let Some(extensions) = &self.extensions {
            map.insert("extensions".into(), Value::Object(extensions.0.clone()));
        }
        map.insert("record_type".into(), Value::String(self.record_type().as_str().into()));
        map.insert("data".into(), self.data.to_value());
        Value::Object(map)
    }
}

/// One retained revision of a record.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RecordRevision {
    /// The ID of the record this revision belongs to.
    pub record_id: String,
    /// This revision's number, from 1 up.
    pub revision: u64,
    /// The revision before this one: absent for revision 1, otherwise `revision - 1`.
    pub previous_revision: Option<u64>,
    /// When this state became available to the database, a UTC instant such as
    /// `2026-01-02T03:04:05.678Z`. It cannot be earlier than the previous revision's.
    pub became_known_at: String,
    /// How this state became known to the database.
    pub became_known_at_basis: BecameKnownAtBasis,
    /// Who made the change.
    pub changed_by: RecordActor,
    /// The complete record data at this revision.
    pub data: RecordData,
    /// The record's extension values at this revision. Absent when it had none.
    pub extensions: Option<Extensions>,
}

impl RecordRevision {
    /// The record's type, read from the revision's data.
    pub fn record_type(&self) -> RecordType {
        self.data.record_type()
    }

    /// Validate and decode a retained revision.
    pub fn from_value(value: &Value) -> Result<Self, ValidationError> {
        record_revision_schema().validate(value)?;
        Self::from_checked(value)
    }

    /// Validate and decode a retained revision that must not be a measurement sample.
    pub fn from_value_non_sample(value: &Value) -> Result<Self, ValidationError> {
        non_sample_revision_schema().validate(value)?;
        Self::from_checked(value)
    }

    /// Decode a value that already passed this revision's published shape.
    /// The check is not repeated. `RecordRevision` is a plain union of 24
    /// variants, so checking it again tries every earlier variant first.
    pub fn from_checked(value: &Value) -> Result<Self, ValidationError> {
        let record_type = record_type_of(value)?;
        Ok(RecordRevision {
            record_id: string_field(value, "record_id"),
            revision: value["revision"].as_f64().unwrap_or(0.0) as u64,
            previous_revision: value["previous_revision"].as_f64().map(|number| number as u64),
            became_known_at: string_field(value, "became_known_at"),
            became_known_at_basis: from_checked_value(&value["became_known_at_basis"])?,
            changed_by: from_checked_value(&value["changed_by"])?,
            data: RecordData::from_checked(record_type, &value["data"])?,
            extensions: value.get("extensions").and_then(Value::as_object).cloned().map(crate::json::JsonObject),
        })
    }

    /// The revision as JSON, with fields in published order.
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("record_id".into(), Value::String(self.record_id.clone()));
        map.insert("revision".into(), Value::from(self.revision));
        map.insert("previous_revision".into(), self.previous_revision.map_or(Value::Null, Value::from));
        map.insert("became_known_at".into(), Value::String(self.became_known_at.clone()));
        map.insert("became_known_at_basis".into(), Value::String(self.became_known_at_basis.as_str().into()));
        map.insert("changed_by".into(), crate::json::to_value(&self.changed_by));
        map.insert("record_type".into(), Value::String(self.record_type().as_str().into()));
        map.insert("data".into(), self.data.to_value());
        if let Some(extensions) = &self.extensions {
            map.insert("extensions".into(), Value::Object(extensions.0.clone()));
        }
        Value::Object(map)
    }
}

fn string_field(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn record_type_of(value: &Value) -> Result<RecordType, ValidationError> {
    value
        .get("record_type")
        .and_then(Value::as_str)
        .and_then(RecordType::parse)
        .ok_or_else(|| ValidationError::single(vec![PathSegment::Key("record_type".into())], "Unknown record type"))
}

model_object! {
    /// A normal deletion. The record and its history stay; the record is hidden.
    pub struct RecordDeletion {
        /// The ID of the deleted record.
        record_id: String = record_id(),
        /// The revision that was current when the record was deleted.
        record_revision: u64 = revision_number(),
        /// When the record was deleted, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        deleted_at: String = utc_timestamp(),
        /// Who deleted the record. A coach cannot delete a record.
        deleted_by: RecordActor,
    }
    refine(refine_deletion_actor)
}

fn refine_deletion_actor(value: &Value, issues: &mut Vec<Issue>) {
    if names_coach(value.get("deleted_by")) {
        custom(issues, &["deleted_by"], COACH_DELETION_MESSAGE);
    }
}

model_object! {
    /// The value-free trace a privacy erasure leaves behind.
    pub struct RecordErasureMarker {
        /// The ID of the erased record.
        record_id: String = record_id(),
        /// When the record was erased, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        erased_at: String = utc_timestamp(),
        /// Why the record was erased.
        reason_code: ErasureReasonCode,
    }
}

model_object! {
    /// A provider matching key. It is separate from the stable record ID.
    pub struct RecordImportKey {
        /// The ID of the record this key matches.
        record_id: String = record_id(),
        /// The versioned import recipe that made the key, such as `apple_health/v1`.
        match_key_method: String,
        /// The key the import route builds from the source's data. One key matches one
        /// record.
        match_key: String,
        /// When the key was recorded, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        imported_at: String = utc_timestamp(),
    }
}

// ---- Record and revision shapes ------------------------------------------

fn refine_record_extensions(value: &Value, issues: &mut Vec<Issue>) {
    let record_type = value.get("record_type").and_then(Value::as_str).unwrap_or_default();
    if let Some(message) = extensions::source_claim_problem(record_type, value.get("extensions")) {
        custom(issues, &["extensions"], message);
    }
}

/// A coach may author or change only the types in `COACH_RECORD_TYPES`.
fn refine_coach_actor(value: &Value, issues: &mut Vec<Issue>) {
    let record_type = value.get("record_type").and_then(Value::as_str).unwrap_or_default();
    if RecordType::parse(record_type).is_some_and(RecordType::coach_may_write) {
        return;
    }
    for path in coach_paths(value) {
        custom(issues, path, coach_record_type_message(record_type));
    }
}

fn refine_previous_revision(value: &Value, issues: &mut Vec<Issue>) {
    let revision = value.get("revision").and_then(Value::as_f64);
    let previous = value.get("previous_revision");
    let ok = match (revision, previous) {
        (Some(revision), Some(Value::Null)) => revision == 1.0,
        (Some(revision), Some(previous)) => previous.as_f64() == Some(revision - 1.0) && revision != 1.0,
        _ => false,
    };
    if !ok {
        custom(
            issues,
            &["previous_revision"],
            "previous_revision must be null for revision 1 or the prior revision number",
        );
    }
}

/// What `extensions` holds, on a record and on a revision.
const EXTENSIONS_DESCRIPTION: &str = "Extra values under names such as `owner.example/name`. They take the class of their record, so an athlete report's extensions cannot name a source.";

fn envelope_field(name: &'static str, schema: SchemaRef, optional: bool, description: &'static str) -> Field {
    Field { name, schema, optional, description }
}

/// The current-record shape for one record type.
pub fn current_record_variant(record_type: RecordType) -> SchemaRef {
    static VARIANTS: LazyLock<Vec<SchemaRef>> = LazyLock::new(|| {
        RecordType::ALL
            .iter()
            .map(|record_type| {
                let fields = vec![
                    envelope_field("record_id", record_id(), false, "The record's ID. It never changes."),
                    envelope_field("created_at", utc_timestamp(), false, "When the record was created, a UTC instant such as `2026-01-02T03:04:05.678Z`."),
                    envelope_field("current_revision", revision_number(), false, "The number of the latest revision kept, from 1 up."),
                    envelope_field("is_deleted", super::schema::boolean(), false, "True when the record was deleted. A deleted record is hidden from current views, and its data and revisions stay."),
                    envelope_field("extensions", extensions::record_extensions(), true, EXTENSIONS_DESCRIPTION),
                    envelope_field("record_type", literal(record_type.as_str()), false, "The record type. It selects the shape of `data`."),
                    envelope_field("data", data_schema(*record_type), false, "The record's current data. Its fields depend on the record type."),
                ];
                leak(Schema::new(Kind::Object { fields }).refine(refine_record_extensions).refine(refine_coach_actor))
            })
            .collect()
    });
    VARIANTS[record_type_index(record_type)]
}

/// The revision shape for one record type.
pub fn revision_variant(record_type: RecordType) -> SchemaRef {
    static VARIANTS: LazyLock<Vec<SchemaRef>> = LazyLock::new(|| {
        RecordType::ALL
            .iter()
            .map(|record_type| {
                let fields = vec![
                    envelope_field("record_id", record_id(), false, "The ID of the record this revision belongs to."),
                    envelope_field("revision", revision_number(), false, "This revision's number, from 1 up."),
                    envelope_field("previous_revision", previous_revision(), false, "`null` for revision 1, and otherwise the number before this one."),
                    envelope_field("became_known_at", utc_timestamp(), false, "When this state became available to the database, a UTC instant. A correction cannot be earlier than the revision before it."),
                    envelope_field("became_known_at_basis", BecameKnownAtBasis::schema(), false, "How the state arrived: a local write, a provider import, a package restore, or a package merge."),
                    envelope_field("changed_by", RecordActor::schema(), false, "Who made the change: the athlete, an agent, a tool, or a coach."),
                    envelope_field("record_type", literal(record_type.as_str()), false, "The record type. It must match the current record."),
                    envelope_field("data", data_schema(*record_type), false, "The record's complete data at this revision."),
                    envelope_field("extensions", extensions::record_extensions(), true, EXTENSIONS_DESCRIPTION),
                ];
                leak(
                    Schema::new(Kind::Object { fields })
                        .refine(refine_previous_revision)
                        .refine(refine_record_extensions)
                        .refine(refine_coach_actor),
                )
            })
            .collect()
    });
    VARIANTS[record_type_index(record_type)]
}

fn record_type_index(record_type: RecordType) -> usize {
    RecordType::ALL.iter().position(|item| *item == record_type).expect("known record type")
}

fn non_sample_types() -> impl Iterator<Item = RecordType> {
    RecordType::ALL.iter().copied().filter(|record_type| *record_type != RecordType::MeasurementSample)
}

/// `CurrentRecord`: a discriminated union on `record_type`.
pub fn current_record_schema() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        let mut options: Vec<(&'static str, SchemaRef)> =
            non_sample_types().map(|t| (t.as_str(), current_record_variant(t))).collect();
        options.push(("measurement_sample", current_record_variant(RecordType::MeasurementSample)));
        Schema::new(Kind::Discriminated { key: "record_type", options })
    });
    &SCHEMA
}

/// `NonSampleRecord`: every current-record type except measurement samples.
pub fn non_sample_record_schema() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        let options = non_sample_types().map(|t| (t.as_str(), current_record_variant(t))).collect();
        Schema::new(Kind::Discriminated { key: "record_type", options })
    });
    &SCHEMA
}

/// `RecordRevision`: a plain union of every revision variant.
pub fn record_revision_schema() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        let mut options: Vec<SchemaRef> = non_sample_types().map(revision_variant).collect();
        options.push(revision_variant(RecordType::MeasurementSample));
        Schema::new(Kind::Union(options))
    });
    &SCHEMA
}

/// `NonSampleRecordRevision`.
pub fn non_sample_revision_schema() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> =
        LazyLock::new(|| Schema::new(Kind::Union(non_sample_types().map(revision_variant).collect())));
    &SCHEMA
}

/// `MeasurementSampleRecord`: the current-record shape for a measurement sample.
pub fn measurement_sample_record_schema() -> SchemaRef {
    current_record_variant(RecordType::MeasurementSample)
}

/// `MeasurementSampleRevision`: the revision shape for a measurement sample.
pub fn measurement_sample_revision_schema() -> SchemaRef {
    revision_variant(RecordType::MeasurementSample)
}
