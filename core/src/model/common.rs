//! Shapes shared by several record types.

use std::sync::LazyLock;

use super::schema::{
    custom, leak, literal, nonnegative, positive, positive_int, string, text, Check, Field, Issue, Kind, Schema,
    SchemaRef, Shape, StringFormat,
};
use super::time;
use crate::json::Value;
use crate::{model_enum, model_object};

// ---- Checked strings ----------------------------------------------------

/// The published pattern for a record ID: a lowercase UUID version 7.
pub const RECORD_ID_PATTERN: &str = "^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$";
/// The published pattern for a lowercase UUID of any version, in the 8-4-4-4-12 form.
pub const LOWERCASE_UUID_PATTERN: &str = "^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$";
/// The published pattern for a semantic version such as `1.2.3`.
pub const SEMVER_PATTERN: &str = r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$";
/// The published pattern for a SHA-256 hash: 64 lowercase hexadecimal digits.
pub const SHA256_PATTERN: &str = "^[a-f0-9]{64}$";
/// The published pattern for a benchmark key: lowercase letters, digits, hyphens, and
/// underscores, starting with a letter or digit.
pub const BENCHMARK_KEY_PATTERN: &str = "^[a-z0-9][a-z0-9_-]*$";
/// The published pattern for a path inside a package: not empty, not starting with `/`,
/// with no backslash and no `..` folder.
pub const PACKAGE_RELATIVE_PATH_PATTERN: &str = r"^(?!\/)(?!.*\\)(?!.*(?:^|\/)\.\.(?:\/|$)).+$";

/// A lowercase RFC 9562 version 7 UUID.
pub fn is_record_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        let ok = match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            14 => *byte == b'7',
            19 => matches!(byte, b'8' | b'9' | b'a' | b'b'),
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(byte),
        };
        if !ok {
            return false;
        }
    }
    true
}

/// A lowercase hyphenated UUID of any version: 8-4-4-4-12 hexadecimal digits.
pub fn is_lowercase_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(byte),
        })
}

/// Whether `text` is a semantic version such as `1.2.3`, with an optional `-` pre-release
/// part and an optional `+` build part.
pub fn is_semver(text: &str) -> bool {
    let (core, rest) = match text.find(['-', '+']) {
        Some(index) => (&text[..index], &text[index..]),
        None => (text, ""),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 || !parts.iter().all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    let identifier =
        |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    if rest.is_empty() {
        return true;
    }
    if let Some(after) = rest.strip_prefix('-') {
        match after.find('+') {
            Some(plus) => identifier(&after[..plus]) && identifier(&after[plus + 1..]),
            None => identifier(after),
        }
    } else if let Some(build) = rest.strip_prefix('+') {
        identifier(build)
    } else {
        false
    }
}

/// Whether `text` is a SHA-256 hash: 64 lowercase hexadecimal digits.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `text` is a benchmark key: lowercase letters, digits, hyphens, and underscores,
/// starting with a letter or digit.
pub fn is_benchmark_key(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[1..].iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

/// A relative package path: not absolute, no backslash, no `..` segment, and
/// not empty. Line breaks fail as they do in the published pattern, where `.`
/// does not match a line terminator.
pub fn is_package_relative_path(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('/')
        && !text.contains('\\')
        && !text.split('/').any(|segment| segment == "..")
        && !text.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

/// A timezone the published validator accepts: an IANA name matched without
/// regard to case, or a fixed UTC offset such as `+05:00`, `+0530`, or `-08`.
pub fn is_iana_time_zone(text: &str) -> bool {
    resolve_time_zone(text).is_some() || fixed_offset_minutes(text).is_some()
}

/// Minutes east of UTC for a fixed offset written `+HH`, `+HHMM`, or `+HH:MM`.
pub fn fixed_offset_minutes(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = |range: std::ops::Range<usize>| -> Option<i32> {
        let part = text.get(range)?;
        (part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit())).then(|| part.parse().ok()).flatten()
    };
    let (hours, minutes) = match bytes.len() {
        3 => (digits(1..3)?, 0),
        5 => (digits(1..3)?, digits(3..5)?),
        6 if bytes[3] == b':' => (digits(1..3)?, digits(4..6)?),
        _ => return None,
    };
    (hours <= 23 && minutes <= 59).then_some(sign * (hours * 60 + minutes))
}

/// The timezone for an IANA name, matched without regard to case.
pub fn resolve_time_zone(text: &str) -> Option<chrono_tz::Tz> {
    if text.is_empty() {
        return None;
    }
    text.parse::<chrono_tz::Tz>().ok().or_else(|| chrono_tz::Tz::from_str_insensitive(text).ok())
}

macro_rules! schema_fn {
    ($(#[$meta:meta])* $name:ident, $build:expr) => {
        $(#[$meta])*
        pub fn $name() -> SchemaRef {
            static SCHEMA: LazyLock<Schema> = LazyLock::new(|| $build);
            &SCHEMA
        }
    };
}

schema_fn!(
    /// Stable UUIDv7 record ID.
    record_id,
    string()
        .check(Check::Pattern { source: RECORD_ID_PATTERN, test: is_record_id, message: "lowercase UUIDv7" })
        .describe("Stable UUIDv7 record ID")
);
schema_fn!(
    /// The shape of a database ID: a lowercase UUID version 7 that never changes.
    database_id,
    string()
        .check(Check::Pattern { source: RECORD_ID_PATTERN, test: is_record_id, message: "lowercase UUIDv7" })
        .describe("Stable UUIDv7 database ID")
);
schema_fn!(
    /// The shape of a UTC instant with milliseconds, such as `2026-01-02T03:04:05.678Z`.
    utc_timestamp,
    string()
        .check(Check::Format(StringFormat::DateTimeMillisUtc))
        .describe("Normalized ISO 8601 timestamp in UTC with millisecond precision")
);
schema_fn!(
    /// The shape of a calendar day, `YYYY-MM-DD`.
    calendar_date,
    string().check(Check::Format(StringFormat::Date)).describe("ISO 8601 calendar date")
);
schema_fn!(
    /// A namespaced extension ID such as `org.example/widget`.
    extension_id,
    string()
        .check(Check::Pattern {
            source: super::extensions::EXTENSION_ID_PATTERN,
            test: super::extensions::is_extension_id_pattern,
            message: "namespaced extension id",
        })
        .check(Check::MaxLength(200))
);
schema_fn!(
    /// The opaque ID a host assigned to a coach (D255).
    coach_id,
    string().check(Check::Pattern {
        source: LOWERCASE_UUID_PATTERN,
        test: is_lowercase_uuid,
        message: "lowercase UUID"
    })
);
schema_fn!(
    /// The shape of a semantic version such as `1.2.3`.
    semver,
    string().check(Check::Pattern { source: SEMVER_PATTERN, test: is_semver, message: "semantic version" })
);
schema_fn!(
    /// The shape of a SHA-256 hash: 64 lowercase hexadecimal digits.
    sha256,
    string().check(Check::Pattern { source: SHA256_PATTERN, test: is_sha256, message: "lowercase SHA-256 hex digest" })
);
schema_fn!(
    /// The shape of a benchmark key: lowercase letters, digits, hyphens, and underscores,
    /// starting with a letter or digit.
    benchmark_key,
    string().check(Check::Pattern {
        source: BENCHMARK_KEY_PATTERN,
        test: is_benchmark_key,
        message: "lowercase key with hyphens or underscores",
    })
);
schema_fn!(
    /// The shape of a path inside a package: not empty, not starting with `/`, with no
    /// backslash and no `..` folder.
    package_relative_path,
    string().check(Check::MinLength(1)).check(Check::Pattern {
        source: PACKAGE_RELATIVE_PATH_PATTERN,
        test: is_package_relative_path,
        message: "Package path must be relative and cannot traverse parent directories",
    })
);
schema_fn!(
    /// The shape of a timezone for calendar calculations: an IANA name such as
    /// `America/Chicago`, in any letter case, or a fixed UTC offset such as `+05:30`.
    iana_time_zone,
    string()
        .check(Check::MinLength(1))
        .check(Check::StringRefine { test: is_iana_time_zone, message: "IANA timezone" })
        .describe_first("IANA timezone for calendar calculations")
);
schema_fn!(
    /// The shape of a record revision number: a whole number from 1 up.
    revision_number,
    positive_int_schema()
);
schema_fn!(
    /// The shape of `previous_revision`: `null`, or a whole number from 1 up.
    previous_revision,
    Schema::new(Kind::Nullable(positive_int()))
);
schema_fn!(
    /// The shape of sleep stage minutes: an object from stage name to minutes, each 0 or more.
    sleep_stage_minutes,
    Schema::new(Kind::Record { key: text(), value: nonnegative() })
);
schema_fn!(
    /// The shape of a list of nonempty strings.
    text_array,
    Schema::new(Kind::Array(text()))
);
schema_fn!(
    /// The shape of a list of record IDs.
    record_id_array,
    Schema::new(Kind::Array(record_id()))
);

fn positive_int_schema() -> Schema {
    super::schema::integer().check(super::schema::above(0.0))
}

/// A value kept under the name it arrived with (`supplied_fields`).
pub type SuppliedFields = crate::json::JsonObject;

/// Stage name to minutes.
pub type StageMinutes = crate::json::JsonObject;

// ---- Enums --------------------------------------------------------------

model_enum! {
    /// The kind of a record. It selects the shape of the record's `data`.
    pub enum RecordType {
        /// The athlete's profile: name, birth year, units, time zone, preferences,
        /// equipment, training schedule, and food needs.
        /// Stored as `athlete_profile`.
        AthleteProfile = "athlete_profile",
        /// Where measured records came from: who wrote the data and by which route.
        /// Stored as `source`.
        Source = "source",
        /// A device behind a source's data, with its name, maker, and model.
        /// Stored as `source_device`.
        SourceDevice = "source_device",
        /// One measured value, such as resting heart rate or body weight.
        /// Stored as `point_measurement`.
        PointMeasurement = "point_measurement",
        /// One sample in a dense series, such as one heart-rate reading.
        /// Stored as `measurement_sample`.
        MeasurementSample = "measurement_sample",
        /// One sleep, with its start, end, and the totals the source reported.
        /// Stored as `sleep_session`.
        SleepSession = "sleep_session",
        /// One workout, with its start, end, and the totals the source reported.
        /// Stored as `workout_session`.
        WorkoutSession = "workout_session",
        /// The measured score of one attempt at a benchmark.
        /// Stored as `benchmark_result`.
        BenchmarkResult = "benchmark_result",
        /// A total or duration a source reported, such as Apple active energy.
        /// Stored as `provider_summary`.
        ProviderSummary = "provider_summary",
        /// A composite score from a provider, such as recovery, strain, or readiness.
        /// Stored as `provider_score`.
        ProviderScore = "provider_score",
        /// What the athlete said, such as sleep quality, soreness, effort, or an injury.
        /// Stored as `athlete_report`.
        AthleteReport = "athlete_report",
        /// What the athlete said they ate or drank, in their own words.
        /// Stored as `nutrition_entry`.
        NutritionEntry = "nutrition_entry",
        /// A file the athlete attached, such as a photo. The bytes are kept outside the data.
        /// Stored as `attachment`.
        Attachment = "attachment",
        /// A named test, and how its score is measured.
        /// Stored as `benchmark_definition`.
        BenchmarkDefinition = "benchmark_definition",
        /// A predicted score for a benchmark, with a confidence and the reasoning.
        /// Stored as `prediction`.
        Prediction = "prediction",
        /// Links an exact prediction revision to an exact benchmark result revision.
        /// Stored as `prediction_result_link`.
        PredictionResultLink = "prediction_result_link",
        /// A tool's grade of a prediction against its result.
        /// Stored as `prediction_grade`.
        PredictionGrade = "prediction_grade",
        /// Why a graded prediction missed, with evidence for each cause.
        /// Stored as `prediction_error_analysis`.
        PredictionErrorAnalysis = "prediction_error_analysis",
        /// A training plan with a title, an objective, and dates.
        /// Stored as `training_plan`.
        TrainingPlan = "training_plan",
        /// One planned training session, with its date and blocks.
        /// Stored as `planned_session`.
        PlannedSession = "planned_session",
        /// A coaching note, which may apply over a range of dates.
        /// Stored as `coaching_note`.
        CoachingNote = "coaching_note",
        /// A review of training over a range of dates, with a summary.
        /// Stored as `saved_training_review`.
        SavedTrainingReview = "saved_training_review",
        /// A goal, with an optional target date, target score, or event.
        /// Stored as `goal`.
        Goal = "goal",
        /// An authored reading of a nutrition entry as foods and nutrients.
        /// Stored as `nutrition_model_interpretation`.
        NutritionModelInterpretation = "nutrition_model_interpretation",
        /// One dated value that training intensity is set against, such as a threshold.
        /// Stored as `intensity_reference`.
        IntensityReference = "intensity_reference",
        /// A race or competition.
        /// Stored as `event`.
        Event = "event",
        /// The exact record versions a coach or the athlete approved.
        /// Stored as `approval`.
        Approval = "approval",
        /// One saved calculation result, with the record revisions it read.
        /// Stored as `calculation_result`.
        CalculationResult = "calculation_result",
        /// One device's recording of one quantity, such as a power meter's power.
        /// Stored as `device_recording`.
        DeviceRecording = "device_recording",
        /// One daily amount of a nutrient the athlete aims for, set by the athlete or
        /// a coach (D372).
        /// Stored as `nutrition_target`.
        NutritionTarget = "nutrition_target",
    }
}

model_enum! {
    /// Where an authored record stands, from draft to cancelled.
    pub enum AuthoredRecordStatus {
        /// Still being decided. The athlete has not accepted it.
        /// Stored as `draft`.
        Draft = "draft",
        /// Accepted and in use.
        /// Stored as `active`.
        Active = "active",
        /// Stored as `completed`.
        Completed = "completed",
        /// A newer version replaces it.
        /// Stored as `superseded`.
        Superseded = "superseded",
        /// Stored as `cancelled`.
        Cancelled = "cancelled",
    }
}

model_enum! {
    /// Why a value the source could have given is absent.
    pub enum MissingReason {
        /// The source did not supply the value.
        /// Stored as `not_provided_by_source`.
        NotProvidedBySource = "not_provided_by_source",
        /// The import route used does not expose the value, although the source may have it.
        /// Stored as `not_exposed_by_route`.
        NotExposedByRoute = "not_exposed_by_route",
        /// The value does not apply to this record.
        /// Stored as `not_applicable`.
        NotApplicable = "not_applicable",
    }
}

model_enum! {
    /// How the time text a source wrote was read as an instant.
    pub enum InputTimestampBasis {
        /// The source wrote an exact instant, such as a UTC time ending in `Z`.
        /// Stored as `source_instant`.
        SourceInstant = "source_instant",
        /// The source wrote a time with a numeric UTC offset, such as `-04:00`.
        /// Stored as `source_offset_timestamp`.
        SourceOffsetTimestamp = "source_offset_timestamp",
        /// The source wrote a local time, placed by a separate documented offset, as WHOOP does.
        /// Stored as `source_local_timestamp_with_documented_offset`.
        SourceLocalTimestampWithDocumentedOffset = "source_local_timestamp_with_documented_offset",
        /// Worked out from the series start time. The source wrote no time for the sample.
        /// Stored as `reconstructed_from_series_start`.
        ReconstructedFromSeriesStart = "reconstructed_from_series_start",
    }
}

model_enum! {
    /// What a UTC offset written by a source means.
    pub enum UtcOffsetMeaning {
        /// The source documents it as the offset where the data was recorded.
        /// Stored as `documented_recording_offset`.
        DocumentedRecordingOffset = "documented_recording_offset",
        /// The provider's offset for a whole cycle, such as a WHOOP cycle.
        /// Stored as `provider_cycle_offset`.
        ProviderCycleOffset = "provider_cycle_offset",
        /// The offset the import route used to print the time.
        /// Stored as `route_rendering_offset`.
        RouteRenderingOffset = "route_rendering_offset",
        /// The source does not say what the offset means.
        /// Stored as `meaning_not_documented`.
        MeaningNotDocumented = "meaning_not_documented",
    }
}

model_enum! {
    /// What a timezone name written by a source means.
    pub enum SourceTimeZoneMeaning {
        /// Apple Health's `HKTimeZone`: the user's timezone when the HealthKit object was created.
        /// Stored as `apple_health_object_creation_time_zone`.
        AppleHealthObjectCreationTimeZone = "apple_health_object_creation_time_zone",
    }
}

model_enum! {
    /// What time a measured record's `received_at` holds.
    pub enum ReceivedAtBasis {
        /// A time the provider supplied.
        /// Stored as `provider_supplied`.
        ProviderSupplied = "provider_supplied",
        /// When a connector, a program that fetches data from a service, received it.
        /// Stored as `connector_received_time`.
        ConnectorReceivedTime = "connector_received_time",
        /// When the imported file was last changed.
        /// Stored as `file_modified_time`.
        FileModifiedTime = "file_modified_time",
        /// When the import ran.
        /// Stored as `import_time`.
        ImportTime = "import_time",
        /// When this program wrote the record directly, as `ath log` does.
        /// Stored as `local_write_time`.
        LocalWriteTime = "local_write_time",
    }
}

model_enum! {
    /// A kind of period a provider assigns values to. It is kept apart from calendar days.
    pub enum ProviderReportingPeriodType {
        /// A WHOOP physiological cycle. It does not follow calendar days.
        /// Stored as `whoop_physiological_cycle`.
        WhoopPhysiologicalCycle = "whoop_physiological_cycle",
        /// An Oura activity day, from 04:00 to 04:00.
        /// Stored as `oura_activity_day`.
        OuraActivityDay = "oura_activity_day",
        /// An Oura sleep day, from 18:00 to 18:00.
        /// Stored as `oura_sleep_day`.
        OuraSleepDay = "oura_sleep_day",
        /// An Oura calendar day, midnight to midnight in the phone's timezone.
        /// Stored as `oura_calendar_day`.
        OuraCalendarDay = "oura_calendar_day",
        /// An Oura day whose kind the import route does not state.
        /// Stored as `oura_day_unspecified`.
        OuraDayUnspecified = "oura_day_unspecified",
        /// An Apple activity summary day: the day as the user saw it.
        /// Stored as `apple_activity_summary_day`.
        AppleActivitySummaryDay = "apple_activity_summary_day",
    }
}

model_enum! {
    /// Bases for a stored value (D185, D187, D192).
    pub enum ValueBasis {
        /// The provider, or a service that passed the data on, computed it. Which one is unknown.
        /// Stored as `provider_or_aggregator`.
        ProviderOrAggregator = "provider_or_aggregator",
        /// The writer computed or recorded the value and gives it as its own.
        /// Stored as `provider`.
        Provider = "provider",
        /// The source documents the field as the mean RMSSD.
        /// Stored as `hrv_mean_rmssd`.
        HrvMeanRmssd = "hrv_mean_rmssd",
        /// The source says heart-rate variability, and WHOOP or Oura documents it as RMSSD.
        /// Stored as `provider_documented_rmssd`.
        ProviderDocumentedRmssd = "provider_documented_rmssd",
        /// This program calculated the value from the source's own samples.
        /// Stored as `calculated_on_import`.
        CalculatedOnImport = "calculated_on_import",
        /// A person entered the value, or an agent entered it through `ath log`.
        /// Stored as `entered_by_hand`.
        EnteredByHand = "entered_by_hand",
    }
}

model_enum! {
    /// Where a workout's activity type came from (D185, D187, D192).
    pub enum ActivityTypeBasis {
        /// A service that passed the data on, such as Open Wearables, chose the activity word.
        /// Stored as `aggregator_normalized`.
        AggregatorNormalized = "aggregator_normalized",
        /// The writer named the activity. This program may drop Apple's prefix or change the case.
        /// Stored as `provider_label`.
        ProviderLabel = "provider_label",
    }
}

model_enum! {
    /// How a workout's route summaries were made.
    pub enum RouteSummariesBasis {
        /// Calculated on import from the workout's route file, such as elevation gain or splits.
        /// Stored as `calculated_on_import`.
        CalculatedOnImport = "calculated_on_import",
    }
}

model_enum! {
    /// How a revision became known to the database.
    pub enum BecameKnownAtBasis {
        /// Written directly to this database.
        /// Stored as `local_write`.
        LocalWrite = "local_write",
        /// Imported from a provider's data.
        /// Stored as `provider_import`.
        ProviderImport = "provider_import",
        /// Restored from a JSON package.
        /// Stored as `package_restore`.
        PackageRestore = "package_restore",
        /// Written to settle a conflict while a package was merged into this database.
        /// Stored as `package_merge`.
        PackageMerge = "package_merge",
    }
}

model_enum! {
    /// Why a record was erased for privacy.
    pub enum ErasureReasonCode {
        /// Stored as `athlete_request`.
        AthleteRequest = "athlete_request",
        /// Stored as `legal_requirement`.
        LegalRequirement = "legal_requirement",
        /// Stored as `recorded_in_error`.
        RecordedInError = "recorded_in_error",
        /// Stored as `other`.
        Other = "other",
    }
}

// ---- Evidence and actors ------------------------------------------------

model_object! {
    /// A record and the exact revision used.
    pub struct EvidenceReference {
        /// The ID of the record used, a lowercase UUID version 7.
        record_id: String = record_id(),
        /// The exact revision of that record used, a whole number from 1 up.
        revision: u64 = revision_number(),
    }
}

/// Who made a change.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(tag = "author_type", rename_all = "snake_case")]
pub enum RecordActor {
    /// The athlete made the change.
    Athlete,
    /// An agent made the change.
    Agent {
        /// The agent's name.
        agent: String,
        /// The agent's version, a semantic version such as `1.2.3`. Absent when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent_version: Option<String>,
    },
    /// A tool made the change.
    Tool {
        /// The tool's name, such as `ath`.
        tool: String,
        /// The tool's version, a semantic version such as `1.0.0`.
        tool_version: String,
    },
    /// A human coach (D255): the name shown when the change was made and the
    /// ID the host that accepted it assigned. They are history, not
    /// credentials.
    Coach {
        /// The coach's name as shown when the change was made.
        coach: String,
        /// The ID the host that accepted the change gave the coach: a lowercase UUID in
        /// the 8-4-4-4-12 form. It grants no access.
        coach_id: String,
    },
}

impl RecordActor {
    /// The stored `author_type` text: `athlete`, `agent`, `tool`, or `coach`.
    pub fn author_type(&self) -> &'static str {
        match self {
            RecordActor::Athlete => "athlete",
            RecordActor::Agent { .. } => "agent",
            RecordActor::Tool { .. } => "tool",
            RecordActor::Coach { .. } => "coach",
        }
    }

    /// Whether the actor is a coach.
    pub fn is_coach(&self) -> bool {
        matches!(self, RecordActor::Coach { .. })
    }
}

/// The author of an authored record.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(tag = "author_type", rename_all = "snake_case")]
pub enum AuthoredRecordAuthor {
    /// The athlete wrote it.
    Athlete,
    /// An agent wrote it with a model.
    Agent {
        /// The agent's name.
        agent: String,
        /// The agent's version, a semantic version such as `1.2.3`. Absent when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent_version: Option<String>,
        /// The name of the model the agent used.
        model: String,
        /// The model's version, as nonempty text. Absent when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model_version: Option<String>,
    },
    /// A tool wrote it by running a calculation.
    Tool {
        /// The tool's name, such as `ath`.
        tool: String,
        /// The tool's version, a semantic version such as `1.0.0`.
        tool_version: String,
        /// The name and version of the calculation the tool ran, such as
        /// `prediction-grade-v1`.
        calculation_version: String,
    },
    /// A human coach (D255), with the same fields as the coach actor.
    Coach {
        /// The coach's name as shown when the record was written.
        coach: String,
        /// The ID the host that accepted the record gave the coach: a lowercase UUID in
        /// the 8-4-4-4-12 form. It grants no access.
        coach_id: String,
    },
}

impl AuthoredRecordAuthor {
    /// The stored `author_type` text: `athlete`, `agent`, `tool`, or `coach`.
    pub fn author_type(&self) -> &'static str {
        match self {
            AuthoredRecordAuthor::Athlete => "athlete",
            AuthoredRecordAuthor::Agent { .. } => "agent",
            AuthoredRecordAuthor::Tool { .. } => "tool",
            AuthoredRecordAuthor::Coach { .. } => "coach",
        }
    }

    /// Whether the author is a coach.
    pub fn is_coach(&self) -> bool {
        matches!(self, AuthoredRecordAuthor::Coach { .. })
    }
}

fn field(name: &'static str, schema: SchemaRef, optional: bool, description: &'static str) -> Field {
    Field { name, schema, optional, description }
}

const AUTHOR_TYPE: &str = "Who it was: `athlete`, `agent`, `tool`, or `coach`.";

fn athlete_actor_fields() -> Vec<Field> {
    vec![field("author_type", literal("athlete"), false, AUTHOR_TYPE)]
}

fn agent_actor_fields() -> Vec<Field> {
    vec![
        field("author_type", literal("agent"), false, AUTHOR_TYPE),
        field("agent", text(), false, "The agent's name."),
        field(
            "agent_version",
            semver(),
            true,
            "The agent's version, a semantic version such as `1.2.3`. Absent when not given.",
        ),
    ]
}

fn tool_actor_fields() -> Vec<Field> {
    vec![
        field("author_type", literal("tool"), false, AUTHOR_TYPE),
        field("tool", text(), false, "The tool's name, such as `ath`."),
        field("tool_version", semver(), false, "The tool's version, a semantic version such as `1.0.0`."),
    ]
}

fn coach_actor_fields() -> Vec<Field> {
    vec![
        field("author_type", literal("coach"), false, AUTHOR_TYPE),
        field("coach", text(), false, "The coach's name as shown when the change or record was written."),
        field(
            "coach_id",
            coach_id(),
            false,
            "The ID the host that accepted the change gave the coach: a lowercase UUID in the 8-4-4-4-12 form. It grants no access.",
        ),
    ]
}

/// The athlete actor shape.
pub fn athlete_actor() -> SchemaRef {
    static SCHEMA: LazyLock<&'static Schema> =
        LazyLock::new(|| leak(Schema::new(Kind::Object { fields: athlete_actor_fields() })));
    &SCHEMA
}

/// The agent actor shape.
pub fn agent_actor() -> SchemaRef {
    static SCHEMA: LazyLock<&'static Schema> =
        LazyLock::new(|| leak(Schema::new(Kind::Object { fields: agent_actor_fields() })));
    &SCHEMA
}

/// The tool actor shape.
pub fn tool_actor() -> SchemaRef {
    static SCHEMA: LazyLock<&'static Schema> =
        LazyLock::new(|| leak(Schema::new(Kind::Object { fields: tool_actor_fields() })));
    &SCHEMA
}

/// The coach shape, for an actor and for an author (D255).
pub fn coach_actor() -> SchemaRef {
    static SCHEMA: LazyLock<&'static Schema> =
        LazyLock::new(|| leak(Schema::new(Kind::Object { fields: coach_actor_fields() })));
    &SCHEMA
}

/// The agent author shape: an agent actor with its model.
pub fn agent_author() -> SchemaRef {
    static SCHEMA: LazyLock<&'static Schema> = LazyLock::new(|| {
        let mut fields = agent_actor_fields();
        fields.push(field("model", text(), false, "The name of the model the agent used."));
        fields.push(field(
            "model_version",
            text(),
            true,
            "The model's version, as nonempty text. Absent when not given.",
        ));
        leak(Schema::new(Kind::Object { fields }))
    });
    &SCHEMA
}

/// The tool author shape: a tool actor with its calculation version.
pub fn tool_author() -> SchemaRef {
    static SCHEMA: LazyLock<&'static Schema> = LazyLock::new(|| {
        let mut fields = tool_actor_fields();
        fields.push(field(
            "calculation_version",
            text(),
            false,
            "The name and version of the calculation the tool ran, such as `prediction-grade-v1`.",
        ));
        leak(Schema::new(Kind::Object { fields }))
    });
    &SCHEMA
}

impl Shape for RecordActor {
    fn schema() -> SchemaRef {
        static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
            Schema::new(Kind::Discriminated {
                key: "author_type",
                options: vec![
                    ("athlete", athlete_actor()),
                    ("agent", agent_actor()),
                    ("tool", tool_actor()),
                    ("coach", coach_actor()),
                ],
            })
        });
        &SCHEMA
    }
}

impl Shape for AuthoredRecordAuthor {
    fn schema() -> SchemaRef {
        static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
            Schema::new(Kind::Discriminated {
                key: "author_type",
                options: vec![
                    ("athlete", athlete_actor()),
                    ("agent", agent_author()),
                    ("tool", tool_author()),
                    ("coach", coach_actor()),
                ],
            })
        });
        &SCHEMA
    }
}

model_object! {
    /// Who wrote an authored record, when, from what evidence, and its status.
    pub struct AuthoredRecordMetadata {
        /// Who wrote the record: the athlete, an agent, a tool, or a coach.
        author: AuthoredRecordAuthor,
        /// When it was written, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        authored_at: String = utc_timestamp(),
        /// The exact record revisions the author used, in order.
        evidence: Vec<EvidenceReference>,
        /// The version of the authored content, a whole number from 1 up.
        content_version: u64 = positive_int(),
        /// Where the record stands: draft, active, completed, superseded, or cancelled.
        status: AuthoredRecordStatus,
    }
}

// ---- Time receipts ------------------------------------------------------

model_object! {
    /// The time text a source wrote, and how it was read.
    pub struct InputTimestampReceipt {
        /// The time exactly as the source wrote it. Absent when the source gave none;
        /// `timestamp_missing_reason` then says why.
        timestamp_text?: String,
        /// The UTC offset exactly as the source wrote it, such as `-04:00`. Absent when
        /// the source gave none; `utc_offset_missing_reason` then says why.
        utc_offset_text?: String,
        /// What the offset means. Required with `utc_offset_text`, and allowed only with it.
        utc_offset_meaning?: UtcOffsetMeaning,
        /// The timezone name the source wrote, such as Apple Health's `HKTimeZone`.
        /// Present only together with `source_time_zone_meaning`.
        source_time_zone?: String,
        /// What the source timezone name means. Present only with `source_time_zone`.
        source_time_zone_meaning?: SourceTimeZoneMeaning,
        /// How the time text was read as an instant. Required with `timestamp_text`.
        timestamp_basis?: InputTimestampBasis,
        /// Why there is no time text. Required when `timestamp_text` is absent, and not
        /// allowed with it.
        timestamp_missing_reason?: MissingReason,
        /// Why there is no offset text. Required when `utc_offset_text` is absent, and not
        /// allowed with it.
        utc_offset_missing_reason?: MissingReason,
    }
    refine(refine_input_timestamp)
}

fn has(value: &Value, key: &str) -> bool {
    value.get(key).is_some()
}

fn refine_input_timestamp(value: &Value, issues: &mut Vec<Issue>) {
    let timestamp = has(value, "timestamp_text");
    let timestamp_missing = has(value, "timestamp_missing_reason");
    let offset = has(value, "utc_offset_text");
    let offset_missing = has(value, "utc_offset_missing_reason");
    if !timestamp && !timestamp_missing {
        custom(issues, &["timestamp_missing_reason"], "A missing input timestamp needs a reason");
    }
    if timestamp && timestamp_missing {
        custom(issues, &["timestamp_missing_reason"], "An available input timestamp cannot also be marked missing");
    }
    if timestamp && !has(value, "timestamp_basis") {
        custom(issues, &["timestamp_basis"], "An input timestamp needs its documented basis");
    }
    if !offset && !offset_missing {
        custom(issues, &["utc_offset_missing_reason"], "A missing input UTC offset needs a reason");
    }
    if offset && offset_missing {
        custom(issues, &["utc_offset_missing_reason"], "An available input UTC offset cannot also be marked missing");
    }
    if offset && !has(value, "utc_offset_meaning") {
        custom(issues, &["utc_offset_meaning"], "An input UTC offset needs its documented meaning");
    }
    if !offset && has(value, "utc_offset_meaning") {
        custom(issues, &["utc_offset_meaning"], "UTC offset meaning requires UTC offset text");
    }
    if has(value, "source_time_zone") != has(value, "source_time_zone_meaning") {
        custom(
            issues,
            &["source_time_zone_meaning"],
            "A source timezone and its documented meaning must be provided together",
        );
    }
}

model_object! {
    /// A period a provider assigned to a value, such as a WHOOP cycle or an Oura day.
    pub struct ProviderReportingPeriod {
        /// The kind of period, such as a WHOOP cycle or an Oura sleep day.
        period_type: ProviderReportingPeriodType,
        /// The provider's own ID for the period. A period needs at least one of this ID,
        /// `provider_date`, or `start_at`.
        provider_period_id?: String,
        /// The day the provider assigned, `YYYY-MM-DD`. It is the provider's day, not a
        /// calendar day in a timezone.
        provider_date?: String = calendar_date(),
        /// When the period starts, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        start_at?: String = utc_timestamp(),
        /// When the period ends, a UTC instant. It cannot be before `start_at`. Absent
        /// when the provider gave no end.
        end_at?: String = utc_timestamp(),
        /// The start time as the provider wrote it, and how it was read.
        input_start_timestamp?: InputTimestampReceipt,
        /// The end time as the provider wrote it, and how it was read.
        input_end_timestamp?: InputTimestampReceipt,
        /// The UTC offset text the provider gave for the period, exactly as written.
        timezone_offset_text?: String,
        /// What the offset means. Required with `timezone_offset_text`.
        timezone_offset_meaning?: UtcOffsetMeaning,
        /// Why there is no offset text. Not allowed with `timezone_offset_text`.
        timezone_offset_missing_reason?: MissingReason,
    }
    refine(refine_reporting_period)
}

/// `Date.parse` for the timestamp forms that reach refinements. Stored
/// timestamps use one exact form. Other ISO 8601 forms are read as JavaScript
/// reads them so a refinement on invalid input reports the same issues.
pub fn js_date_parse(text: &str) -> Option<i64> {
    if let Some(millis) = time::parse_utc_timestamp(text) {
        return Some(millis);
    }
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(text) {
        return Some(parsed.timestamp_millis());
    }
    if let Some((year, month, day)) = time::parse_calendar_date(text) {
        return Some(time::days_from_civil(year as i64, month, day) * 86_400_000);
    }
    None
}

fn date_value(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_str).and_then(js_date_parse)
}

fn refine_reporting_period(value: &Value, issues: &mut Vec<Issue>) {
    if !has(value, "provider_period_id") && !has(value, "provider_date") && !has(value, "start_at") {
        custom(issues, &[], "A provider reporting period needs an ID, date, or start instant");
    }
    if let (Some(start), Some(end)) = (date_value(value, "start_at"), date_value(value, "end_at")) {
        if end < start {
            custom(issues, &["end_at"], "Provider reporting period end cannot precede its start");
        }
    }
    if has(value, "timezone_offset_text") && !has(value, "timezone_offset_meaning") {
        custom(issues, &["timezone_offset_meaning"], "A provider UTC offset needs its documented meaning");
    }
    if has(value, "timezone_offset_text") && has(value, "timezone_offset_missing_reason") {
        custom(
            issues,
            &["timezone_offset_missing_reason"],
            "An available provider UTC offset cannot also be marked missing",
        );
    }
}

/// `end >= start` as `Date.parse` compares them. Unreadable text fails.
pub fn end_not_before_start(value: &Value, start: &str, end: &str) -> bool {
    match (date_value(value, start), date_value(value, end)) {
        (Some(start), Some(end)) => end >= start,
        _ => false,
    }
}

// ---- Source values ------------------------------------------------------

model_object! {
    /// A measured value in its standard unit, with the value and unit the source wrote.
    pub struct SourceValue {
        /// The value in the standard unit for its quantity.
        standard_value: f64,
        /// The standard unit, such as `bpm`, `ms`, or `kg`.
        standard_unit: String,
        /// The value exactly as the source gave it. Absent when the source gave none;
        /// `input_value_missing_reason` then says why.
        input_value?: f64,
        /// The unit the source gave. Absent when the source gave none;
        /// `input_unit_missing_reason` then says why.
        input_unit?: String,
        /// Why there is no input value. Present exactly when `input_value` is absent.
        input_value_missing_reason?: MissingReason,
        /// Why there is no input unit. Present exactly when `input_unit` is absent.
        input_unit_missing_reason?: MissingReason,
    }
    refine(refine_source_value)
}

fn refine_source_value(value: &Value, issues: &mut Vec<Issue>) {
    if has(value, "input_value") == has(value, "input_value_missing_reason") {
        custom(issues, &["input_value_missing_reason"], "Provide the input value or one missing reason");
    }
    if has(value, "input_unit") == has(value, "input_unit_missing_reason") {
        custom(issues, &["input_unit_missing_reason"], "Provide the input unit or one missing reason");
    }
}

model_object! {
    /// A summary value a source reported, such as a total distance.
    pub struct SourceReportedSummary {
        /// The value in the standard unit for the summary.
        standard_value: f64,
        /// The standard unit, such as `bpm` or `m`.
        standard_unit: String,
        /// The value exactly as the source gave it. Absent when the source gave none;
        /// `input_value_missing_reason` then says why.
        input_value?: f64,
        /// The unit the source gave. Absent when the source gave none;
        /// `input_unit_missing_reason` then says why.
        input_unit?: String,
        /// Why there is no input value. Present exactly when `input_value` is absent.
        input_value_missing_reason?: MissingReason,
        /// Why there is no input unit. Present exactly when `input_unit` is absent.
        input_unit_missing_reason?: MissingReason,
        /// What the summary measures, such as `average_heart_rate`, `distance`, or
        /// `sleep_duration`.
        summary_type: String,
    }
    refine(refine_source_value)
}

model_object! {
    /// The basis this program assigns to a stored value. It is not a supplied field (D185, D187).
    pub struct FieldBasis {
        /// Where a workout's activity type came from.
        activity_type?: ActivityTypeBasis,
        /// On what basis the record's value was stored. Every measured record that an
        /// import or `ath log` writes from 2.1.0 on has it.
        value?: ValueBasis,
        /// How a workout's route summaries were made. The only value is
        /// `calculated_on_import`.
        route_summaries?: RouteSummariesBasis = literal("calculated_on_import"),
        /// How a workout's machine was filled (D297). New in 3.0.0.
        machine?: MachineBasis,
    }
}

model_enum! {
    /// Where a workout's machine came from (D297).
    pub enum MachineBasis {
        /// The source's own label.
        /// Stored as `source`.
        Source = "source",
        /// The athlete said so.
        /// Stored as `athlete`.
        Athlete = "athlete",
        /// The athlete's saved default for the sport.
        /// Stored as `preference_default`.
        PreferenceDefault = "preference_default",
        /// An agent assumed it from context, because the athlete chose not to
        /// be asked (D298).
        /// Stored as `assumed`.
        Assumed = "assumed",
    }
}

// ---- Scores -------------------------------------------------------------

model_object! {
    /// A benchmark score: time, repetitions, load, or, from 3.0.0, mean
    /// power, distance, or energy (D304). Zero is refused.
    pub struct Score {
        /// A time, in seconds, above 0.
        duration_s?: f64 = positive(),
        /// A repetition count, 1 or more.
        reps?: u64 = positive_int(),
        /// A load, in kilograms, above 0.
        weight_kg?: f64 = positive(),
        /// Mean power, in watts, above 0. New in 3.0.0.
        power_w?: f64 = positive(),
        /// A distance, in metres, above 0. New in 3.0.0.
        distance_m?: f64 = positive(),
        /// Energy, in kilocalories, above 0. New in 3.0.0.
        energy_kcal?: f64 = positive(),
    }
    refine(refine_score)
}

fn refine_score(value: &Value, issues: &mut Vec<Issue>) {
    if !["duration_s", "reps", "weight_kg", "power_w", "distance_m", "energy_kcal"].iter().any(|key| has(value, key)) {
        custom(issues, &[], "A score needs duration_s, reps, weight_kg, power_w, distance_m, or energy_kcal");
    }
}

impl Score {
    /// The value for a benchmark score type: `time`, `reps`, `load`, `power`, `distance`,
    /// or `energy`. `None` for another type or when the score lacks that value.
    pub fn value_for(&self, score_type: &str) -> Option<f64> {
        match score_type {
            "time" => self.duration_s,
            "reps" => self.reps.map(|reps| reps as f64),
            "load" => self.weight_kg,
            "power" => self.power_w,
            "distance" => self.distance_m,
            "energy" => self.energy_kcal,
            _ => None,
        }
    }
}

model_enum! {
    /// How sure the author of a prediction is.
    pub enum Confidence {
        /// Stored as `low`.
        Low = "low",
        /// Stored as `moderate`.
        Moderate = "moderate",
        /// Stored as `high`.
        High = "high",
    }
}
