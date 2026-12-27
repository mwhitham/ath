//! The data object of each of the 24 record types.
//!
//! Field order matches the published format. Stored JSON lists fields in this
//! order, so changing it would change stored bytes.

use super::common::*;
use super::schema::{
    custom, integer, max, min, nonnegative, nonnegative_int, positive, positive_int, Issue, Schema, SchemaRef,
};
use super::training::*;
use crate::json::Value;
use crate::{model_enum, model_object};

fn has(value: &Value, key: &str) -> bool {
    value.get(key).is_some()
}

fn reporting_period_or_instant(value: &Value) -> bool {
    has(value, "recorded_at")
        || value.get("provider_reporting_periods").and_then(Value::as_array).is_some_and(|periods| !periods.is_empty())
}

// ---- Athlete and sources ------------------------------------------------

model_enum! {
    /// The athlete's sex.
    pub enum Sex {
        /// Stored as `male`.
        Male = "male",
        /// Stored as `female`.
        Female = "female",
    }
}

model_enum! {
    /// The units an app shows numbers in. Stored values keep their standard units.
    pub enum DisplayUnits {
        /// Stored as `metric`.
        Metric = "metric",
        /// Stored as `imperial`.
        Imperial = "imperial",
    }
}

fn birth_year() -> SchemaRef {
    static SCHEMA: std::sync::LazyLock<Schema> =
        std::sync::LazyLock::new(|| integer().check(min(1900.0)).check(max(2100.0)));
    &SCHEMA
}

model_object! {
    /// Facts about the athlete and the athlete's own settings.
    pub struct AthleteProfileData {
        /// The athlete's name.
        name?: String,
        /// The year the athlete was born, from 1900 to 2100.
        birth_year?: u32 = birth_year(),
        /// The athlete's sex.
        sex?: Sex,
        /// The units an app shows numbers in. Stored values keep their standard units.
        display_units?: DisplayUnits,
        /// The time zone name, such as `America/Chicago`, from the IANA list that
        /// computers share. Calendar calculations use it when no time zone is given.
        default_time_zone?: String = iana_time_zone(),
        /// The athlete's own preferences (D297). New in 3.0.0.
        preferences?: AthletePreferences,
        /// The equipment the athlete has or can use (D371). When present, it has at
        /// least one item, and it cannot list the same item at the same place twice.
        /// New in 3.3.0.
        equipment?: Vec<EquipmentItem>,
        /// When the athlete can train (D371). New in 3.3.0.
        training_schedule?: TrainingSchedule,
        /// What the athlete eats, and the foods they must or want to avoid (D371).
        /// New in 3.3.0.
        nutrition?: NutritionNeeds,
    }
    refine(refine_equipment)
}

model_enum! {
    /// The kind of route a source's data came by.
    pub enum SourceType {
        /// A device the athlete wears.
        /// Stored as `wearable`.
        Wearable = "wearable",
        /// A file exported from a device maker's app or service, such as an Apple Health
        /// export or a WHOOP export.
        /// Stored as `export_file`.
        ExportFile = "export_file",
        /// A program that fetches data from a device service automatically.
        /// Stored as `connector`.
        Connector = "connector",
        /// Values a person typed in. A manual source does not claim that a device
        /// measured the value.
        /// Stored as `manual`.
        Manual = "manual",
    }
}

model_object! {
    /// Where measured records came from: who wrote the data and by which route.
    pub struct SourceData {
        /// The kind of route the data came by.
        source_type: SourceType,
        /// The device, app, or service that wrote the data, such as `Apple Watch`.
        data_writer: String,
        /// The path the data took into the record, such as `garmin_account_export` or
        /// `manual_entry`. Two routes stay separate sources even when the writer is the same.
        data_route: String,
        /// The company whose app, export, or service delivered the data, such as `garmin`.
        vendor?: String,
        /// The sensor that measured the data, such as `ecg`, when the source names one.
        /// The writer, route, and sensor together identify the source.
        sensor_type?: String,
        /// A short description of the source, such as `WHOOP export folder`.
        detail?: String,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
    }
}

model_object! {
    /// One device that wrote data under a source, such as one particular watch.
    pub struct SourceDeviceData {
        /// The record ID of the source this device wrote data under.
        source_id: String = record_id(),
        /// The device's name, as the source gave it.
        name?: String,
        /// The device's manufacturer, as the source gave it.
        manufacturer?: String,
        /// The device's model, as the source gave it.
        model?: String,
        /// The device's hardware identifier, as the source gave it, such as `Watch6,1`.
        hardware?: String,
        /// The device's serial number, as the source gave it.
        serial_number?: String,
        /// The first day the import saw data from this device, a calendar day `YYYY-MM-DD`.
        coverage_start_date?: String = calendar_date(),
        /// The last day the import saw data from this device, a calendar day `YYYY-MM-DD`.
        coverage_end_date?: String = calendar_date(),
        /// How many records the import stored from this device. Zero or more.
        accepted_record_count?: u64 = nonnegative_int(),
    }
}

// ---- Quantities ---------------------------------------------------------

model_enum! {
    /// Single-value measurements. Each uses one standard unit.
    pub enum PointMeasurementType {
        /// Heart rate variability as RMSSD, in milliseconds. Never compared with SDNN.
        /// Stored as `hrv_rmssd`.
        HrvRmssd = "hrv_rmssd",
        /// Heart rate variability as SDNN, in milliseconds. Never compared with RMSSD.
        /// Stored as `hrv_sdnn`.
        HrvSdnn = "hrv_sdnn",
        /// Stored as `resting_heart_rate`.
        RestingHeartRate = "resting_heart_rate",
        /// Stored as `body_weight`.
        BodyWeight = "body_weight",
        /// Stored as `respiratory_rate`.
        RespiratoryRate = "respiratory_rate",
        /// VO2 max, the most oxygen the body can use, in ml/kg/min.
        /// Stored as `vo2_max`.
        Vo2Max = "vo2_max",
        /// Heart rate recovery: how far heart rate dropped in the first minute after
        /// effort, in beats per minute.
        /// Stored as `hr_recovery`.
        HrRecovery = "hr_recovery",
        /// The average heart rate while walking, in beats per minute. It is not a resting
        /// value.
        /// Stored as `walking_heart_rate`.
        WalkingHeartRate = "walking_heart_rate",
        /// Stored as `oxygen_saturation`.
        OxygenSaturation = "oxygen_saturation",
        /// Stored as `body_temperature`.
        BodyTemperature = "body_temperature",
        /// The temperature measured at the skin, such as by WHOOP, in °C.
        /// Stored as `skin_temperature`.
        SkinTemperature = "skin_temperature",
        /// Apple's overnight wrist temperature, in °C.
        /// Stored as `wrist_temperature_sleeping`.
        WristTemperatureSleeping = "wrist_temperature_sleeping",
        /// The difference from a device maker's own baseline, in °C. It is not a
        /// temperature, and it may be zero or negative.
        /// Stored as `temperature_deviation`.
        TemperatureDeviation = "temperature_deviation",
        /// Stored as `height`.
        Height = "height",
        /// Stored as `lean_body_mass`.
        LeanBodyMass = "lean_body_mass",
        /// Stored as `body_fat_percentage`.
        BodyFatPercentage = "body_fat_percentage",
        /// Stored as `blood_pressure_systolic`.
        BloodPressureSystolic = "blood_pressure_systolic",
        /// Stored as `blood_pressure_diastolic`.
        BloodPressureDiastolic = "blood_pressure_diastolic",
    }
}

impl PointMeasurementType {
    /// The standard unit of this quantity, such as `ms`, `bpm`, or `kg`.
    pub fn unit(self) -> &'static str {
        point_measurement_unit(self.as_str()).expect("every point quantity has a unit")
    }
}

/// The standard unit of a point measurement quantity.
pub fn point_measurement_unit(quantity: &str) -> Option<&'static str> {
    Some(match quantity {
        "hrv_rmssd" | "hrv_sdnn" => "ms",
        "resting_heart_rate" | "hr_recovery" | "walking_heart_rate" => "bpm",
        "body_weight" | "lean_body_mass" => "kg",
        "respiratory_rate" => "brpm",
        "vo2_max" => "ml/kg/min",
        "oxygen_saturation" | "body_fat_percentage" => "%",
        "body_temperature" | "skin_temperature" | "wrist_temperature_sleeping" | "temperature_deviation" => "°C",
        "height" => "cm",
        "blood_pressure_systolic" | "blood_pressure_diastolic" => "mmHg",
        _ => return None,
    })
}

model_enum! {
    /// Time-series sample quantities. Each uses one standard unit.
    pub enum SeriesQuantity {
        /// Stored as `heart_rate`.
        HeartRate = "heart_rate",
        /// The time between heartbeats from a heart rate variability reading, in
        /// milliseconds. Kept apart from ECG beats.
        /// Stored as `hrv_beats`.
        HrvBeats = "hrv_beats",
        /// The time between heartbeats found in an ECG (electrocardiogram) recording, in
        /// milliseconds. Kept apart from other heart rate variability beats.
        /// Stored as `ecg_beats`.
        EcgBeats = "ecg_beats",
        /// Heart rate variability as SDNN, in milliseconds. Never compared with RMSSD.
        /// Stored as `hrv_sdnn`.
        HrvSdnn = "hrv_sdnn",
        /// Stored as `respiratory_rate`.
        RespiratoryRate = "respiratory_rate",
        /// Stored as `oxygen_saturation`.
        OxygenSaturation = "oxygen_saturation",
        /// Stored as `steps`.
        Steps = "steps",
        /// Energy burned by activity, in kilocalories.
        /// Stored as `active_energy`.
        ActiveEnergy = "active_energy",
        /// Stored as `distance_walking_running`.
        DistanceWalkingRunning = "distance_walking_running",
        /// Stored as `distance_cycling`.
        DistanceCycling = "distance_cycling",
        /// Stored as `distance_swimming`.
        DistanceSwimming = "distance_swimming",
        /// Stored as `running_speed`.
        RunningSpeed = "running_speed",
        /// Stored as `running_power`.
        RunningPower = "running_power",
        /// Stored as `running_stride_length`.
        RunningStrideLength = "running_stride_length",
        /// How far the body moves up and down with each running step, in centimetres.
        /// Stored as `running_vertical_oscillation`.
        RunningVerticalOscillation = "running_vertical_oscillation",
        /// How long a foot stays on the ground in each running step, in milliseconds.
        /// Stored as `running_ground_contact_time`.
        RunningGroundContactTime = "running_ground_contact_time",
        /// Apple's physical effort, in METs (metabolic equivalents).
        /// Stored as `physical_effort`.
        PhysicalEffort = "physical_effort",
        /// Energy the body burns at rest, in kilocalories.
        /// Stored as `basal_energy`.
        BasalEnergy = "basal_energy",
        /// Minutes of exercise, as the source counted them.
        /// Stored as `exercise_time`.
        ExerciseTime = "exercise_time",
        /// Stored as `flights_climbed`.
        FlightsClimbed = "flights_climbed",
        /// Stored as `walking_speed`.
        WalkingSpeed = "walking_speed",
        /// Stored as `walking_step_length`.
        WalkingStepLength = "walking_step_length",
        /// The percentage of walking steps in which one foot moves at a different speed
        /// from the other.
        /// Stored as `walking_asymmetry_percentage`.
        WalkingAsymmetryPercentage = "walking_asymmetry_percentage",
        /// Stored as `time_in_daylight`.
        TimeInDaylight = "time_in_daylight",
    }
}

impl SeriesQuantity {
    /// The standard unit of this quantity, such as `bpm`, `ms`, or `m`.
    pub fn unit(self) -> &'static str {
        series_quantity_unit(self.as_str()).expect("every series quantity has a unit")
    }
}

/// The standard unit of a series quantity.
pub fn series_quantity_unit(quantity: &str) -> Option<&'static str> {
    Some(match quantity {
        "heart_rate" => "bpm",
        "hrv_beats" | "ecg_beats" | "hrv_sdnn" | "running_ground_contact_time" => "ms",
        "respiratory_rate" => "brpm",
        "oxygen_saturation" | "walking_asymmetry_percentage" => "%",
        "steps" | "flights_climbed" => "count",
        "active_energy" | "basal_energy" => "kcal",
        "distance_walking_running"
        | "distance_cycling"
        | "distance_swimming"
        | "running_stride_length"
        | "walking_step_length" => "m",
        "running_speed" | "walking_speed" => "m/s",
        "running_power" => "W",
        "running_vertical_oscillation" => "cm",
        "physical_effort" => "MET",
        "exercise_time" | "time_in_daylight" => "min",
        _ => return None,
    })
}

// ---- Measured records ---------------------------------------------------

model_object! {
    /// How the software calculated a point measurement from other data, such as RMSSD
    /// from the time between heartbeats.
    pub struct PointMeasurementCalculation {
        /// The quantity the value was calculated from, such as `hrv_beats` or `ecg_beats`.
        from_quantity: String,
        /// The name of the calculation, such as `rmssd`.
        method: String,
        /// The version of the calculation, such as `provider-parser-v1`.
        calculation_version: String,
        /// How much data the calculation covered, in seconds. Greater than zero.
        window_s?: f64 = positive(),
        /// How many samples the calculation used, such as heartbeat intervals.
        usable_sample_count?: u64 = positive_int(),
        /// How many samples the calculation left out as implausible, such as heartbeat
        /// intervals outside a believable range.
        dropped_sample_count?: u64 = nonnegative_int(),
        /// A signal quality number the calculation reports, zero or more. For an ECG it
        /// says how far the beats stood above background noise.
        signal_quality?: f64 = nonnegative(),
        /// The records the calculation read, each at its exact revision. Empty when the
        /// inputs were not stored as records.
        input_records: Vec<EvidenceReference>,
    }
}

model_object! {
    /// One measured value at one time, such as a resting heart rate or a body weight.
    pub struct PointMeasurementData {
        /// The record ID of the source this value came from.
        source_id: String = record_id(),
        /// The source's own ID for this value. Absent when the source gave none.
        provider_record_id?: String,
        /// The periods the provider assigned this value to, such as a WHOOP cycle or an
        /// Oura day.
        provider_reporting_periods?: Vec<ProviderReportingPeriod>,
        /// When this value reached the software, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which clock gave it.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as the provider's own time or the import time.
        received_at_basis: ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
        /// The basis on which the software stored the values, such as calculated on import
        /// or entered by hand. The source did not send it.
        field_basis?: FieldBasis,
        /// What was measured. It sets the standard unit of `value`.
        quantity: PointMeasurementType,
        /// When the value was measured, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        /// Absent when the source tied the value only to a provider reporting period.
        recorded_at?: String = utc_timestamp(),
        /// The time text the source wrote for this value, and how it was read.
        input_timestamp: InputTimestampReceipt,
        /// The value in the quantity's standard unit, with the value and unit the source
        /// wrote. Greater than zero, except for `temperature_deviation`.
        value: SourceValue,
        /// How the software calculated the value from other data. Absent when the source
        /// reported the value itself.
        calculations?: Vec<PointMeasurementCalculation>,
    }
    refine(refine_point_measurement)
}

fn refine_point_measurement(value: &Value, issues: &mut Vec<Issue>) {
    let quantity = value.get("quantity").and_then(Value::as_str).unwrap_or_default();
    let Some(expected) = point_measurement_unit(quantity) else {
        return;
    };
    let standard = value.get("value");
    if standard.and_then(|v| v.get("standard_unit")).and_then(Value::as_str) != Some(expected) {
        custom(issues, &["value", "standard_unit"], format!("{quantity} uses {expected}"));
    }
    let number = standard.and_then(|v| v.get("standard_value")).and_then(Value::as_f64).unwrap_or(f64::NAN);
    // `standard_value <= 0` is false for NaN, so NaN produces no issue.
    if quantity != "temperature_deviation" && number <= 0.0 {
        custom(issues, &["value", "standard_value"], format!("{quantity} must be positive"));
    }
}

model_object! {
    /// One reading in a time series, such as a heart rate sample or a step count.
    pub struct MeasurementSampleData {
        /// The record ID of the source this reading came from.
        source_id: String = record_id(),
        /// The source's own ID for this reading. Absent when the source gave none.
        provider_record_id?: String,
        /// The periods the provider assigned this reading to, such as a WHOOP cycle or an
        /// Oura day.
        provider_reporting_periods?: Vec<ProviderReportingPeriod>,
        /// When this reading reached the software, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which clock gave it.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as the provider's own time or the import time.
        received_at_basis: ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
        /// The basis on which the software stored the values, such as calculated on import
        /// or entered by hand. The source did not send it.
        field_basis?: FieldBasis,
        /// What was measured. It sets the standard unit of `value`.
        quantity: SeriesQuantity,
        /// When the reading was taken, or when its span began, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`.
        recorded_at: String = utc_timestamp(),
        /// The time text the source wrote for this reading, and how it was read.
        input_timestamp: InputTimestampReceipt,
        /// The reading in the quantity's standard unit, with the value and unit the source
        /// wrote.
        value: SourceValue,
        /// How long the reading covers from `recorded_at`, in milliseconds. Zero or more.
        duration_ms?: u64 = nonnegative_int(),
        /// The series start time text the source wrote, from which this reading's time was
        /// rebuilt. Present only when `input_timestamp.timestamp_basis` is
        /// `reconstructed_from_series_start`.
        timestamp_base_text?: String,
        /// The name of the method that rebuilt this reading's time, such as
        /// `series_start_plus_offset_ms_v1`. Present only with `timestamp_base_text`.
        timestamp_reconstruction_method?: String,
    }
    refine(refine_measurement_sample)
}

fn refine_measurement_sample(value: &Value, issues: &mut Vec<Issue>) {
    let quantity = value.get("quantity").and_then(Value::as_str).unwrap_or_default();
    if let Some(expected) = series_quantity_unit(quantity) {
        let unit = value.get("value").and_then(|v| v.get("standard_unit")).and_then(Value::as_str);
        if unit != Some(expected) {
            custom(issues, &["value", "standard_unit"], format!("{quantity} uses {expected}"));
        }
    }
    let reconstructed = value.get("input_timestamp").and_then(|v| v.get("timestamp_basis")).and_then(Value::as_str)
        == Some("reconstructed_from_series_start");
    if reconstructed != (has(value, "timestamp_base_text") && has(value, "timestamp_reconstruction_method")) {
        custom(
            issues,
            &["timestamp_reconstruction_method"],
            "A reconstructed timestamp needs its base and method, and other timestamps cannot claim them",
        );
    }
}

fn stage_minutes() -> SchemaRef {
    sleep_stage_minutes()
}

model_object! {
    /// One period of sleep a source measured, with its start, end, and totals.
    pub struct SleepSessionData {
        /// The record ID of the source this sleep came from.
        source_id: String = record_id(),
        /// The source's own ID for this sleep. Absent when the source gave none.
        provider_record_id?: String,
        /// The periods the provider assigned this sleep to, such as a WHOOP cycle or an
        /// Oura sleep day.
        provider_reporting_periods?: Vec<ProviderReportingPeriod>,
        /// When this sleep reached the software, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which clock gave it.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as the provider's own time or the import time.
        received_at_basis: ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
        /// The basis on which the software stored the values, such as calculated on import
        /// or entered by hand. The source did not send it.
        field_basis?: FieldBasis,
        /// When the sleep began, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        start_at: String = utc_timestamp(),
        /// When the sleep ended, a UTC instant. It cannot be before `start_at`.
        end_at: String = utc_timestamp(),
        /// The start time text the source wrote, and how it was read.
        input_start_timestamp: InputTimestampReceipt,
        /// The end time text the source wrote, and how it was read.
        input_end_timestamp: InputTimestampReceipt,
        /// Totals the source reported for this sleep. May be empty.
        source_reported_summaries: Vec<SourceReportedSummary>,
        /// Time asleep, in seconds. Zero or more.
        asleep_seconds?: f64 = nonnegative(),
        /// Time in bed, in seconds. Zero or more.
        in_bed_seconds?: f64 = nonnegative(),
        /// How many times sleep was interrupted, as the source counted them.
        interruptions?: u64 = nonnegative_int(),
        /// Minutes in each sleep stage, keyed by stage name, such as `awake`, `light`,
        /// `deep`, and `rem`. Each value is zero or more.
        stage_minutes?: StageMinutes = stage_minutes(),
    }
    refine(refine_sleep_session)
}

fn refine_sleep_session(value: &Value, issues: &mut Vec<Issue>) {
    if !end_not_before_start(value, "start_at", "end_at") {
        custom(issues, &["end_at"], "Sleep session end cannot precede its start");
    }
}

model_object! {
    /// One heart rate reading during a workout.
    pub struct HeartRateSample {
        /// The time of the reading, in milliseconds from the workout's `start_at`.
        offset_ms: u64 = nonnegative_int(),
        /// The heart rate, in beats per minute. Greater than zero.
        bpm: f64 = positive(),
    }
}

model_enum! {
    /// What a strength set's `weight` measures (D239).
    pub enum LoadBasis {
        /// The whole load moved, such as a loaded barbell.
        /// Stored as `total`.
        Total = "total",
        /// The load of each implement, such as one of two dumbbells.
        /// Stored as `per_implement`.
        PerImplement = "per_implement",
    }
}

model_object! {
    /// One set of a strength exercise: how many repetitions, with what load.
    pub struct StrengthSet {
        /// How many repetitions. Greater than zero.
        reps: f64 = positive(),
        /// The load, in `weight_unit`. Greater than zero. With a `per_implement`
        /// `load_basis`, it is the load of each implement.
        weight: f64 = positive(),
        /// The unit of `weight` as written, such as `kg` or `lb`.
        weight_unit: String,
        /// The exercise, such as `back squat`.
        movement?: String,
        /// What `weight` measures: the whole load, or the load of each implement. Absent
        /// when the set states no basis; calculations then count `weight` as written.
        load_basis?: LoadBasis,
        /// How many implements carried `weight` each. Only with `per_implement`.
        implement_count?: u64 = positive_int(),
    }
    refine(refine_strength_set)
}

fn refine_strength_set(value: &Value, issues: &mut Vec<Issue>) {
    let per_implement = value.get("load_basis").and_then(Value::as_str) == Some("per_implement");
    if per_implement && !has(value, "implement_count") {
        custom(issues, &["implement_count"], "A per-implement load needs implement_count");
    }
    if !per_implement && has(value, "implement_count") {
        custom(issues, &["implement_count"], "implement_count is used only with a per_implement load_basis");
    }
}

fn latitude() -> SchemaRef {
    static SCHEMA: std::sync::LazyLock<Schema> =
        std::sync::LazyLock::new(|| super::schema::number().check(min(-90.0)).check(max(90.0)));
    &SCHEMA
}

fn longitude() -> SchemaRef {
    static SCHEMA: std::sync::LazyLock<Schema> =
        std::sync::LazyLock::new(|| super::schema::number().check(min(-180.0)).check(max(180.0)));
    &SCHEMA
}

model_object! {
    /// One point on a workout's route: a position and the time it was reached.
    pub struct RoutePoint {
        /// When the athlete was at this point, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`.
        recorded_at: String = utc_timestamp(),
        /// The latitude, in degrees, from -90 to 90.
        latitude_deg: f64 = latitude(),
        /// The longitude, in degrees, from -180 to 180.
        longitude_deg: f64 = longitude(),
        /// The time the source wrote, including its UTC offset. `recorded_at` is that
        /// instant in UTC.
        input_timestamp?: InputTimestampReceipt,
        /// Other values the source sent for this point, kept under the names they arrived
        /// with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
    }
}

model_object! {
    /// One part of a workout, such as a lap, with its own totals.
    pub struct WorkoutSessionSegment {
        /// The name of the part, such as `lap 1`.
        label: String,
        /// When the part began, in milliseconds from the workout's `start_at`.
        start_offset_ms?: u64 = nonnegative_int(),
        /// When the part ended, in milliseconds from the workout's `start_at`.
        end_offset_ms?: u64 = nonnegative_int(),
        /// Totals the source reported for this part, such as distance or average power.
        /// May be empty.
        source_reported_summaries: Vec<SourceReportedSummary>,
    }
}

model_object! {
    /// One workout a source recorded, or the athlete logged, with its times and results.
    pub struct WorkoutSessionData {
        /// The record ID of the source this workout came from.
        source_id: String = record_id(),
        /// The source's own ID for this workout. Absent when the source gave none.
        provider_record_id?: String,
        /// The periods the provider assigned this workout to, such as a WHOOP cycle.
        provider_reporting_periods?: Vec<ProviderReportingPeriod>,
        /// When this workout reached the software, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which clock gave it.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as the provider's own time or the import time.
        received_at_basis: ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
        /// The basis on which the software stored the values, such as the source's own
        /// activity label or a machine the athlete named. The source did not send it.
        field_basis?: FieldBasis,
        /// When the workout began, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        start_at: String = utc_timestamp(),
        /// When the workout ended, a UTC instant. It cannot be before `start_at`.
        end_at: String = utc_timestamp(),
        /// The start time text the source wrote, and how it was read.
        input_start_timestamp: InputTimestampReceipt,
        /// The end time text the source wrote, and how it was read.
        input_end_timestamp: InputTimestampReceipt,
        /// The kind of activity as the source named it, such as `Running`.
        activity_type?: String,
        /// The workout's title, as the source or the athlete gave it.
        name?: String,
        /// A description of the workout, as the source gave it.
        description?: String,
        /// The result or notes as free text, such as the words the athlete logged. A
        /// workout logged only as text has no `sets`.
        text_result?: String,
        /// Retired: new writes refuse it from 3.0.0. The athlete's maximum heart rate, in
        /// beats per minute. It is not the workout's peak, which is the `max_heart_rate`
        /// summary. The athlete's maximum heart rate is now an intensity reference.
        maximum_heart_rate_bpm?: f64 = positive(),
        /// Retired: new writes refuse it from 3.0.0. The athlete's resting heart rate, in
        /// beats per minute. Resting heart rate now comes from measured readings.
        resting_heart_rate_bpm?: f64 = positive(),
        /// Heart rate readings during the workout, each timed from `start_at`.
        heart_rate_samples?: Vec<HeartRateSample>,
        /// The strength sets done in the workout.
        sets?: Vec<StrengthSet>,
        /// The points of the route the workout followed.
        route?: Vec<RoutePoint>,
        /// Totals the source reported for the whole workout, such as distance or average
        /// power. May be empty.
        source_reported_summaries: Vec<SourceReportedSummary>,
        /// The parts of the workout, such as laps, each with its own totals.
        segments?: Vec<WorkoutSessionSegment>,
        /// What the body was doing, such as running or rowing (D295). New in 3.0.0.
        sport?: Sport,
        /// The machine that produced the numbers, such as a treadmill, or `none` (D295).
        /// Required when `sport` is present. New in 3.0.0.
        machine?: Machine,
        /// The machine's manufacturer and model. New in 3.0.0.
        machine_details?: MachineDetails,
        /// The surroundings during the workout, such as altitude, temperature, humidity,
        /// or whether it was indoors. New in 3.0.0.
        environment?: Environment,
        /// The fingerprint of the file the workout came from (D307).
        original_file?: OriginalFile,
    }
    refine(refine_workout_session)
}

/// Workout fields that new writes refuse from 3.0.0 (D301). Saved workouts
/// keep them until edited. The athlete's maximum heart rate is an
/// `intensity_reference`, and resting heart rate comes from measured readings.
pub const RETIRED_WORKOUT_FIELDS: [&str; 2] = ["maximum_heart_rate_bpm", "resting_heart_rate_bpm"];

impl WorkoutSessionData {
    /// The retired fields this workout holds, in published order (D301).
    pub fn retired_fields(&self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        if self.maximum_heart_rate_bpm.is_some() {
            fields.push(RETIRED_WORKOUT_FIELDS[0]);
        }
        if self.resting_heart_rate_bpm.is_some() {
            fields.push(RETIRED_WORKOUT_FIELDS[1]);
        }
        fields
    }

    /// The workout without its retired fields (D301).
    pub fn without_retired_fields(mut self) -> Self {
        self.maximum_heart_rate_bpm = None;
        self.resting_heart_rate_bpm = None;
        self
    }
}

fn refine_workout_session(value: &Value, issues: &mut Vec<Issue>) {
    if !end_not_before_start(value, "start_at", "end_at") {
        custom(issues, &["end_at"], "Workout session end cannot precede its start");
    }
    sport_needs_machine(value, &[], issues);
    if value.pointer("/field_basis/machine").is_some() && !has(value, "machine") {
        custom(
            issues,
            &["field_basis", "machine"],
            "field_basis.machine says how machine was filled, so it needs machine",
        );
    }
    let sport = value.get("sport").and_then(Value::as_str).and_then(Sport::parse);
    if let Some(summaries) = value.get("source_reported_summaries") {
        device_total_units(summaries, sport, &["source_reported_summaries"], issues);
    }
    for (index, segment) in value.get("segments").and_then(Value::as_array).into_iter().flatten().enumerate() {
        if let Some(summaries) = segment.get("source_reported_summaries") {
            let index = index.to_string();
            device_total_units(summaries, sport, &["segments", index.as_str(), "source_reported_summaries"], issues);
        }
    }
}

model_object! {
    /// One part of a benchmark result, such as one round, with its own score.
    pub struct BenchmarkResultSegment {
        /// The name of the part, such as `21` for a round of 21 repetitions.
        label: String,
        /// The score for this part. Absent when the part has no score of its own.
        score?: Score,
    }
}

model_enum! {
    /// Whether a benchmark was done as written or changed to suit the athlete.
    pub enum Scaling {
        /// Done as prescribed: the workout as written.
        /// Stored as `rx`.
        Rx = "rx",
        /// Stored as `scaled`.
        Scaled = "scaled",
    }
}

model_object! {
    /// One attempt at a benchmark and its score.
    pub struct BenchmarkResultData {
        /// The record ID of the source this result came from. A result the athlete typed
        /// in uses the `manual` source.
        source_id: String = record_id(),
        /// The source's own ID for this result. Absent when the source gave none.
        provider_record_id?: String,
        /// The periods the provider assigned this result to.
        provider_reporting_periods?: Vec<ProviderReportingPeriod>,
        /// When this result reached the software, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which clock gave it.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as the provider's own time or the import time.
        received_at_basis: ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
        /// The basis on which the software stored the values, such as entered by hand.
        /// The source did not send it.
        field_basis?: FieldBasis,
        /// The record ID of the benchmark definition this result is for.
        benchmark_definition_id: String = record_id(),
        /// When the attempt happened, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        recorded_at: String = utc_timestamp(),
        /// The time text the source wrote for the attempt, and how it was read.
        input_timestamp: InputTimestampReceipt,
        /// The score. The benchmark's score type says which field of the score counts.
        score: Score,
        /// The score as the source wrote it, such as `4:41`.
        input_score_text?: String,
        /// Whether the workout was done as prescribed or scaled. Absent when not stated.
        scaling?: Scaling,
        /// The record ID of the workout in which the attempt happened.
        workout_session_id?: String = record_id(),
        /// The parts of the result in order, such as rounds, each with its own score.
        segments?: Vec<BenchmarkResultSegment>,
    }
}

model_object! {
    /// A total or duration a source reported, such as a day's active energy. It is not a
    /// single reading or a composite score.
    pub struct ProviderSummaryData {
        /// The record ID of the source this total came from.
        source_id: String = record_id(),
        /// The source's own ID for this total. Absent when the source gave none.
        provider_record_id?: String,
        /// The periods the provider assigned this total to, such as an Apple activity day.
        /// A summary needs this or `recorded_at`.
        provider_reporting_periods?: Vec<ProviderReportingPeriod>,
        /// When this total reached the software, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which clock gave it.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as the provider's own time or the import time.
        received_at_basis: ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
        /// The basis on which the software stored the values, such as the provider's own
        /// number. The source did not send it.
        field_basis?: FieldBasis,
        /// The name of the total, such as `active_energy_burned`.
        summary_type: String,
        /// The total in its standard unit, with the value and unit the source wrote.
        value: SourceValue,
        /// When the total applies, a UTC instant such as `2026-01-02T03:04:05.678Z`. A
        /// summary needs this or at least one provider reporting period.
        recorded_at?: String = utc_timestamp(),
        /// The time text the source wrote for this total, and how it was read.
        input_timestamp: InputTimestampReceipt,
    }
    refine(refine_provider_summary)
}

fn refine_provider_summary(value: &Value, issues: &mut Vec<Issue>) {
    if !reporting_period_or_instant(value) {
        custom(
            issues,
            &["provider_reporting_periods"],
            "A provider summary needs an instant or a provider reporting period",
        );
    }
}

model_object! {
    /// A score a provider calculated, such as recovery, strain, readiness, or a sleep
    /// score. It is not a sensor reading.
    pub struct ProviderScoreData {
        /// The record ID of the source this score came from.
        source_id: String = record_id(),
        /// The source's own ID for this score. Absent when the source gave none.
        provider_record_id?: String,
        /// The periods the provider assigned this score to, such as a WHOOP cycle or an
        /// Oura day. A score needs this or `recorded_at`.
        provider_reporting_periods?: Vec<ProviderReportingPeriod>,
        /// When this score reached the software, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which clock gave it.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as the provider's own time or the import time.
        received_at_basis: ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names they
        /// arrived with.
        supplied_fields?: SuppliedFields = super::schema::supplied_fields(),
        /// The basis on which the software stored the values, such as the provider's own
        /// score. The source did not send it.
        field_basis?: FieldBasis,
        /// The provider's name for the score, such as `readiness` or `sleep_score`.
        metric: String,
        /// The score, with the value the source wrote.
        value: SourceValue,
        /// The scale of the score, such as `0-100`.
        scale: String,
        /// When the score applies, a UTC instant such as `2026-01-02T03:04:05.678Z`. A
        /// score needs this or at least one provider reporting period.
        recorded_at?: String = utc_timestamp(),
        /// The time text the source wrote for this score, and how it was read.
        input_timestamp: InputTimestampReceipt,
    }
    refine(refine_provider_score)
}

fn refine_provider_score(value: &Value, issues: &mut Vec<Issue>) {
    if !reporting_period_or_instant(value) {
        custom(
            issues,
            &["provider_reporting_periods"],
            "A provider score needs an instant or a provider reporting period",
        );
    }
}

// ---- Athlete reports ----------------------------------------------------

model_enum! {
    /// What an athlete report is about.
    pub enum AthleteReportType {
        /// Stored as `sleep_quality`.
        SleepQuality = "sleep_quality",
        /// Stored as `soreness`.
        Soreness = "soreness",
        /// Stored as `stress`.
        Stress = "stress",
        /// Stored as `mood`.
        Mood = "mood",
        /// Stored as `energy`.
        Energy = "energy",
        /// Stored as `note`.
        Note = "note",
        /// The athlete's rating of a whole session, such as a session RPE (D238).
        /// Stored as `session_effort`.
        SessionEffort = "session_effort",
        /// An injury or pain the athlete reports (D310). Not a diagnosis.
        /// Stored as `injury`.
        Injury = "injury",
        /// An illness the athlete reports (D310). Not a diagnosis.
        /// Stored as `illness`.
        Illness = "illness",
    }
}

model_enum! {
    /// How the athlete gave a report or a nutrition entry.
    pub enum ReportedVia {
        /// Stored as `text`.
        Text = "text",
        /// Stored as `voice`.
        Voice = "voice",
        /// Stored as `photo`.
        Photo = "photo",
    }
}

model_object! {
    /// Something the athlete said about themselves, such as soreness, mood, or the effort
    /// of a session. It has no source: no device measured it.
    pub struct AthleteReportData {
        /// What the report is about.
        report_type: AthleteReportType,
        /// When the athlete made the report, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`.
        reported_at: String = utc_timestamp(),
        /// The time text given for `reported_at`, and how it was read.
        input_reported_at: InputTimestampReceipt,
        /// How the athlete gave the report: text, voice, or photo.
        reported_via: ReportedVia,
        /// The athlete's rating, on the scale in `rating_scale`. Required for a
        /// `session_effort` report.
        rating?: f64,
        /// The scale of `rating`, such as `0-10` or `1-5`. Required when `rating` is present.
        rating_scale?: String,
        /// The part of the body the report is about, such as `knee`.
        body_region?: String,
        /// The athlete's words, as free text.
        note?: String,
        /// The time the report covers, in seconds. Greater than zero. For a
        /// `session_effort` report, it is the time the rating covers.
        duration_seconds?: f64 = positive(),
        /// The record IDs of attachments for this report, such as a photo.
        attachment_ids?: Vec<String> = record_id_array(),
        /// The workout this report describes (D238).
        workout_session_id?: String = record_id(),
        /// Which side of the body is hurt: left, right, or both. Only on an `injury`
        /// report (D310). New in 3.0.0.
        side?: Side,
        /// Whether the problem began suddenly or gradually. Only on an `injury` or
        /// `illness` report. New in 3.0.0.
        onset?: Onset,
        /// The day the problem began, a calendar day `YYYY-MM-DD`. Only on an `injury` or
        /// `illness` report. New in 3.0.0.
        onset_date?: String = calendar_date(),
        /// Whether the problem is new, ongoing, or resolved. Only on an `injury` or
        /// `illness` report. New in 3.0.0.
        problem_status?: ProblemStatus,
        /// How much the athlete trained over the past 7 days with the problem: fully,
        /// less than planned, or not at all. Only on an `injury` or `illness` report.
        /// New in 3.0.0.
        training_impact?: TrainingImpact,
        /// The record ID of the first report of the same problem, an athlete report of
        /// the same type. Only on an `injury` or `illness` report. New in 3.0.0.
        first_report_id?: String = record_id(),
    }
    refine(refine_athlete_report)
}

fn refine_athlete_report(value: &Value, issues: &mut Vec<Issue>) {
    if has(value, "rating") && !has(value, "rating_scale") {
        custom(issues, &["rating_scale"], "A rating needs its scale");
    }
    let report_type = value.get("report_type").and_then(Value::as_str);
    if report_type == Some("session_effort") && !has(value, "rating") {
        custom(issues, &["rating"], "A session effort report needs a rating");
    }
    let problem = matches!(report_type, Some("injury") | Some("illness"));
    for field in PROBLEM_REPORT_FIELDS {
        if has(value, field) && !problem {
            custom(issues, &[field], format!("{field} is used only on an injury or illness report"));
        }
    }
    if report_type == Some("illness") && has(value, "side") {
        custom(issues, &["side"], "side is used only on an injury report");
    }
}

model_object! {
    /// One nutrient amount in a food or drink, such as its protein.
    pub struct ReportedNutrient {
        /// The nutrient's name.
        nutrient_name: String,
        /// The amount of the nutrient, in `unit`.
        amount: f64,
        /// The unit of `amount`.
        unit: String,
    }
}

model_object! {
    /// One food or drink, with any amount and nutrients given for it.
    pub struct ReportedNutritionItem {
        /// The food or drink, in words.
        food_description: String,
        /// How much was eaten or drunk, in `amount_unit`.
        amount?: f64,
        /// The unit of `amount`, such as `ml`.
        amount_unit?: String,
        /// The nutrients in this item.
        nutrients?: Vec<ReportedNutrient>,
    }
}

model_object! {
    /// What the athlete said they ate or drank, in the athlete's own words. It has no
    /// source. A model's reading of it is a separate `nutrition_model_interpretation`.
    pub struct NutritionEntryData {
        /// When the athlete made the entry, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`.
        reported_at: String = utc_timestamp(),
        /// The time text given for `reported_at`, and how it was read.
        input_reported_at: InputTimestampReceipt,
        /// How the athlete gave the entry: text, voice, or photo.
        reported_via: ReportedVia,
        /// The athlete's description of what they ate or drank, in their own words.
        athlete_description: String,
        /// The foods and drinks the athlete named, with any amounts they gave.
        reported_items: Vec<ReportedNutritionItem>,
        /// The record IDs of attachments for this entry, such as a photo of the meal.
        attachment_ids?: Vec<String> = record_id_array(),
    }
}

model_object! {
    /// A file attached to the record, such as a photo. The file's bytes are kept in a
    /// separate file. They are not inside the record.
    pub struct AttachmentData {
        /// The file's original name.
        file_name: String,
        /// The file's media type, such as `image/jpeg`.
        media_type: String,
        /// The file's size, in bytes. Zero or more.
        byte_count: u64 = nonnegative_int(),
        /// The SHA-256 digest of the file's bytes, as 64 lowercase hexadecimal characters.
        sha256: String = sha256(),
        /// A description of the file.
        description?: String,
    }
}

// ---- Authored records ---------------------------------------------------

model_enum! {
    /// The kind of test a benchmark is.
    pub enum BenchmarkType {
        /// A named CrossFit workout (a named "workout of the day"), such as Fran or Cindy.
        /// Stored as `named_wod`.
        NamedWod = "named_wod",
        /// A running test, such as a 5 km run.
        /// Stored as `run`.
        Run = "run",
        /// A HYROX race.
        /// Stored as `hyrox`.
        Hyrox = "hyrox",
        /// Stored as `lift`.
        Lift = "lift",
        /// Any other test.
        /// Stored as `custom`.
        Custom = "custom",
    }
}

model_enum! {
    /// What a benchmark's score measures, and so which field of a score it uses.
    pub enum ScoreType {
        /// The time taken, in `duration_s`. A lower time is better.
        /// Stored as `time`.
        Time = "time",
        /// Repetitions, in `reps`.
        /// Stored as `reps`.
        Reps = "reps",
        /// The load lifted, in `weight_kg`.
        /// Stored as `load`.
        Load = "load",
        /// Mean power over `score_duration_s` (D304). New in 3.0.0.
        /// Stored as `power`.
        Power = "power",
        /// Distance covered in `score_duration_s`. New in 3.0.0.
        /// Stored as `distance`.
        Distance = "distance",
        /// Energy, such as calories on a machine, in `score_duration_s`. New in 3.0.0.
        /// Stored as `energy`.
        Energy = "energy",
    }
}

impl ScoreType {
    /// Whether a higher score is better: every type except time (D304).
    pub fn higher_is_better(self) -> bool {
        self != ScoreType::Time
    }

    /// Whether the definition must say how long the test lasts.
    pub fn needs_duration(self) -> bool {
        matches!(self, ScoreType::Power | ScoreType::Distance | ScoreType::Energy)
    }
}

model_object! {
    /// A repeatable test, such as Fran or a 5 km run, and how it is scored.
    pub struct BenchmarkDefinitionData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// A short name for the benchmark, unique in the record, such as `fran`. Lowercase
        /// letters, digits, hyphens, and underscores.
        benchmark_key: String = benchmark_key(),
        /// The kind of test.
        benchmark_type: BenchmarkType,
        /// What the score measures, and so which field of a score counts.
        score_type: ScoreType,
        /// What the test is, in words, such as `5 kilometer run for time`.
        definition: String,
        /// Short labels for the test, such as `short` or `endurance`.
        tags?: Vec<String> = text_array(),
        /// How long a power, distance, or energy test lasts (D304).
        score_duration_s?: f64 = positive(),
    }
    refine(refine_benchmark_definition)
}

fn refine_benchmark_definition(value: &Value, issues: &mut Vec<Issue>) {
    let score_type = value.get("score_type").and_then(Value::as_str).and_then(ScoreType::parse);
    match score_type {
        Some(score_type) if score_type.needs_duration() && !has(value, "score_duration_s") => custom(
            issues,
            &["score_duration_s"],
            format!("A {} benchmark says how long it lasts in score_duration_s", score_type.as_str()),
        ),
        Some(score_type) if !score_type.needs_duration() && has(value, "score_duration_s") => {
            custom(issues, &["score_duration_s"], "score_duration_s is used only with power, distance, and energy")
        }
        _ => {}
    }
}

model_object! {
    /// A range of scores. A score equal to either end is inside the range.
    pub struct ScoreRange {
        /// The end of the range with the smaller number.
        low: Score,
        /// The end of the range with the larger number.
        high: Score,
    }
}

model_object! {
    /// A prediction of the score on one benchmark.
    pub struct PredictionData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The record ID of the benchmark definition the prediction is for.
        benchmark_definition_id: String = record_id(),
        /// The score the prediction expects.
        predicted_score: Score,
        /// The range the prediction expects the score to fall in. Absent when the
        /// prediction gives no range.
        predicted_range?: ScoreRange,
        /// How sure the author is: low, moderate, or high.
        confidence: Confidence,
        /// Why the author expects this score.
        reasoning: String,
    }
}

model_object! {
    /// A link from one prediction to the benchmark result it predicted, each at an exact
    /// revision. Both must use the same benchmark definition.
    pub struct PredictionResultLinkData {
        /// The prediction, at its exact revision.
        prediction: EvidenceReference,
        /// The benchmark result, at its exact revision.
        benchmark_result: EvidenceReference,
        /// Who made the link. It cannot be a coach.
        created_by: RecordActor,
        /// When the link was made, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        linked_at: String = utc_timestamp(),
        /// The version of the link's content, a whole number from 1.
        content_version: u64 = positive_int(),
        /// Where the link stands, such as `active` or `superseded`.
        status: AuthoredRecordStatus,
    }
}

model_object! {
    /// How far a prediction was from the actual result. The software writes it with
    /// fixed arithmetic in the benchmark's own score unit.
    pub struct PredictionGradeData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The prediction-to-result link this grade is for, at its exact revision.
        prediction_result_link: EvidenceReference,
        /// The predicted value minus the actual value, in the benchmark's score unit,
        /// rounded to two decimal places.
        signed_error: f64,
        /// The size of the error as a percentage of the actual value, rounded to one
        /// decimal place. Zero or more.
        absolute_error_percentage: f64 = nonnegative(),
        /// Whether the actual value fell inside the predicted range, ends included. False
        /// when the prediction has no range.
        result_in_predicted_range: bool,
        /// A copy of the predicted score.
        predicted_score: Score,
        /// A copy of the actual result's score.
        actual_score: Score,
    }
}

model_object! {
    /// One recorded reason that may explain why a prediction missed.
    pub struct PredictionErrorCause {
        /// The record that supports this cause, at its exact revision.
        evidence: EvidenceReference,
        /// What that record shows and how it relates to the miss.
        explanation: String,
    }
}

model_enum! {
    /// Which way the actual result differed from the prediction.
    pub enum ErrorDirection {
        /// The actual result was faster than predicted.
        /// Stored as `faster`.
        Faster = "faster",
        /// The actual result was slower than predicted.
        /// Stored as `slower`.
        Slower = "slower",
        /// The actual score was higher than predicted.
        /// Stored as `higher`.
        Higher = "higher",
        /// The actual score was lower than predicted.
        /// Stored as `lower`.
        Lower = "lower",
    }
}

model_enum! {
    /// How large a prediction's miss was, by the absolute error percentage.
    pub enum ErrorSeverity {
        /// An error under 5 percent.
        /// Stored as `minor`.
        Minor = "minor",
        /// An error from 5 to 15 percent.
        /// Stored as `significant`.
        Significant = "significant",
        /// An error over 15 percent.
        /// Stored as `severe`.
        Severe = "severe",
    }
}

model_object! {
    /// Why a prediction differed from the actual result, based only on recorded evidence.
    pub struct PredictionErrorAnalysisData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The grade this analysis explains, at its exact revision.
        prediction_grade: EvidenceReference,
        /// Which way the actual result differed from the prediction.
        error_direction: ErrorDirection,
        /// How large the miss was.
        error_severity: ErrorSeverity,
        /// The recorded causes, in order. Empty when nothing in the record explains the miss.
        causes: Vec<PredictionErrorCause>,
        /// Whether the miss is unexplained. It must be true when `causes` is empty.
        unexplained: bool,
        /// A short lesson for future predictions.
        lesson?: String,
    }
    refine(refine_error_analysis)
}

fn refine_error_analysis(value: &Value, issues: &mut Vec<Issue>) {
    let unexplained = value.get("unexplained").and_then(Value::as_bool).unwrap_or(false);
    let causes = value.get("causes").and_then(Value::as_array).map_or(0, Vec::len);
    if !unexplained && causes == 0 {
        custom(issues, &["unexplained"], "An analysis without causes must mark the error unexplained");
    }
}

model_object! {
    /// A training plan: its aim and the days it covers. Its sessions are planned
    /// session records that name it.
    pub struct TrainingPlanData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The plan's title.
        title: String,
        /// What the plan aims to achieve.
        objective?: String,
        /// The first day of the plan, a calendar day `YYYY-MM-DD`.
        start_date?: String = calendar_date(),
        /// The last day of the plan, a calendar day `YYYY-MM-DD`.
        end_date?: String = calendar_date(),
        /// The event the plan prepares for (D299). New in 3.0.0.
        event_id?: String = record_id(),
    }
}

model_enum! {
    /// Whether a planned session is still planned, was done, or will not happen.
    pub enum CompletionStatus {
        /// Stored as `planned`.
        Planned = "planned",
        /// Stored as `completed`.
        Completed = "completed",
        /// Stored as `skipped`.
        Skipped = "skipped",
        /// Stored as `cancelled`.
        Cancelled = "cancelled",
    }
}

model_object! {
    /// One training session planned for a day, with its blocks of work.
    pub struct PlannedSessionData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The record ID of the training plan this session belongs to. Absent for a
        /// session outside any plan.
        training_plan_id?: String = record_id(),
        /// The session's title.
        title: String,
        /// The day the session is planned for, a calendar day `YYYY-MM-DD`. A session
        /// needs this or `scheduled_start_at`.
        scheduled_date?: String = calendar_date(),
        /// The planned start, a UTC instant such as `2026-01-02T03:04:05.678Z`. A session
        /// needs this or `scheduled_date`.
        scheduled_start_at?: String = utc_timestamp(),
        /// The kind of activity planned, as free text.
        activity_type?: String,
        /// The parts of the session in order, such as a warm-up and the main work.
        blocks: Vec<PlannedSessionBlock>,
        /// Whether the session is still planned, completed, skipped, or cancelled.
        completion_status: CompletionStatus,
        /// The record ID of the workout that completed this session. The workout does not
        /// link back.
        completed_workout_session_id?: String = record_id(),
        /// The sport of the whole session (D295). New in 3.0.0.
        sport?: Sport,
        /// The machine of the whole session, such as a rowing machine, or `none` (D295).
        /// Required when `sport` is present. New in 3.0.0.
        machine?: Machine,
        /// The machine's manufacturer and model. New in 3.0.0.
        machine_details?: MachineDetails,
    }
    refine(refine_planned_session)
}

fn refine_planned_session(value: &Value, issues: &mut Vec<Issue>) {
    if !has(value, "scheduled_date") && !has(value, "scheduled_start_at") {
        custom(issues, &["scheduled_date"], "A planned session needs a date or start instant");
    }
    sport_needs_machine(value, &[], issues);
    let session_sport = has(value, "sport");
    for (index, block) in value.get("blocks").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let mut path = vec!["blocks".to_string(), index.to_string()];
        threshold_targets_need_sport(block, session_sport, &mut path, issues);
    }
}

model_object! {
    /// A note of coaching advice or context for the athlete.
    pub struct CoachingNoteData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The note's title.
        title?: String,
        /// The note's text.
        note: String,
        /// The first day the note applies to, a calendar day `YYYY-MM-DD`.
        applies_from?: String = calendar_date(),
        /// The last day the note applies to, a calendar day `YYYY-MM-DD`.
        applies_to?: String = calendar_date(),
    }
}

model_object! {
    /// A saved review of a period of training, with a summary and recommendations.
    pub struct SavedTrainingReviewData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The first day of the period reviewed, a calendar day `YYYY-MM-DD`.
        period_start: String = calendar_date(),
        /// The last day of the period reviewed, a calendar day `YYYY-MM-DD`.
        period_end: String = calendar_date(),
        /// What the review found.
        summary: String,
        /// The review's recommendations, one per item.
        recommendations?: Vec<String> = text_array(),
    }
}

model_object! {
    /// Something the athlete is working toward, such as a score on a benchmark by a date.
    pub struct GoalData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The goal's title.
        title: String,
        /// A longer description of the goal.
        description?: String,
        /// The day to reach the goal by, a calendar day `YYYY-MM-DD`. Absent when the goal
        /// names an event, because the date then comes from the event.
        target_date?: String = calendar_date(),
        /// The record ID of the benchmark definition the goal is measured on.
        target_benchmark_definition_id?: String = record_id(),
        /// The score the goal aims for on that benchmark.
        target_score?: Score,
        /// The event this goal is for (D299). New in 3.0.0. A goal with an
        /// event takes its date from the event, so it has no target_date.
        event_id?: String = record_id(),
    }
    refine(refine_goal)
}

fn refine_goal(value: &Value, issues: &mut Vec<Issue>) {
    if has(value, "event_id") && has(value, "target_date") {
        custom(
            issues,
            &["target_date"],
            "A goal with an event takes its date from the event, so it has no target_date",
        );
    }
}

fn unit_interval() -> SchemaRef {
    static SCHEMA: std::sync::LazyLock<Schema> =
        std::sync::LazyLock::new(|| super::schema::number().check(min(0.0)).check(max(1.0)));
    &SCHEMA
}

model_object! {
    /// A model's reading of a nutrition entry, such as the foods and nutrients it
    /// estimates. The athlete's own entry stays unchanged in its record.
    pub struct NutritionModelInterpretationData {
        /// Who wrote this record, when, from which records, and its status.
        authorship: AuthoredRecordMetadata,
        /// The record ID of the nutrition entry this reading is about.
        nutrition_entry_id: String = record_id(),
        /// How sure the model is, from 0 to 1.
        confidence: f64 = unit_interval(),
        /// The foods and drinks as the model reads them, with amounts and nutrients.
        interpreted_items: Vec<ReportedNutritionItem>,
        /// How the model reached its reading.
        explanation?: String,
    }
}
