//! The classification table: which category each part of a record belongs to
//! (D340, D341, D342).
//!
//! A record has a main class, read from its record type and, where the type
//! holds several kinds of data, from its quantity, report type, or name. Each
//! field of the record's data has a rule. A rule keeps the field with the
//! record, puts it in another category, treats it as free text, or follows
//! links. Supplied fields, extensions, and summary names are classified by
//! their key or name. Anything this table does not name is unclassified and
//! never shared.

use crate::json::Value;
use crate::model::{AthleteReportType, PointMeasurementType, RecordType, RecordingQuantity, SeriesQuantity};

use super::category::{Category, DetailLevel};
use super::names;

/// Where one part of a record belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// A category, at the detail level a permission needs to see it.
    In(Category, DetailLevel),
    /// Account identity: never shared.
    NeverShared,
    /// Not classified: never shared until a release classifies it.
    Unclassified,
}

impl Class {
    /// The category, when the part has one.
    pub fn category(self) -> Option<Category> {
        match self {
            Class::In(category, _) => Some(category),
            _ => None,
        }
    }
}

const fn summary(category: Category) -> Class {
    Class::In(category, DetailLevel::Summary)
}

const fn detail(category: Category) -> Class {
    Class::In(category, DetailLevel::Detail)
}

/// The rule for one field of a record's data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldRule {
    /// Part of the record's own class.
    Record,
    /// In this class, whatever the record's class is.
    In(Class),
    /// Free text: `personal_notes` (D342).
    FreeText,
    /// `supplied_fields`: each key by the supplied-field table.
    Supplied,
    /// A list of source-reported summaries: each item by its `summary_type`.
    Summaries,
    /// A workout's laps: each kept with the record; their summaries by name.
    Segments,
    /// One record ID. Kept only when the recipient can see that record.
    Link,
    /// A list of record IDs. Each kept only when the recipient can see it.
    Links,
    /// The authorship of an authored record. Another person's name is account
    /// identity; evidence links follow the link rule.
    Authorship,
    /// Who made a change. Another person's name is account identity.
    Actor,
    /// An object whose own fields each have a rule, such as the athlete's
    /// preferences, whose `communication` is free text. A field the list does
    /// not name is unclassified and never shared. An object left with no field
    /// is left out.
    Parts(&'static [(&'static str, FieldRule)]),
    /// `source_id`: kept, because every measured record names one and a random
    /// ID alone says nothing.
    SourceId,
}

use Category as C;
use FieldRule::*;

/// The fields every measured record shares.
const MEASURED: &[(&str, FieldRule)] = &[
    ("source_id", SourceId),
    ("provider_record_id", Record),
    ("provider_reporting_periods", Record),
    ("received_at", Record),
    ("received_at_basis", Record),
    ("supplied_fields", Supplied),
    ("field_basis", Record),
];

/// The parts of the athlete's preferences (D297).
const PREFERENCES: &[(&str, FieldRule)] = &[
    ("main_sports", Record),
    ("machine_defaults", Record),
    ("follow_up_questions", Record),
    ("communication", FreeText),
];

/// The parts of the athlete's training schedule (D371, D373).
const TRAINING_SCHEDULE: &[(&str, FieldRule)] =
    &[("days_per_week", Record), ("session_duration_s", Record), ("preferred_days", Record), ("note", FreeText)];

/// The parts of the athlete's food needs (D371, D373). A food allergy or
/// intolerance is health information: `clinical_records`.
const NUTRITION_NEEDS: &[(&str, FieldRule)] = &[
    ("diets", In(Class::In(C::Nutrition, DetailLevel::Summary))),
    ("food_allergies", In(Class::In(C::ClinicalRecords, DetailLevel::Summary))),
    ("food_intolerances", In(Class::In(C::ClinicalRecords, DetailLevel::Summary))),
    ("foods_avoided", In(Class::In(C::Nutrition, DetailLevel::Summary))),
];

/// The rules for each record type's own fields, after the shared ones.
pub fn field_rules(record_type: RecordType) -> &'static [(&'static str, FieldRule)] {
    match record_type {
        RecordType::AthleteProfile => &[
            ("name", Record),
            ("birth_year", Record),
            ("sex", Record),
            ("display_units", Record),
            ("default_time_zone", In(Class::In(C::Location, DetailLevel::Summary))),
            ("preferences", Parts(PREFERENCES)),
            ("equipment", Record),
            ("training_schedule", Parts(TRAINING_SCHEDULE)),
            ("nutrition", Parts(NUTRITION_NEEDS)),
        ],
        RecordType::Source => &[
            ("source_type", Record),
            ("data_writer", Record),
            ("data_route", Record),
            ("vendor", Record),
            ("sensor_type", Record),
            ("detail", Record),
            ("supplied_fields", Supplied),
        ],
        RecordType::SourceDevice => &[
            ("source_id", SourceId),
            ("name", FreeText),
            ("manufacturer", Record),
            ("model", Record),
            ("hardware", Record),
            ("serial_number", In(Class::NeverShared)),
            ("coverage_start_date", Record),
            ("coverage_end_date", Record),
            ("accepted_record_count", Record),
        ],
        RecordType::PointMeasurement => &[
            ("quantity", Record),
            ("recorded_at", Record),
            ("input_timestamp", Record),
            ("value", Record),
            ("calculations", Record),
        ],
        RecordType::MeasurementSample => &[
            ("quantity", Record),
            ("recorded_at", Record),
            ("input_timestamp", Record),
            ("value", Record),
            ("duration_ms", Record),
            ("timestamp_base_text", Record),
            ("timestamp_reconstruction_method", Record),
        ],
        RecordType::SleepSession => &[
            ("start_at", Record),
            ("end_at", Record),
            ("input_start_timestamp", Record),
            ("input_end_timestamp", Record),
            ("source_reported_summaries", Summaries),
            ("asleep_seconds", Record),
            ("in_bed_seconds", Record),
            ("interruptions", Record),
            ("stage_minutes", Record),
        ],
        RecordType::WorkoutSession => &[
            ("start_at", Record),
            ("end_at", Record),
            ("input_start_timestamp", Record),
            ("input_end_timestamp", Record),
            ("activity_type", Record),
            ("name", FreeText),
            ("description", FreeText),
            ("text_result", FreeText),
            ("maximum_heart_rate_bpm", In(Class::In(C::TrainingPerformance, DetailLevel::Summary))),
            ("resting_heart_rate_bpm", In(Class::In(C::DailyHeart, DetailLevel::Summary))),
            ("heart_rate_samples", In(Class::In(C::WorkoutStreams, DetailLevel::Detail))),
            ("sets", Record),
            ("route", In(Class::In(C::Location, DetailLevel::Detail))),
            ("source_reported_summaries", Summaries),
            ("segments", Segments),
            ("sport", Record),
            ("machine", Record),
            ("machine_details", Record),
            ("environment", Record),
            ("original_file", Record),
        ],
        RecordType::BenchmarkResult => &[
            ("benchmark_definition_id", Link),
            ("recorded_at", Record),
            ("input_timestamp", Record),
            ("score", Record),
            ("input_score_text", Record),
            ("scaling", Record),
            ("workout_session_id", Link),
            ("segments", Record),
        ],
        RecordType::ProviderSummary => {
            &[("summary_type", Record), ("value", Record), ("recorded_at", Record), ("input_timestamp", Record)]
        }
        RecordType::ProviderScore => &[
            ("metric", Record),
            ("value", Record),
            ("scale", Record),
            ("recorded_at", Record),
            ("input_timestamp", Record),
        ],
        RecordType::AthleteReport => &[
            ("report_type", Record),
            ("reported_at", Record),
            ("input_reported_at", Record),
            ("reported_via", Record),
            ("rating", Record),
            ("rating_scale", Record),
            ("body_region", Record),
            ("note", FreeText),
            ("duration_seconds", Record),
            ("attachment_ids", Links),
            ("workout_session_id", Link),
            ("side", Record),
            ("onset", Record),
            ("onset_date", Record),
            ("problem_status", Record),
            ("training_impact", Record),
            ("first_report_id", Link),
        ],
        RecordType::NutritionEntry => &[
            ("reported_at", Record),
            ("input_reported_at", Record),
            ("reported_via", Record),
            ("athlete_description", FreeText),
            ("reported_items", Record),
            ("attachment_ids", Links),
        ],
        RecordType::Attachment => &[
            ("file_name", FreeText),
            ("media_type", Record),
            ("byte_count", Record),
            ("sha256", Record),
            ("description", FreeText),
        ],
        RecordType::BenchmarkDefinition => &[
            ("authorship", Authorship),
            ("benchmark_key", Record),
            ("benchmark_type", Record),
            ("score_type", Record),
            ("definition", Record),
            ("tags", Record),
            ("score_duration_s", Record),
        ],
        RecordType::Prediction => &[
            ("authorship", Authorship),
            ("benchmark_definition_id", Link),
            ("predicted_score", Record),
            ("predicted_range", Record),
            ("confidence", Record),
            ("reasoning", Record),
        ],
        RecordType::PredictionResultLink => &[
            ("prediction", Record),
            ("benchmark_result", Record),
            ("created_by", Actor),
            ("linked_at", Record),
            ("content_version", Record),
            ("status", Record),
        ],
        RecordType::PredictionGrade => &[
            ("authorship", Authorship),
            ("prediction_result_link", Record),
            ("signed_error", Record),
            ("absolute_error_percentage", Record),
            ("result_in_predicted_range", Record),
            ("predicted_score", Record),
            ("actual_score", Record),
        ],
        RecordType::PredictionErrorAnalysis => &[
            ("authorship", Authorship),
            ("prediction_grade", Record),
            ("error_direction", Record),
            ("error_severity", Record),
            ("causes", Record),
            ("unexplained", Record),
            ("lesson", Record),
        ],
        RecordType::TrainingPlan => &[
            ("authorship", Authorship),
            ("title", Record),
            ("objective", Record),
            ("start_date", Record),
            ("end_date", Record),
            ("event_id", Link),
        ],
        RecordType::PlannedSession => &[
            ("authorship", Authorship),
            ("training_plan_id", Link),
            ("title", Record),
            ("scheduled_date", Record),
            ("scheduled_start_at", Record),
            ("activity_type", Record),
            ("blocks", Record),
            ("completion_status", Record),
            ("completed_workout_session_id", Link),
            ("sport", Record),
            ("machine", Record),
            ("machine_details", Record),
        ],
        RecordType::CoachingNote => &[
            ("authorship", Authorship),
            ("title", Record),
            ("note", Record),
            ("applies_from", Record),
            ("applies_to", Record),
        ],
        RecordType::SavedTrainingReview => &[
            ("authorship", Authorship),
            ("period_start", Record),
            ("period_end", Record),
            ("summary", Record),
            ("recommendations", Record),
        ],
        RecordType::Goal => &[
            ("authorship", Authorship),
            ("title", Record),
            ("description", Record),
            ("target_date", Record),
            ("target_benchmark_definition_id", Link),
            ("target_score", Record),
            ("event_id", Link),
        ],
        RecordType::NutritionModelInterpretation => &[
            ("authorship", Authorship),
            ("nutrition_entry_id", Link),
            ("confidence", Record),
            ("interpreted_items", Record),
            ("explanation", Record),
        ],
        RecordType::IntensityReference => &[
            ("authorship", Authorship),
            ("quantity", Record),
            ("value", Record),
            ("unit", Record),
            ("sport", Record),
            ("machine", Record),
            ("machine_details", Record),
            ("movement", Record),
            ("effective_date", Record),
            ("basis", Record),
            ("method", Record),
            ("environment", Record),
            ("after", Record),
            ("note", Record),
        ],
        RecordType::Event => &[
            ("authorship", Authorship),
            ("title", Record),
            ("completion_status", Record),
            ("start_date", Record),
            ("end_date", Record),
            ("start_at", Record),
            ("priority", Record),
            ("event_type", Record),
            ("segments", Record),
            ("expected_environment", Record),
            ("key_efforts", Record),
            ("description", Record),
            ("result_record_ids", Links),
        ],
        RecordType::Approval => &[("authorship", Authorship), ("subjects", Record), ("note", Record)],
        RecordType::CalculationResult => &[
            ("authorship", Authorship),
            ("calculation", Record),
            ("method", Record),
            ("method_file_sha256", Record),
            ("parameters", Record),
            ("period_start", Record),
            ("period_end", Record),
            ("results", Record),
            ("note", Record),
        ],
        RecordType::DeviceRecording => &[
            ("quantity", Record),
            ("unit", Record),
            ("reading_kind", Record),
            ("start_at", Record),
            ("end_at", Record),
            ("input_start_timestamp", Record),
            ("window_ms", Record),
            ("reading_count", Record),
            ("workout_session_id", Link),
            ("source_device_id", Link),
            ("computed_by_source", Record),
            ("pauses", Record),
            ("blocks", Record),
        ],
        RecordType::NutritionTarget => &[
            ("authorship", Authorship),
            ("nutrient_name", Record),
            ("amount", Record),
            ("unit", Record),
            ("effective_date", Record),
            ("note", Record),
        ],
    }
}

/// Whether a record type has the fields every measured record shares.
pub fn is_measured(record_type: RecordType) -> bool {
    matches!(
        record_type,
        RecordType::PointMeasurement
            | RecordType::MeasurementSample
            | RecordType::SleepSession
            | RecordType::WorkoutSession
            | RecordType::BenchmarkResult
            | RecordType::ProviderSummary
            | RecordType::ProviderScore
            | RecordType::DeviceRecording
    )
}

/// The rule for one field of a record type's data, or `None` when the table
/// does not name the field. A field the table does not name is never shared.
pub fn field_rule(record_type: RecordType, field: &str) -> Option<FieldRule> {
    let shared = if is_measured(record_type) { MEASURED } else { &[] };
    shared.iter().chain(field_rules(record_type)).find(|(name, _)| *name == field).map(|(_, rule)| *rule)
}

/// The category of a point measurement quantity.
pub fn point_quantity_class(quantity: PointMeasurementType) -> Class {
    use PointMeasurementType as Q;
    summary(match quantity {
        Q::HrvRmssd | Q::HrvSdnn | Q::RestingHeartRate | Q::HrRecovery | Q::WalkingHeartRate => C::DailyHeart,
        Q::BodyWeight | Q::Height => C::BodySize,
        Q::LeanBodyMass | Q::BodyFatPercentage => C::BodyComposition,
        Q::RespiratoryRate | Q::OxygenSaturation => C::DailyRecovery,
        Q::Vo2Max => C::TrainingPerformance,
        Q::BodyTemperature | Q::SkinTemperature | Q::WristTemperatureSleeping | Q::TemperatureDeviation => {
            C::Temperature
        }
        Q::BloodPressureSystolic | Q::BloodPressureDiastolic => C::BloodPressure,
    })
}

/// The category of a measurement sample quantity. Samples are readings, so
/// they need the detail level.
pub fn series_quantity_class(quantity: SeriesQuantity) -> Class {
    use SeriesQuantity as Q;
    detail(match quantity {
        Q::HeartRate | Q::HrvBeats | Q::HrvSdnn => C::ContinuousHeart,
        Q::EcgBeats => C::CardiacMedical,
        Q::RespiratoryRate | Q::OxygenSaturation => C::DailyRecovery,
        Q::Steps
        | Q::ActiveEnergy
        | Q::DistanceWalkingRunning
        | Q::DistanceCycling
        | Q::DistanceSwimming
        | Q::PhysicalEffort
        | Q::BasalEnergy
        | Q::ExerciseTime
        | Q::FlightsClimbed
        | Q::TimeInDaylight => C::DailyActivity,
        Q::RunningSpeed
        | Q::RunningPower
        | Q::RunningStrideLength
        | Q::RunningVerticalOscillation
        | Q::RunningGroundContactTime => C::WorkoutStreams,
        Q::WalkingSpeed | Q::WalkingStepLength | Q::WalkingAsymmetryPercentage => C::MobilityAndFalls,
    })
}

/// The category of a device recording. A position recording is always
/// `location`. Any other recording that belongs to a workout is
/// `workout_streams`; one that belongs to no workout takes the category of
/// readings through the day (gap 1 of issue 76).
pub fn recording_class(quantity: RecordingQuantity, in_workout: bool) -> Class {
    use RecordingQuantity as Q;
    detail(match (quantity, in_workout) {
        (Q::Position, _) => C::Location,
        (_, true) => C::WorkoutStreams,
        (Q::HeartRate, false) => C::ContinuousHeart,
        (Q::Altitude | Q::Temperature, false) => C::EnvironmentExposure,
        (Q::Power | Q::Cadence | Q::Speed | Q::Distance, false) => C::DailyActivity,
    })
}

/// The category of an athlete report type.
pub fn report_type_class(report_type: AthleteReportType) -> Class {
    use AthleteReportType as R;
    summary(match report_type {
        R::SleepQuality | R::Soreness | R::Energy | R::SessionEffort => C::SessionFeedback,
        R::Stress | R::Mood => C::MoodAndStressReports,
        R::Note => C::PersonalNotes,
        R::Injury | R::Illness => C::InjuryIllness,
    })
}

/// The fields of an athlete report that carry something other than free text.
const REPORT_FACTS: &[&str] = &[
    "rating",
    "body_region",
    "duration_seconds",
    "attachment_ids",
    "workout_session_id",
    "side",
    "onset",
    "onset_date",
    "problem_status",
    "training_impact",
    "first_report_id",
];

/// The record types whose main class also needs every input's category
/// (D341).
pub fn is_derived(record_type: RecordType) -> bool {
    matches!(
        record_type,
        RecordType::Prediction
            | RecordType::PredictionResultLink
            | RecordType::PredictionGrade
            | RecordType::PredictionErrorAnalysis
            | RecordType::SavedTrainingReview
            | RecordType::NutritionModelInterpretation
            | RecordType::IntensityReference
            | RecordType::Approval
            | RecordType::CalculationResult
            | RecordType::NutritionTarget
    )
}

fn str_at<'a>(data: &'a Value, key: &str) -> Option<&'a str> {
    data.get(key).and_then(Value::as_str)
}

/// The main class of a record from its type and data. A derived record also
/// needs its inputs' categories; see [`derived_inputs`].
pub fn record_class(record_type: RecordType, data: &Value) -> Class {
    match record_type {
        RecordType::AthleteProfile => summary(C::ProfileBasics),
        RecordType::Source | RecordType::SourceDevice => summary(C::DevicesAndConnections),
        RecordType::PointMeasurement => str_at(data, "quantity")
            .and_then(PointMeasurementType::parse)
            .map_or(Class::Unclassified, point_quantity_class),
        RecordType::MeasurementSample => {
            str_at(data, "quantity").and_then(SeriesQuantity::parse).map_or(Class::Unclassified, series_quantity_class)
        }
        RecordType::SleepSession => summary(C::DailySleep),
        RecordType::WorkoutSession | RecordType::BenchmarkResult | RecordType::BenchmarkDefinition => {
            summary(C::CompletedWorkouts)
        }
        RecordType::ProviderSummary => {
            str_at(data, "summary_type").map_or(Class::Unclassified, names::provider_summary_class)
        }
        RecordType::ProviderScore => str_at(data, "metric").map_or(Class::Unclassified, names::provider_score_class),
        RecordType::AthleteReport => {
            let Some(report_type) = str_at(data, "report_type").and_then(AthleteReportType::parse) else {
                return Class::Unclassified;
            };
            let problem = matches!(report_type, AthleteReportType::Injury | AthleteReportType::Illness);
            let facts = REPORT_FACTS.iter().any(|field| data.get(*field).is_some());
            // A report that holds nothing but the athlete's words is personal
            // notes as a whole (D342). An injury or illness report says what
            // happened by its type, so it keeps its category.
            if problem || facts {
                report_type_class(report_type)
            } else {
                summary(C::PersonalNotes)
            }
        }
        RecordType::NutritionEntry => {
            let items = data.get("reported_items").and_then(Value::as_array).is_some_and(|items| !items.is_empty());
            if items {
                summary(C::Nutrition)
            } else {
                summary(C::PersonalNotes)
            }
        }
        RecordType::Attachment => summary(C::AttachmentsAndFiles),
        RecordType::Prediction
        | RecordType::PredictionResultLink
        | RecordType::PredictionGrade
        | RecordType::PredictionErrorAnalysis
        | RecordType::IntensityReference => summary(C::TrainingPerformance),
        RecordType::TrainingPlan | RecordType::PlannedSession | RecordType::Approval => summary(C::PlannedWorkouts),
        RecordType::CoachingNote => summary(C::CoachingNotes),
        RecordType::SavedTrainingReview => summary(C::TrainingLoad),
        RecordType::Goal | RecordType::Event => summary(C::GoalsAndEvents),
        RecordType::NutritionModelInterpretation | RecordType::NutritionTarget => summary(C::Nutrition),
        // A saved calculation takes only its inputs' categories (D341). With
        // no inputs it is unclassified.
        RecordType::CalculationResult => {
            if derived_inputs(record_type, data).is_empty() {
                Class::Unclassified
            } else {
                summary(C::TrainingLoad)
            }
        }
        RecordType::DeviceRecording => {
            let in_workout = data.get("workout_session_id").and_then(Value::as_str).is_some();
            str_at(data, "quantity")
                .and_then(RecordingQuantity::parse)
                .map_or(Class::Unclassified, |quantity| recording_class(quantity, in_workout))
        }
    }
}

/// Whether a record type's main class says nothing on its own: a saved
/// calculation is shown under its inputs' categories only (D341).
pub fn class_is_only_inputs(record_type: RecordType) -> bool {
    record_type == RecordType::CalculationResult
}

fn reference_id(value: &Value) -> Option<String> {
    value.get("record_id").and_then(Value::as_str).map(str::to_string)
}

fn push_references(value: Option<&Value>, out: &mut Vec<String>) {
    match value {
        Some(Value::Array(items)) => out.extend(items.iter().filter_map(reference_id)),
        Some(item @ Value::Object(_)) => out.extend(reference_id(item)),
        _ => {}
    }
}

/// The records a derived record was built from, in data order (D341). Empty
/// for a record type that is not derived.
pub fn derived_inputs(record_type: RecordType, data: &Value) -> Vec<String> {
    if !is_derived(record_type) {
        return Vec::new();
    }
    let mut inputs = Vec::new();
    push_references(data.pointer("/authorship/evidence"), &mut inputs);
    match record_type {
        RecordType::Prediction => inputs.extend(str_at(data, "benchmark_definition_id").map(str::to_string)),
        RecordType::PredictionResultLink => {
            push_references(data.get("prediction"), &mut inputs);
            push_references(data.get("benchmark_result"), &mut inputs);
        }
        RecordType::PredictionGrade => push_references(data.get("prediction_result_link"), &mut inputs),
        RecordType::PredictionErrorAnalysis => {
            push_references(data.get("prediction_grade"), &mut inputs);
            for cause in data.get("causes").and_then(Value::as_array).into_iter().flatten() {
                push_references(cause.get("evidence"), &mut inputs);
            }
        }
        RecordType::NutritionModelInterpretation => {
            inputs.extend(str_at(data, "nutrition_entry_id").map(str::to_string))
        }
        RecordType::Approval => push_references(data.get("subjects"), &mut inputs),
        _ => {}
    }
    let mut seen = std::collections::BTreeSet::new();
    inputs.retain(|id| seen.insert(id.clone()));
    inputs
}

/// The day a record is about, for data windows: `YYYY-MM-DD`, or `None` for a
/// record with no day of its own, such as a source, which is always in the
/// window.
pub fn record_day(record_type: RecordType, data: &Value, created_at: Option<&str>) -> Option<String> {
    let first = |keys: &[&str]| keys.iter().find_map(|key| str_at(data, key)).map(str::to_string);
    let day = match record_type {
        RecordType::AthleteProfile
        | RecordType::Source
        | RecordType::SourceDevice
        | RecordType::BenchmarkDefinition => None,
        RecordType::PointMeasurement
        | RecordType::MeasurementSample
        | RecordType::ProviderSummary
        | RecordType::ProviderScore
        | RecordType::BenchmarkResult => first(&["recorded_at"]).or_else(|| {
            let period = data.pointer("/provider_reporting_periods/0")?;
            period.get("provider_date").or_else(|| period.get("start_at")).and_then(Value::as_str).map(str::to_string)
        }),
        RecordType::SleepSession | RecordType::WorkoutSession | RecordType::DeviceRecording => first(&["start_at"]),
        RecordType::AthleteReport | RecordType::NutritionEntry => first(&["reported_at"]),
        RecordType::Attachment => created_at.map(str::to_string),
        RecordType::IntensityReference | RecordType::NutritionTarget => first(&["effective_date"]),
        RecordType::Event => first(&["start_date"]),
        RecordType::PlannedSession => first(&["scheduled_date", "scheduled_start_at"]),
        RecordType::TrainingPlan => first(&["start_date"]),
        RecordType::Goal => first(&["target_date"]),
        RecordType::CoachingNote => first(&["applies_from"]),
        RecordType::SavedTrainingReview | RecordType::CalculationResult => first(&["period_end"]),
        RecordType::PredictionResultLink => first(&["linked_at"]),
        _ => None,
    };
    let day = day.or_else(|| data.pointer("/authorship/authored_at").and_then(Value::as_str).map(str::to_string));
    day.map(|text| text.chars().take(10).collect())
}

/// The class of a supplied field on a record type, by its key.
pub fn supplied_field_class(record_type: RecordType, key: &str, record: Class) -> Class {
    names::supplied_field_class(record_type, key, record)
}

/// The class of an extension, by its key. An extension this project
/// publishes is part of its record; any other key is unclassified.
pub fn extension_class(key: &str, record: Class) -> Class {
    if names::PUBLISHED_EXTENSIONS.contains(&key) {
        record
    } else {
        Class::Unclassified
    }
}

/// The class of a source-reported summary on a record, by its name.
pub fn source_summary_class(record_type: RecordType, name: &str, record: Class) -> Class {
    names::source_summary_class(record_type, name, record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::schema::{Kind, Shape};

    fn data_fields(record_type: RecordType) -> Vec<&'static str> {
        let schema = crate::model::data_schema(record_type);
        match &schema.kind {
            Kind::Object { fields } => fields.iter().map(|field| field.name).collect(),
            _ => panic!("{record_type} data is not an object"),
        }
    }

    #[test]
    fn every_field_of_every_record_type_has_a_rule() {
        for record_type in RecordType::ALL {
            let fields = data_fields(*record_type);
            for field in &fields {
                assert!(
                    field_rule(*record_type, field).is_some(),
                    "{record_type}.{field} has no class; add it to core/src/access/classify.rs"
                );
            }
            let shared = if is_measured(*record_type) { MEASURED } else { &[] };
            for (name, _) in shared.iter().chain(field_rules(*record_type)) {
                assert!(fields.contains(name), "{record_type}.{name} is classified but is not a field");
            }
        }
    }

    /// The field names of an object shape.
    fn object_fields(schema: crate::model::schema::SchemaRef) -> Vec<&'static str> {
        match &schema.kind {
            Kind::Object { fields } => fields.iter().map(|field| field.name).collect(),
            _ => panic!("a field with parts is an object"),
        }
    }

    /// Check the parts of an object field both ways, and the parts of its
    /// parts.
    fn check_parts(path: &str, schema: crate::model::schema::SchemaRef, rules: &[(&str, FieldRule)]) {
        let fields = object_fields(schema);
        for field in &fields {
            assert!(
                rules.iter().any(|(name, _)| name == field),
                "{path}.{field} has no class; add it to core/src/access/classify.rs"
            );
        }
        for (name, rule) in rules {
            assert!(fields.contains(name), "{path}.{name} is classified but is not a field");
            if let FieldRule::Parts(inner) = rule {
                let Kind::Object { fields } = &schema.kind else { unreachable!() };
                let field = fields.iter().find(|field| field.name == *name).expect("the field exists");
                check_parts(&format!("{path}.{name}"), field.schema, inner);
            }
        }
    }

    #[test]
    fn every_part_of_every_object_field_has_a_rule() {
        for record_type in RecordType::ALL {
            let schema = crate::model::data_schema(*record_type);
            let Kind::Object { fields } = &schema.kind else { continue };
            for (name, rule) in field_rules(*record_type) {
                if let FieldRule::Parts(rules) = rule {
                    let field = fields.iter().find(|field| field.name == *name).expect("the field exists");
                    check_parts(&format!("{record_type}.{name}"), field.schema, rules);
                }
            }
        }
    }

    #[test]
    fn every_value_of_every_closed_list_the_table_reads_has_a_class() {
        for record_type in RecordType::ALL {
            // Every record type has a main class for some data; a saved
            // calculation's class comes from its inputs.
            let _ = record_class(*record_type, &Value::Null);
        }
        for quantity in PointMeasurementType::ALL {
            assert!(point_quantity_class(*quantity).category().is_some(), "{quantity}");
        }
        for quantity in SeriesQuantity::ALL {
            assert!(series_quantity_class(*quantity).category().is_some(), "{quantity}");
        }
        for quantity in RecordingQuantity::ALL {
            assert!(recording_class(*quantity, true).category().is_some(), "{quantity}");
            assert!(recording_class(*quantity, false).category().is_some(), "{quantity}");
        }
        for report_type in AthleteReportType::ALL {
            assert!(report_type_class(*report_type).category().is_some(), "{report_type}");
        }
        let _ = RecordType::schema();
    }
}
