//! Shapes that 3.0.0 adds for training context (spec section 4.1): what the
//! body is doing, the machine that produced the numbers, the surroundings,
//! and how far into a session or event something happens.
//!
//! Each shape has one meaning wherever a record uses it (D291). A record that
//! has `sport` also has `machine` (D295). `environment` describes only the
//! surroundings, and `after` only what was already done (D296).

use std::sync::LazyLock;

use super::common::{calendar_date, utc_timestamp, AuthoredRecordMetadata, EvidenceReference};
use super::schema::{custom, max, min, nonnegative, number, Issue, Schema, SchemaRef};
use crate::json::Value;
use crate::{model_enum, model_object};

model_enum! {
    /// What the body is doing (D295).
    pub enum Sport {
        /// Stored as `running`.
        Running = "running",
        /// Stored as `walking`.
        Walking = "walking",
        /// Stored as `cycling`.
        Cycling = "cycling",
        /// Stored as `swimming`.
        Swimming = "swimming",
        /// Stored as `rowing`.
        Rowing = "rowing",
        /// Cross-country skiing. A ski erg workout is this sport with `machine: ski_erg`.
        /// Stored as `cross_country_skiing`.
        CrossCountrySkiing = "cross_country_skiing",
        /// Stored as `strength`.
        Strength = "strength",
        /// Mixed training such as high-intensity interval training (HIIT) or cross
        /// training.
        /// Stored as `functional_fitness`.
        FunctionalFitness = "functional_fitness",
        /// Stored as `other`.
        Other = "other",
    }
}

model_enum! {
    /// The machine that produced the numbers (D295). `none` means no machine.
    /// `unknown` means the source did not say; it never matches a threshold
    /// automatically.
    pub enum Machine {
        /// No machine produced the numbers.
        /// Stored as `none`.
        None = "none",
        /// Stored as `treadmill`.
        Treadmill = "treadmill",
        /// A stationary bike, including a smart trainer with the athlete's own bike.
        /// Stored as `stationary_bike`.
        StationaryBike = "stationary_bike",
        /// Stored as `air_bike`.
        AirBike = "air_bike",
        /// Stored as `rowing_machine`.
        RowingMachine = "rowing_machine",
        /// A ski erg. Its sport is `cross_country_skiing`.
        /// Stored as `ski_erg`.
        SkiErg = "ski_erg",
        /// A machine not in this list.
        /// Stored as `other`.
        Other = "other",
        /// The source did not say. It never matches a threshold automatically.
        /// Stored as `unknown`.
        Unknown = "unknown",
    }
}

model_object! {
    /// Who made a machine and which model it is, as the source or the athlete
    /// supplied them.
    pub struct MachineDetails {
        /// The company that made the machine. At least one of `manufacturer` and
        /// `model` is present.
        manufacturer?: String,
        /// The machine's model name.
        model?: String,
    }
    refine(refine_machine_details)
}

fn refine_machine_details(value: &Value, issues: &mut Vec<Issue>) {
    if value.get("manufacturer").is_none() && value.get("model").is_none() {
        custom(issues, &[], "machine_details needs a manufacturer, a model, or both");
    }
}

fn percent() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| number().check(min(0.0)).check(max(100.0)));
    &SCHEMA
}

model_object! {
    /// The surroundings (D296): altitude, temperature, humidity, and whether
    /// it was indoors. It says nothing about the athlete.
    #[cfg_attr(feature = "uniffi", uniffi(name = "TrainingEnvironment"))]
    pub struct Environment {
        /// The altitude, in metres.
        altitude_m?: f64,
        /// The temperature of the surroundings, in degrees Celsius.
        temperature_c?: f64,
        /// The humidity, in percent, from 0 to 100.
        humidity_pct?: f64 = percent(),
        /// True when the activity was indoors. Set only from an explicit indoor flag,
        /// never from the machine.
        indoor?: bool,
    }
    refine(refine_environment)
}

fn refine_environment(value: &Value, issues: &mut Vec<Issue>) {
    let Value::Object(fields) = value else { return };
    if fields.is_empty() {
        custom(issues, &[], "environment needs at least one of altitude_m, temperature_c, humidity_pct, or indoor");
    }
}

model_object! {
    /// What was already done, counted from the start of the session or event
    /// (D296). The field that holds it says what it is for: a threshold
    /// applies after it, a block starts after it, a key effort comes after it.
    pub struct After {
        /// The time already passed since the start, in seconds. Zero or more.
        time_s?: f64 = nonnegative(),
        /// The distance already covered since the start, in metres. Zero or more.
        distance_m?: f64 = nonnegative(),
        /// The work already done since the start, in kilojoules. Zero or more.
        work_kj?: f64 = nonnegative(),
        /// The work already done above the threshold that `threshold_reference`
        /// names, in kilojoules. Zero or more. Needs `threshold_reference`.
        work_above_threshold_kj?: f64 = nonnegative(),
        /// The exact version of the threshold that `work_above_threshold_kj` is
        /// counted above, as a record ID and revision. Used only with
        /// `work_above_threshold_kj`.
        threshold_reference?: EvidenceReference,
    }
    refine(refine_after)
}

fn refine_after(value: &Value, issues: &mut Vec<Issue>) {
    let has = |key: &str| value.get(key).is_some();
    if !["time_s", "distance_m", "work_kj", "work_above_threshold_kj"].iter().any(|key| has(key)) {
        custom(issues, &[], "after needs at least one of time_s, distance_m, work_kj, or work_above_threshold_kj");
    }
    if has("work_above_threshold_kj") && !has("threshold_reference") {
        custom(
            issues,
            &["threshold_reference"],
            "work_above_threshold_kj needs threshold_reference, the threshold the work is counted above",
        );
    }
    if has("threshold_reference") && !has("work_above_threshold_kj") {
        custom(issues, &["threshold_reference"], "threshold_reference is used only with work_above_threshold_kj");
    }
}

/// Check that `machine` is present wherever `sport` or `machine_details` is
/// (D295). `path` is the path of the object that holds them.
pub fn sport_needs_machine(value: &Value, path: &[&str], issues: &mut Vec<Issue>) {
    if value.get("sport").is_some() && value.get("machine").is_none() {
        let mut full: Vec<&str> = path.to_vec();
        full.push("machine");
        custom(issues, &full, "machine is required wherever sport is present; use unknown when the source did not say");
    }
    if value.get("machine_details").is_some() && value.get("machine").is_none() {
        let mut full: Vec<&str> = path.to_vec();
        full.push("machine");
        custom(issues, &full, "machine_details needs machine");
    }
}

// ---- intensity_reference (spec section 4.3, D294, D318, D319) -------------

model_enum! {
    /// What an intensity reference holds. Each quantity has one unit.
    pub enum IntensityQuantity {
        /// The power at the upper of the two thresholds, such as critical power,
        /// in watts (`W`).
        /// Stored as `threshold_power`.
        ThresholdPower = "threshold_power",
        /// The heart rate at the upper of the two thresholds, in beats per minute
        /// (`bpm`).
        /// Stored as `threshold_heart_rate`.
        ThresholdHeartRate = "threshold_heart_rate",
        /// The speed at the upper of the two thresholds, such as critical speed, in
        /// metres per second (`m/s`). A pace is stored as a speed.
        /// Stored as `threshold_speed`.
        ThresholdSpeed = "threshold_speed",
        /// The athlete's maximum heart rate, in beats per minute (`bpm`).
        /// Stored as `maximum_heart_rate`.
        MaximumHeartRate = "maximum_heart_rate",
        /// The heaviest load for one full repetition of `movement`, in kilograms
        /// (`kg`).
        /// Stored as `one_rep_max`.
        OneRepMax = "one_rep_max",
        /// The work the athlete can do above threshold power, in kilojoules (`kJ`).
        /// Stored as `work_capacity_above_threshold`.
        WorkCapacityAboveThreshold = "work_capacity_above_threshold",
        /// The highest power over a very short time, such as the best 1-second or
        /// 5-second power, in watts (`W`).
        /// Stored as `peak_power`.
        PeakPower = "peak_power",
        /// A time to exhaustion, in seconds (`s`).
        /// Stored as `time_to_exhaustion`.
        TimeToExhaustion = "time_to_exhaustion",
        /// The heart rate at the aerobic threshold, the lower of the two
        /// thresholds, in beats per minute (`bpm`).
        /// Stored as `aerobic_threshold_heart_rate`.
        AerobicThresholdHeartRate = "aerobic_threshold_heart_rate",
        /// The power at the aerobic threshold, the lower of the two thresholds, in
        /// watts (`W`).
        /// Stored as `aerobic_threshold_power`.
        AerobicThresholdPower = "aerobic_threshold_power",
        /// The speed at the aerobic threshold, the lower of the two thresholds, in
        /// metres per second (`m/s`).
        /// Stored as `aerobic_threshold_speed`.
        AerobicThresholdSpeed = "aerobic_threshold_speed",
        /// The distance the athlete can cover above threshold speed, in metres
        /// (`m`).
        /// Stored as `distance_capacity_above_threshold`.
        DistanceCapacityAboveThreshold = "distance_capacity_above_threshold",
    }
}

impl IntensityQuantity {
    /// The one unit a value of this quantity is written in.
    pub fn unit(self) -> &'static str {
        use IntensityQuantity::*;
        match self {
            ThresholdPower | PeakPower | AerobicThresholdPower => "W",
            ThresholdHeartRate | MaximumHeartRate | AerobicThresholdHeartRate => "bpm",
            ThresholdSpeed | AerobicThresholdSpeed => "m/s",
            OneRepMax => "kg",
            WorkCapacityAboveThreshold => "kJ",
            TimeToExhaustion => "s",
            DistanceCapacityAboveThreshold => "m",
        }
    }

    /// Whether a value needs `sport` and `machine`: everything except the
    /// maximum heart rate, which may have a sport, and the one-rep maximum,
    /// which names a movement instead.
    pub fn needs_sport(self) -> bool {
        !matches!(self, IntensityQuantity::MaximumHeartRate | IntensityQuantity::OneRepMax)
    }
}

model_enum! {
    /// How an intensity reference was found (D294, D318).
    pub enum IntensityBasis {
        /// A planned test. Needs evidence.
        /// Stored as `test`.
        Test = "test",
        /// A formula or a fitted model, named by `method`.
        /// Stored as `model`.
        Model = "model",
        /// A setting a device holds, such as the threshold a watch uses for zones.
        /// Stored as `device`.
        Device = "device",
        /// A person set it on purpose.
        /// Stored as `set`.
        Set = "set",
        /// Taken from the athlete's own ordinary recordings. Needs evidence.
        /// Stored as `recorded`.
        Recorded = "recorded",
    }
}

model_object! {
    /// One dated value that training intensity is set against (D294).
    pub struct IntensityReferenceData {
        /// Who wrote the value, when, and whether it is in effect. Its evidence
        /// lists the tests, workouts, or device values the value came from.
        authorship: AuthoredRecordMetadata,
        /// What the value is, such as threshold power or maximum heart rate.
        quantity: IntensityQuantity,
        /// The value, in `unit`. More than 0.
        value: f64 = super::schema::positive(),
        /// The one unit `quantity` allows: `W`, `bpm`, `m/s`, `kg`, `kJ`, `s`, or `m`.
        unit: String,
        /// The sport the value is for. Required for every quantity except
        /// `maximum_heart_rate` and `one_rep_max`.
        sport?: Sport,
        /// The machine the value is for. Required wherever `sport` is present.
        machine?: Machine,
        /// Who made the machine and which model it is. Needs `machine`.
        machine_details?: MachineDetails,
        /// The lift a `one_rep_max` is for, in the same words as strength sets, such
        /// as `back squat`. Required for `one_rep_max` and used only with it.
        movement?: String,
        /// The day the value takes effect, a calendar day, `YYYY-MM-DD`.
        effective_date: String = calendar_date(),
        /// How the value was found: a test, a model, a device setting, a person's
        /// choice, or the athlete's own recordings.
        basis: IntensityBasis,
        /// The name of the test or model that gave the value, from an open list,
        /// such as `highest_heart_rate_held_5_s`.
        method: String,
        /// The surroundings this value is for, such as heat or altitude. A value
        /// with `environment` is used only when a plan or an app names it.
        environment?: Environment,
        /// How much was already done when this value applies. A value with `after`
        /// is used only when a plan or an app names it.
        after?: After,
        /// Free text about the value.
        note?: String,
    }
    refine(refine_intensity_reference)
}

fn refine_intensity_reference(value: &Value, issues: &mut Vec<Issue>) {
    let quantity = value.get("quantity").and_then(Value::as_str).and_then(IntensityQuantity::parse);
    if let Some(quantity) = quantity {
        if let Some(unit) = value.get("unit").and_then(Value::as_str) {
            if unit != quantity.unit() {
                custom(issues, &["unit"], format!("{} is written in {}", quantity.as_str(), quantity.unit()));
            }
        }
        if quantity.needs_sport() && value.get("sport").is_none() {
            custom(issues, &["sport"], format!("{} needs sport and machine", quantity.as_str()));
        }
        if quantity == IntensityQuantity::OneRepMax && value.get("movement").is_none() {
            custom(issues, &["movement"], "one_rep_max needs the movement, in the same words as strength sets");
        }
        if quantity != IntensityQuantity::OneRepMax && value.get("movement").is_some() {
            custom(issues, &["movement"], "movement is used only with one_rep_max");
        }
    }
    sport_needs_machine(value, &[], issues);
    let basis = value.get("basis").and_then(Value::as_str);
    let evidence = value.pointer("/authorship/evidence").and_then(Value::as_array).map_or(0, Vec::len);
    if matches!(basis, Some("test") | Some("recorded")) && evidence == 0 {
        custom(
            issues,
            &["authorship", "evidence"],
            format!("basis {} needs evidence: the records the value came from", basis.unwrap_or_default()),
        );
    }
}

// ---- event (spec section 4.4, D299) ---------------------------------------

model_enum! {
    /// What happened at an event. Whether the record is in effect is
    /// `authorship.status`; this says how the event went (D299).
    pub enum EventCompletionStatus {
        /// Stored as `planned`.
        Planned = "planned",
        /// Stored as `completed`.
        Completed = "completed",
        /// Stored as `skipped`.
        Skipped = "skipped",
        /// Stored as `did_not_finish`.
        DidNotFinish = "did_not_finish",
        /// Stored as `cancelled`.
        Cancelled = "cancelled",
    }
}

model_enum! {
    /// How important an event is to the athlete: `A`, `B`, or `C`.
    pub enum EventPriority {
        /// Stored as `A`.
        A = "A",
        /// Stored as `B`.
        B = "B",
        /// Stored as `C`.
        C = "C",
    }
}

model_object! {
    /// One piece of an event. Its label matches the result's segment label.
    pub struct EventSegment {
        /// The segment's name, such as `run 1`. It is the same as the label of the
        /// matching segment in the result.
        label: String,
        /// What the body does in this segment.
        sport: Sport,
        /// The machine used in this segment, or `none`.
        machine: Machine,
        /// Who made the machine and which model it is.
        machine_details?: MachineDetails,
        /// The segment's distance, in metres. More than 0.
        distance_m?: f64 = super::schema::positive(),
        /// How long the segment is expected to take, in seconds. More than 0.
        expected_duration_s?: f64 = super::schema::positive(),
    }
}

model_object! {
    /// A part of the event that matters, and how far into it it comes.
    pub struct KeyEffort {
        /// What the effort is, in words.
        description: String,
        /// How much of the event is already done when the effort comes.
        after?: After,
        /// How long the effort is expected to last, in seconds. More than 0.
        expected_duration_s?: f64 = super::schema::positive(),
    }
}

model_object! {
    /// A race or competition (D299).
    pub struct EventData {
        /// Who wrote the event, when, and whether the record is in effect. How the
        /// event went is `completion_status`.
        authorship: AuthoredRecordMetadata,
        /// The event's name.
        title: String,
        /// What happened at the event, such as `completed` or `did_not_finish`.
        completion_status: EventCompletionStatus,
        /// The first day of the event, a calendar day, `YYYY-MM-DD`.
        start_date: String = calendar_date(),
        /// The last day of the event, `YYYY-MM-DD`. Not before `start_date`.
        end_date?: String = calendar_date(),
        /// When the event starts, a UTC instant such as `2026-01-02T03:04:05.678Z`.
        /// Absent when the start time is not known.
        start_at?: String = utc_timestamp(),
        /// How important the event is: `A`, `B`, or `C`.
        priority?: EventPriority,
        /// The kind of event, as free text, such as `fitness_race`.
        event_type?: String,
        /// The pieces of the event, at least one, each with its sport and machine.
        segments: Vec<EventSegment>,
        /// The surroundings expected at the event, such as temperature or altitude.
        expected_environment?: Environment,
        /// The parts of the event that matter, and how far into it each comes.
        key_efforts?: Vec<KeyEffort>,
        /// Free text about the event.
        description?: String,
        /// The record IDs of the workouts or benchmark results from the event, each
        /// listed once.
        result_record_ids?: Vec<String> = super::common::record_id_array(),
    }
    refine(refine_event)
}

fn refine_event(value: &Value, issues: &mut Vec<Issue>) {
    if value.get("segments").and_then(Value::as_array).is_some_and(Vec::is_empty) {
        custom(issues, &["segments"], "An event needs at least one segment");
    }
    if let (Some(start), Some(end)) =
        (value.get("start_date").and_then(Value::as_str), value.get("end_date").and_then(Value::as_str))
    {
        if end < start {
            custom(issues, &["end_date"], "An event cannot end before it starts");
        }
    }
    if let Some(ids) = value.get("result_record_ids").and_then(Value::as_array) {
        let mut seen = std::collections::HashSet::new();
        for id in ids.iter().filter_map(Value::as_str) {
            if !seen.insert(id) {
                custom(issues, &["result_record_ids"], format!("{id} is listed twice"));
            }
        }
    }
}

// ---- approval (spec section 4.2, D293) ------------------------------------

model_object! {
    /// The exact versions a coach or the athlete approved (D293).
    pub struct ApprovalData {
        /// Who approved, when, and whether the approval is in effect. The author is
        /// a coach or the athlete. `status` is `active` or `cancelled`.
        authorship: AuthoredRecordMetadata,
        /// The exact record versions approved, each as a record ID and revision. At
        /// least one, each listed once. Each is an authored record other than an
        /// approval.
        subjects: Vec<EvidenceReference>,
        /// The approver's comment.
        note?: String,
    }
    refine(refine_approval)
}

fn refine_approval(value: &Value, issues: &mut Vec<Issue>) {
    match value.get("subjects").and_then(Value::as_array) {
        Some(subjects) if subjects.is_empty() => {
            custom(issues, &["subjects"], "An approval names at least one record version");
        }
        Some(subjects) => {
            let mut seen = std::collections::HashSet::new();
            for subject in subjects {
                let key =
                    (subject.get("record_id").and_then(Value::as_str), subject.get("revision").and_then(Value::as_u64));
                if !seen.insert(key) {
                    custom(issues, &["subjects"], "An approval names each record version once");
                }
            }
        }
        None => {}
    }
    match value.pointer("/authorship/author/author_type").and_then(Value::as_str) {
        Some("athlete") | Some("coach") | None => {}
        Some(other) => custom(
            issues,
            &["authorship", "author"],
            format!("An approval is authored by a coach or the athlete, not by an {other}"),
        ),
    }
    match value.pointer("/authorship/status").and_then(Value::as_str) {
        Some("active") | Some("cancelled") | None => {}
        Some(other) => custom(
            issues,
            &["authorship", "status"],
            format!("An approval is active or cancelled, not {other}; withdrawing saves a new revision with cancelled"),
        ),
    }
}

// ---- calculation_result (spec section 4.8, D308) --------------------------

model_object! {
    /// One setting a calculation method used.
    pub struct CalculationParameter {
        /// The setting's name, such as `window_days`. Each name appears once in a
        /// result.
        name: String,
        /// The value the method used for the setting, as any JSON value.
        value: crate::json::JsonValue = super::schema::json_value(),
    }
}

model_object! {
    /// One value a calculation produced.
    pub struct CalculationValue {
        /// The value's name, such as `threshold_power`.
        name: String,
        /// The number. A true or false label is saved as 1 or 0.
        value: f64,
        /// The value's unit, such as `W`. A true or false label has the unit
        /// `boolean`.
        unit: String,
    }
}

model_object! {
    /// One saved calculation result (D308). Its evidence lists every record
    /// and revision the calculation read.
    pub struct CalculationResultData {
        /// Who saved the result, when, and whether it is in effect. Its evidence
        /// lists every record and revision the calculation read, at least one.
        authorship: AuthoredRecordMetadata,
        /// The calculation's name, such as `critical-power`.
        calculation: String,
        /// The operation name of the method that ran, such as
        /// `critical_power_hyperbolic`.
        method: String,
        /// The SHA-256 of the calculation file that ran, as 64 lowercase hexadecimal
        /// characters.
        method_file_sha256?: String = super::common::sha256(),
        /// Every setting the method used, each name once. May be empty.
        parameters: Vec<CalculationParameter>,
        /// The start of the period the calculation covered, a calendar day,
        /// `YYYY-MM-DD`.
        period_start?: String = calendar_date(),
        /// The end of the period the calculation covered, `YYYY-MM-DD`. Not before
        /// `period_start`.
        period_end?: String = calendar_date(),
        /// The values the calculation produced, at least one.
        results: Vec<CalculationValue>,
        /// Free text about the result.
        note?: String,
    }
    refine(refine_calculation_result)
}

fn refine_calculation_result(value: &Value, issues: &mut Vec<Issue>) {
    if value.get("results").and_then(Value::as_array).is_some_and(Vec::is_empty) {
        custom(issues, &["results"], "A calculation result holds at least one value");
    }
    if value.pointer("/authorship/evidence").and_then(Value::as_array).is_some_and(Vec::is_empty) {
        custom(issues, &["authorship", "evidence"], "A calculation result lists every record and revision it read");
    }
    if let (Some(start), Some(end)) =
        (value.get("period_start").and_then(Value::as_str), value.get("period_end").and_then(Value::as_str))
    {
        if end < start {
            custom(issues, &["period_end"], "A period cannot end before it starts");
        }
    }
    if let Some(parameters) = value.get("parameters").and_then(Value::as_array) {
        let mut seen = std::collections::HashSet::new();
        for name in parameters.iter().filter_map(|parameter| parameter.get("name").and_then(Value::as_str)) {
            if !seen.insert(name) {
                custom(issues, &["parameters"], format!("The parameter {name} is listed twice"));
            }
        }
    }
}

// ---- References from inside a record's data -------------------------------

model_enum! {
    /// Why a record names another record from inside its data. Each is a row
    /// of `record_links`, which erasure follows (D107).
    pub enum RecordLinkRole {
        /// A version an approval approves (D293).
        /// Stored as `approval_subject`.
        ApprovalSubject = "approval_subject",
        /// A workout or benchmark result of an event (D299).
        /// Stored as `event_result`.
        EventResult = "event_result",
        /// The one intensity reference a target is pinned to (D300).
        /// Stored as `target_reference`.
        TargetReference = "target_reference",
        /// The threshold an `after` value counts work above (D296).
        /// Stored as `after_threshold`.
        AfterThreshold = "after_threshold",
    }
}

/// One reference from inside a record's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordLink {
    /// Why the record names the other record.
    pub role: RecordLinkRole,
    /// The record ID of the record named.
    pub record_id: String,
    /// The exact revision, or none when the reference names only the record.
    pub revision: Option<u64>,
}

impl RecordLink {
    fn exact(role: RecordLinkRole, reference: &EvidenceReference) -> RecordLink {
        RecordLink { role, record_id: reference.record_id.clone(), revision: Some(reference.revision) }
    }
}

fn after_links(after: Option<&After>, links: &mut Vec<RecordLink>) {
    if let Some(reference) = after.and_then(|after| after.threshold_reference.as_ref()) {
        links.push(RecordLink::exact(RecordLinkRole::AfterThreshold, reference));
    }
}

impl IntensityReferenceData {
    /// The records this value names from inside its data: the threshold in
    /// `after`, when there is one.
    pub fn record_links(&self) -> Vec<RecordLink> {
        let mut links = Vec::new();
        after_links(self.after.as_ref(), &mut links);
        links
    }
}

impl EventData {
    /// The records this event names from inside its data: the threshold in each
    /// key effort's `after`, and each record in `result_record_ids`.
    pub fn record_links(&self) -> Vec<RecordLink> {
        let mut links = Vec::new();
        for effort in self.key_efforts.iter().flatten() {
            after_links(effort.after.as_ref(), &mut links);
        }
        for id in self.result_record_ids.iter().flatten() {
            links.push(RecordLink { role: RecordLinkRole::EventResult, record_id: id.clone(), revision: None });
        }
        links
    }
}

impl ApprovalData {
    /// The record versions this approval names: one link for each subject.
    pub fn record_links(&self) -> Vec<RecordLink> {
        self.subjects.iter().map(|subject| RecordLink::exact(RecordLinkRole::ApprovalSubject, subject)).collect()
    }
}

// ---- Planned blocks: groups, roles, and targets (spec section 4.5, D300) --

model_enum! {
    /// How a group of blocks runs.
    pub enum GroupFormat {
        /// A set number of rounds.
        /// Stored as `rounds`.
        Rounds = "rounds",
        /// As many rounds as possible in `time_cap_s`.
        /// Stored as `amrap`.
        Amrap = "amrap",
        /// A new round starts every `round_interval_s`.
        /// Stored as `emom`.
        Emom = "emom",
        /// The work done as fast as possible, with an optional `time_cap_s`.
        /// Stored as `for_time`.
        ForTime = "for_time",
    }
}

model_enum! {
    /// What a planned block is for in its session.
    pub enum BlockRole {
        /// Stored as `warm_up`.
        WarmUp = "warm_up",
        /// Stored as `work`.
        Work = "work",
        /// Stored as `recovery`.
        Recovery = "recovery",
        /// Stored as `rest`.
        Rest = "rest",
        /// Stored as `cool_down`.
        CoolDown = "cool_down",
    }
}

model_enum! {
    /// What ends a block.
    pub enum EndsBy {
        /// Stored as `time`.
        Time = "time",
        /// Stored as `distance`.
        Distance = "distance",
        /// Stored as `reps`.
        Reps = "reps",
        /// Stored as `energy`.
        Energy = "energy",
        /// Stored as `open`.
        Open = "open",
    }
}

model_enum! {
    /// What a planned target measures. Each has its own unit, and most may also be
    /// a percent of an intensity reference.
    pub enum TargetQuantity {
        /// Power, in `W` or as a percent of a power intensity reference.
        /// Stored as `power`.
        Power = "power",
        /// Heart rate, in `bpm` or as a percent of a heart rate intensity reference.
        /// Stored as `heart_rate`.
        HeartRate = "heart_rate",
        /// Speed, in `m/s` or as a percent of a speed intensity reference.
        /// Stored as `speed`.
        Speed = "speed",
        /// Cadence, in `rpm`, `steps/min`, or `strokes/min`. Never a percent.
        /// Stored as `cadence`.
        Cadence = "cadence",
        /// A load, always as a percent of `one_rep_max`. A fixed load goes in
        /// `planned_weight_kg`.
        /// Stored as `load`.
        Load = "load",
        /// An effort rating. Its unit is the name of the rating scale, such as
        /// `rpe_1_10`.
        /// Stored as `effort`.
        Effort = "effort",
        /// How much of the work capacity above threshold power to use, in `kJ` or as
        /// a percent of `work_capacity_above_threshold`. Needs `method`.
        /// Stored as `work_capacity_used`.
        WorkCapacityUsed = "work_capacity_used",
    }
}

impl TargetQuantity {
    /// The intensity reference quantities a percent target of this quantity
    /// may be relative to.
    pub fn relative_quantities(self) -> &'static [IntensityQuantity] {
        use IntensityQuantity::*;
        match self {
            TargetQuantity::Power => &[ThresholdPower, AerobicThresholdPower, PeakPower],
            TargetQuantity::HeartRate => &[ThresholdHeartRate, MaximumHeartRate, AerobicThresholdHeartRate],
            TargetQuantity::Speed => &[ThresholdSpeed, AerobicThresholdSpeed],
            TargetQuantity::Load => &[OneRepMax],
            TargetQuantity::WorkCapacityUsed => &[WorkCapacityAboveThreshold],
            TargetQuantity::Cadence | TargetQuantity::Effort => &[],
        }
    }

    /// The fixed units of a target that is not a percent.
    pub fn fixed_units(self) -> &'static [&'static str] {
        match self {
            TargetQuantity::Power => &["W"],
            TargetQuantity::HeartRate => &["bpm"],
            TargetQuantity::Speed => &["m/s"],
            TargetQuantity::Cadence => &CADENCE_UNITS,
            TargetQuantity::WorkCapacityUsed => &["kJ"],
            // A load target is always a percent of one_rep_max (D300); a fixed
            // load stays in planned_weight_kg.
            TargetQuantity::Load => &[],
            // An effort is a rating on a named scale, such as rpe_1_10.
            TargetQuantity::Effort => &[],
        }
    }
}

/// Cadence units by sport (D304): rpm for cycling, steps per minute for
/// running and walking, strokes per minute for rowing, swimming, and ski erg.
pub const CADENCE_UNITS: [&str; 3] = ["rpm", "steps/min", "strokes/min"];

model_object! {
    /// A range a block asks for: fixed, or a percent of an intensity reference
    /// (D300). One value is written as the same number twice.
    pub struct PlannedTarget {
        /// What the target measures.
        quantity: TargetQuantity,
        /// The low end of the range, in `unit`. Zero or more.
        low: f64,
        /// The high end of the range, in `unit`. Not below `low`. One value is the
        /// same number in `low` and `high`.
        high: f64,
        /// The unit of `low` and `high`: the quantity's own unit, or `%` for a
        /// percent of an intensity reference.
        unit: String,
        /// For a `%` target: the intensity reference quantity it is a percent of,
        /// such as `threshold_power`. Required with `%` and used only with it.
        relative_to?: IntensityQuantity,
        /// For a `%` target: one exact intensity reference version to use, as a
        /// record ID and revision. When absent, the target uses the value in effect
        /// on the session date, as known when the session started.
        relative_to_record?: EvidenceReference,
        /// The name of the method that works out the target. Required for
        /// `work_capacity_used`.
        method?: String,
    }
    refine(refine_target)
}

fn refine_target(value: &Value, issues: &mut Vec<Issue>) {
    let number = |key: &str| value.get(key).and_then(Value::as_f64);
    if let (Some(low), Some(high)) = (number("low"), number("high")) {
        if low > high {
            custom(issues, &["high"], "A target's high cannot be below its low");
        }
        if low < 0.0 {
            custom(issues, &["low"], "A target cannot be below zero");
        }
    }
    let Some(quantity) = value.get("quantity").and_then(Value::as_str).and_then(TargetQuantity::parse) else { return };
    let unit = value.get("unit").and_then(Value::as_str).unwrap_or_default();
    let relative_to = value.get("relative_to").and_then(Value::as_str);
    if unit == "%" {
        match relative_to.and_then(IntensityQuantity::parse) {
            None => {
                custom(issues, &["relative_to"], "A percent target names the intensity reference it is a percent of")
            }
            Some(reference) if !quantity.relative_quantities().contains(&reference) => custom(
                issues,
                &["relative_to"],
                format!("A {} target cannot be a percent of {}", quantity.as_str(), reference.as_str()),
            ),
            Some(_) => {}
        }
    } else {
        if relative_to.is_some() || value.get("relative_to_record").is_some() {
            custom(issues, &["unit"], "A target relative to an intensity reference is written in %");
        }
        match quantity {
            TargetQuantity::Load => custom(
                issues,
                &["unit"],
                "A load target is a percent of one_rep_max; a fixed load is planned_weight_kg",
            ),
            TargetQuantity::Effort => {}
            _ if !quantity.fixed_units().contains(&unit) => custom(
                issues,
                &["unit"],
                format!("A {} target is written in {} or %", quantity.as_str(), quantity.fixed_units().join(", ")),
            ),
            _ => {}
        }
    }
    if quantity == TargetQuantity::WorkCapacityUsed && value.get("method").is_none() {
        custom(issues, &["method"], "A work_capacity_used target names the method that works it out");
    }
}

/// One planned block's fields, at each level (D300). The leaf level has no
/// `blocks`, so groups nest at most two levels deep.
macro_rules! planned_block {
    ($(#[$meta:meta])* $name:ident, $refine:path, [$($children:tt)*]) => {
        model_object! {
            $(#[$meta])*
            pub struct $name {
                /// The kind of block, as free text, such as `warm_up`, `strength`, or
                /// `skill`.
                block_type: String,
                /// The block's short name.
                title: String,
                /// What to do in the block, as free text.
                instructions?: String,
                /// The planned length of the block, in seconds. More than 0.
                planned_duration_s?: f64 = super::schema::positive(),
                /// The planned distance, in metres. More than 0.
                planned_distance_m?: f64 = super::schema::positive(),
                /// The planned number of repetitions. More than 0.
                planned_reps?: u64 = super::schema::positive_int(),
                /// The planned fixed load, in kilograms. More than 0.
                planned_weight_kg?: f64 = super::schema::positive(),
                $($children)*
                /// How the group of child `blocks` runs. Required with `blocks` and
                /// used only with them.
                group_format?: GroupFormat,
                /// The number of rounds. Required for `rounds`. Allowed for `emom` and
                /// `for_time`. Not allowed for `amrap`.
                round_count?: u64 = super::schema::positive_int(),
                /// The time limit, in seconds. Required for `amrap`. Allowed for
                /// `for_time`. More than 0.
                time_cap_s?: f64 = super::schema::positive(),
                /// The time from the start of one round to the start of the next, in
                /// seconds. Required for `emom` and used only with it.
                round_interval_s?: f64 = super::schema::positive(),
                /// What the block is for in the session, such as warm-up or work.
                block_role?: BlockRole,
                /// The movement, in the same words as strength sets, such as
                /// `back squat`.
                movement?: String,
                /// What the body does in this block. A target relative to a threshold
                /// needs a sport here, on a parent block, or on the session.
                sport?: Sport,
                /// The machine used in this block. Required wherever `sport` is present.
                machine?: Machine,
                /// Who made the machine and which model it is. Needs `machine`.
                machine_details?: MachineDetails,
                /// The planned repetitions for each round, each more than 0. With
                /// `round_count`, it lists one number for each round.
                reps_by_round?: Vec<u64> = reps_by_round(),
                /// The planned energy, in kilocalories, such as a calorie amount on a
                /// rowing machine. More than 0.
                planned_energy_kcal?: f64 = super::schema::positive(),
                /// What ends the block: time, distance, reps, energy, or `open`.
                ends_by?: EndsBy,
                /// The ranges the block asks for. At least one when present.
                targets?: Vec<PlannedTarget>,
                /// How much of the session is already done when this block starts.
                after?: After,
            }
            refine($refine)
        }
    };
}

fn reps_by_round() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> =
        LazyLock::new(|| Schema::new(super::schema::Kind::Array(super::schema::positive_int())));
    &SCHEMA
}

fn refine_block(value: &Value, issues: &mut Vec<Issue>) {
    sport_needs_machine(value, &[], issues);
    let has = |key: &str| value.get(key).is_some();
    let children = value.get("blocks").and_then(Value::as_array).map_or(0, Vec::len);
    let format = value.get("group_format").and_then(Value::as_str).and_then(GroupFormat::parse);
    if has("blocks") && children == 0 {
        custom(issues, &["blocks"], "A group holds at least one block");
    }
    if children > 0 && format.is_none() {
        custom(issues, &["group_format"], "A group of blocks says how it runs: rounds, amrap, emom, or for_time");
    }
    if format.is_some() && children == 0 {
        custom(issues, &["blocks"], "group_format needs the blocks it runs");
    }
    for key in ["round_count", "time_cap_s", "round_interval_s"] {
        if has(key) && format.is_none() {
            custom(issues, &[key], format!("{key} is used only with group_format"));
        }
    }
    match format {
        Some(GroupFormat::Rounds) if !has("round_count") => {
            custom(issues, &["round_count"], "A rounds group needs round_count");
        }
        Some(GroupFormat::Amrap) if !has("time_cap_s") => {
            custom(issues, &["time_cap_s"], "An amrap group needs time_cap_s");
        }
        Some(GroupFormat::Amrap) if has("round_count") => {
            custom(issues, &["round_count"], "An amrap group counts rounds as its result, not as its plan");
        }
        Some(GroupFormat::Emom) if !has("round_interval_s") => {
            custom(issues, &["round_interval_s"], "An emom group needs round_interval_s");
        }
        Some(format) if format != GroupFormat::Emom && has("round_interval_s") => {
            custom(issues, &["round_interval_s"], "round_interval_s is used only with emom");
        }
        _ => {}
    }
    if let (Some(rounds), Some(Value::Array(reps))) =
        (value.get("round_count").and_then(Value::as_u64), value.get("reps_by_round"))
    {
        if reps.len() as u64 != rounds {
            custom(issues, &["reps_by_round"], "reps_by_round lists one number for each round");
        }
    }
    if value.get("targets").and_then(Value::as_array).is_some_and(Vec::is_empty) {
        custom(issues, &["targets"], "targets, when present, holds at least one target");
    }
}

planned_block!(
    /// A block inside a group inside a group: the deepest level (D300).
    PlannedLeafBlock,
    refine_block,
    []
);

planned_block!(
    /// A block inside a group (D300).
    PlannedChildBlock,
    refine_block,
    [
        /// The child blocks, run as a group as `group_format` says. At least one
        /// when present.
        blocks?: Vec<PlannedLeafBlock>,
    ]
);

/// Add to `links` every record a block and its children name from inside their
/// data: the threshold in each `after`, and the intensity reference each target
/// pins with `relative_to_record`.
pub fn block_target_links(block: &Value, links: &mut Vec<RecordLink>) {
    if let Some(after) = block.get("after") {
        if let Some(reference) = after.get("threshold_reference") {
            push_reference_link(RecordLinkRole::AfterThreshold, reference, links);
        }
    }
    for target in block.get("targets").and_then(Value::as_array).into_iter().flatten() {
        if let Some(reference) = target.get("relative_to_record") {
            push_reference_link(RecordLinkRole::TargetReference, reference, links);
        }
    }
    for child in block.get("blocks").and_then(Value::as_array).into_iter().flatten() {
        block_target_links(child, links);
    }
}

fn push_reference_link(role: RecordLinkRole, reference: &Value, links: &mut Vec<RecordLink>) {
    if let (Some(record_id), Some(revision)) =
        (reference.get("record_id").and_then(Value::as_str), reference.get("revision").and_then(Value::as_u64))
    {
        links.push(RecordLink { role, record_id: record_id.to_string(), revision: Some(revision) });
    }
}

/// A target relative to a threshold needs a sport and machine from its block,
/// a parent block, or the session (D300). Issues are added under `path`.
pub fn threshold_targets_need_sport(block: &Value, inherited: bool, path: &mut Vec<String>, issues: &mut Vec<Issue>) {
    let has_sport = inherited || block.get("sport").is_some();
    for (index, target) in block.get("targets").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let relative = target.get("relative_to").and_then(Value::as_str).and_then(IntensityQuantity::parse);
        if relative.is_some_and(IntensityQuantity::needs_sport) && !has_sport {
            let mut full: Vec<&str> = path.iter().map(String::as_str).collect();
            let index = index.to_string();
            full.extend(["targets", index.as_str(), "relative_to"]);
            custom(
                issues,
                &full,
                "A target relative to a threshold needs a sport and machine on its block, a parent block, or the session",
            );
        }
    }
    for (index, child) in block.get("blocks").and_then(Value::as_array).into_iter().flatten().enumerate() {
        path.push("blocks".into());
        path.push(index.to_string());
        threshold_targets_need_sport(child, has_sport, path, issues);
        path.pop();
        path.pop();
    }
}

// ---- Athlete preferences (spec section 4.10, D297) ------------------------

model_enum! {
    /// How many follow-up questions to ask (D298).
    pub enum FollowUpQuestions {
        /// Ask every question.
        /// Stored as `ask_all`.
        AskAll = "ask_all",
        /// Ask only the questions that change which records are saved.
        /// Stored as `ask_required_only`.
        AskRequiredOnly = "ask_required_only",
        /// Ask nothing. An agent may answer a question marked assumable from
        /// context, and the value is labelled as assumed. Other fields stay empty.
        /// Stored as `ask_none`.
        AskNone = "ask_none",
    }
}

model_object! {
    /// The machine the athlete uses for a sport unless they say otherwise.
    pub struct MachineDefault {
        /// The sport this default is for.
        sport: Sport,
        /// The machine the athlete uses for that sport unless they say otherwise.
        machine: Machine,
        /// Who made the machine and which model it is.
        machine_details?: MachineDetails,
    }
}

model_object! {
    /// The athlete's own statements about how they train and want to be
    /// asked (D297). An agent saves them only after the athlete confirms.
    pub struct AthletePreferences {
        /// The athlete's main sports, each listed once.
        main_sports?: Vec<Sport>,
        /// The usual machine for each sport, with each sport listed once.
        machine_defaults?: Vec<MachineDefault>,
        /// How many follow-up questions to ask. When absent, every question is
        /// asked.
        follow_up_questions?: FollowUpQuestions,
        /// How the athlete wants to be spoken to, as free text.
        communication?: String,
    }
    refine(refine_preferences)
}

fn refine_preferences(value: &Value, issues: &mut Vec<Issue>) {
    let Value::Object(fields) = value else { return };
    if fields.is_empty() {
        custom(issues, &[], "preferences needs at least one preference");
    }
    let mut seen = std::collections::HashSet::new();
    for default in value.get("machine_defaults").and_then(Value::as_array).into_iter().flatten() {
        if let Some(sport) = default.get("sport").and_then(Value::as_str) {
            if !seen.insert(sport) {
                custom(issues, &["machine_defaults"], format!("machine_defaults names {sport} twice"));
            }
        }
    }
    let mut sports = std::collections::HashSet::new();
    for sport in value.get("main_sports").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if !sports.insert(sport) {
            custom(issues, &["main_sports"], format!("main_sports names {sport} twice"));
        }
    }
}

// ---- Equipment, training schedule, and nutrition needs (3.3.0, D370) ------

model_enum! {
    /// Where the athlete can use a piece of equipment. A closed list, so no
    /// address or gym name is stored (D370).
    pub enum EquipmentPlace {
        /// At home.
        /// Stored as `home`.
        Home = "home",
        /// At a gym.
        /// Stored as `gym`.
        Gym = "gym",
        /// At work.
        /// Stored as `work`.
        Work = "work",
        /// Outdoors, such as in a park.
        /// Stored as `outdoors`.
        Outdoors = "outdoors",
    }
}

model_object! {
    /// One piece of equipment the athlete has or can use (D370).
    pub struct EquipmentItem {
        /// What it is, in the athlete's words, such as `dumbbells`.
        name: String,
        /// More about it, such as `pairs from 5 to 25 kg`.
        detail?: String,
        /// Where the athlete can use it.
        place?: EquipmentPlace,
    }
}

model_enum! {
    /// A day of the week.
    pub enum Weekday {
        /// Stored as `monday`.
        Monday = "monday",
        /// Stored as `tuesday`.
        Tuesday = "tuesday",
        /// Stored as `wednesday`.
        Wednesday = "wednesday",
        /// Stored as `thursday`.
        Thursday = "thursday",
        /// Stored as `friday`.
        Friday = "friday",
        /// Stored as `saturday`.
        Saturday = "saturday",
        /// Stored as `sunday`.
        Sunday = "sunday",
    }
}

fn days_per_week() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| super::schema::integer().check(min(1.0)).check(max(7.0)));
    &SCHEMA
}

model_object! {
    /// When the athlete can train, in their own words (D370).
    pub struct TrainingSchedule {
        /// How many days a week the athlete can train, from 1 to 7.
        days_per_week?: u32 = days_per_week(),
        /// How long one training session can last, in seconds. More than 0.
        session_duration_s?: f64 = super::schema::positive(),
        /// The days the athlete prefers to train, each listed once.
        preferred_days?: Vec<Weekday>,
        /// Anything else about when the athlete can train, as free text.
        note?: String,
    }
    refine(refine_training_schedule)
}

fn refine_training_schedule(value: &Value, issues: &mut Vec<Issue>) {
    let Value::Object(fields) = value else { return };
    if fields.is_empty() {
        custom(
            issues,
            &[],
            "training_schedule needs at least one of days_per_week, session_duration_s, preferred_days, or note",
        );
    }
    once_each(value, "preferred_days", issues);
}

model_object! {
    /// What the athlete eats, and the foods they must or want to avoid, in
    /// their own words (D370). A food allergy or intolerance is health
    /// information and is shared only as `clinical_records` (D372).
    pub struct NutritionNeeds {
        /// The diets the athlete follows, from an open list, such as
        /// `vegetarian`, `vegan`, or `pescatarian`. Each listed once.
        diets?: Vec<String>,
        /// Foods the athlete is allergic to, such as `peanuts`. Each listed once.
        food_allergies?: Vec<String>,
        /// Foods the athlete does not tolerate, such as `lactose`. Each listed once.
        food_intolerances?: Vec<String>,
        /// Foods the athlete avoids for any reason, such as `mushrooms`. Each
        /// listed once.
        foods_avoided?: Vec<String>,
    }
    refine(refine_nutrition_needs)
}

fn refine_nutrition_needs(value: &Value, issues: &mut Vec<Issue>) {
    let Value::Object(fields) = value else { return };
    if fields.is_empty() {
        custom(
            issues,
            &[],
            "nutrition needs at least one of diets, food_allergies, food_intolerances, or foods_avoided",
        );
    }
    for field in ["diets", "food_allergies", "food_intolerances", "foods_avoided"] {
        once_each(value, field, issues);
    }
}

/// A list at `field` holds at least one item, and each item once.
fn once_each(value: &Value, field: &str, issues: &mut Vec<Issue>) {
    let Some(items) = value.get(field).and_then(Value::as_array) else { return };
    if items.is_empty() {
        custom(issues, &[field], format!("{field} needs at least one item when present"));
    }
    let mut seen = std::collections::HashSet::new();
    for item in items.iter().filter_map(Value::as_str) {
        if !seen.insert(item) {
            custom(issues, &[field], format!("{field} names {item} twice"));
        }
    }
}

/// Check the athlete profile's equipment list: at least one item when
/// present, and each name and place together once.
pub fn refine_equipment(value: &Value, issues: &mut Vec<Issue>) {
    let Some(items) = value.get("equipment").and_then(Value::as_array) else { return };
    if items.is_empty() {
        custom(issues, &["equipment"], "equipment needs at least one item when present");
    }
    let mut seen = std::collections::HashSet::new();
    for item in items {
        let name = item.get("name").and_then(Value::as_str);
        let place = item.get("place").and_then(Value::as_str);
        if let Some(name) = name {
            if !seen.insert((name, place)) {
                let at = place.map_or(String::new(), |place| format!(" at {place}"));
                custom(issues, &["equipment"], format!("equipment names {name}{at} twice"));
            }
        }
    }
}

// ---- nutrition_target (3.3.0, D371) ----------------------------------------

model_object! {
    /// One amount of a nutrient the athlete aims to eat or drink each day,
    /// from a date (D371). The athlete or a coach sets it.
    pub struct NutritionTargetData {
        /// Who set the target, when, and whether it is in effect. The author is
        /// the athlete or a coach. Its evidence lists any records the target
        /// was based on.
        authorship: AuthoredRecordMetadata,
        /// The nutrient, in the words nutrition entries use, such as `energy`
        /// or `protein`.
        nutrient_name: String,
        /// The amount to aim for each day, in `unit`. More than 0.
        amount: f64 = super::schema::positive(),
        /// The unit of `amount`, such as `kcal` or `g`.
        unit: String,
        /// The day the target takes effect, a calendar day, `YYYY-MM-DD`.
        effective_date: String = calendar_date(),
        /// The author's comment, such as why the target changed.
        note?: String,
    }
    refine(refine_nutrition_target)
}

fn refine_nutrition_target(value: &Value, issues: &mut Vec<Issue>) {
    match value.pointer("/authorship/author/author_type").and_then(Value::as_str) {
        Some("athlete") | Some("coach") | None => {}
        Some(other) => {
            let article = if other.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
            custom(
                issues,
                &["authorship", "author"],
                format!("A nutrition target is set by the athlete or a coach, not by {article} {other}"),
            )
        }
    }
}

// ---- Original file fingerprint (spec section 4.6, D307) -------------------

model_enum! {
    /// The format of a workout's original file.
    pub enum OriginalFileFormat {
        /// A FIT activity file (`.fit`).
        /// Stored as `fit`.
        Fit = "fit",
        /// A GPX file (`.gpx`).
        /// Stored as `gpx`.
        Gpx = "gpx",
        /// A TCX file (`.tcx`).
        /// Stored as `tcx`.
        Tcx = "tcx",
        /// An Apple Health export.
        /// Stored as `apple_health_export`.
        AppleHealthExport = "apple_health_export",
        /// Any other format.
        /// Stored as `other`.
        Other = "other",
    }
}

model_enum! {
    /// Whether the file holds this workout or a whole account export.
    pub enum OriginalFileScope {
        /// A file that holds this workout, such as one FIT file.
        /// Stored as `workout`.
        Workout = "workout",
        /// A whole account export that holds this workout among other data.
        /// Stored as `account_export`.
        AccountExport = "account_export",
    }
}

model_object! {
    /// The fingerprint of the smallest file that holds the workout. The file
    /// itself is not kept (D153, D307).
    pub struct OriginalFile {
        /// The SHA-256 of the file's bytes, as 64 lowercase hexadecimal characters.
        sha256: String = super::common::sha256(),
        /// The file's format.
        format: OriginalFileFormat,
        /// The file's size, in bytes. More than 0.
        byte_count: u64 = super::schema::positive_int(),
        /// The file's name.
        file_name?: String,
        /// The file's path inside a zip archive. Absent when the file was not in
        /// a zip archive.
        entry?: String,
        /// Whether the file holds this workout or a whole account export.
        scope: OriginalFileScope,
    }
}

// ---- Injury and illness reports (spec section 4.9, D310) ------------------

model_enum! {
    /// Which side of the body an injury is on. Used only on an injury report.
    pub enum Side {
        /// Stored as `left`.
        Left = "left",
        /// Stored as `right`.
        Right = "right",
        /// Stored as `both`.
        Both = "both",
    }
}

model_enum! {
    /// How an injury or illness started.
    pub enum Onset {
        /// Stored as `sudden`.
        Sudden = "sudden",
        /// Stored as `gradual`.
        Gradual = "gradual",
    }
}

model_enum! {
    /// Whether an injury or illness is new, ongoing, or resolved.
    pub enum ProblemStatus {
        /// The first report of this problem.
        /// Stored as `new`.
        New = "new",
        /// A later report of a problem already reported. `first_report_id` names
        /// the first report.
        /// Stored as `ongoing`.
        Ongoing = "ongoing",
        /// Stored as `resolved`.
        Resolved = "resolved",
    }
}

model_enum! {
    /// How much the athlete trained over the past 7 days, with the problem an injury
    /// or illness report describes, as the athlete answered (D336).
    pub enum TrainingImpact {
        /// The athlete trained fully, as planned.
        /// Stored as `full`.
        Full = "full",
        /// The athlete trained, but less than planned.
        /// Stored as `reduced`.
        Reduced = "reduced",
        /// The athlete did not train at all.
        /// Stored as `none`.
        None = "none",
    }
}

/// The athlete report fields that only an injury or illness report has.
pub const PROBLEM_REPORT_FIELDS: [&str; 6] =
    ["side", "onset", "onset_date", "problem_status", "training_impact", "first_report_id"];

// ---- Device totals (spec section 4.6, D304) -------------------------------

/// The standard summary names for device totals on workouts and laps, with
/// their units (D304). Cadence uses its sport's unit.
pub const DEVICE_TOTAL_UNITS: [(&str, &[&str]); 7] = [
    ("average_power", &["W"]),
    ("max_power", &["W"]),
    ("work", &["kJ"]),
    ("average_cadence", &CADENCE_UNITS),
    ("max_cadence", &CADENCE_UNITS),
    ("average_speed", &["m/s"]),
    ("max_speed", &["m/s"]),
];

/// The cadence unit for a sport (D304).
pub fn cadence_unit(sport: Sport) -> Option<&'static str> {
    match sport {
        Sport::Cycling => Some("rpm"),
        Sport::Running | Sport::Walking => Some("steps/min"),
        Sport::Rowing | Sport::Swimming | Sport::CrossCountrySkiing => Some("strokes/min"),
        _ => None,
    }
}

/// Check the unit of every device total in a summary list at `path`.
pub fn device_total_units(summaries: &Value, sport: Option<Sport>, path: &[&str], issues: &mut Vec<Issue>) {
    for (index, summary) in summaries.as_array().into_iter().flatten().enumerate() {
        let Some(name) = summary.get("summary_type").and_then(Value::as_str) else { continue };
        let Some((_, units)) = DEVICE_TOTAL_UNITS.iter().find(|(standard, _)| *standard == name) else { continue };
        let unit = summary.get("standard_unit").and_then(Value::as_str).unwrap_or_default();
        let index = index.to_string();
        let mut full: Vec<&str> = path.to_vec();
        full.extend([index.as_str(), "standard_unit"]);
        if !units.contains(&unit) {
            custom(issues, &full, format!("{name} is written in {}", units.join(" or ")));
        } else if name.ends_with("_cadence") {
            if let Some(expected) = sport.and_then(cadence_unit) {
                if unit != expected {
                    custom(
                        issues,
                        &full,
                        format!("{name} for {} is written in {expected}", sport.map_or("", Sport::as_str)),
                    );
                }
            }
        }
    }
}

planned_block!(
    /// A block of a planned session. It may hold a group of child blocks (D300).
    PlannedSessionBlock,
    refine_block,
    [
        /// The child blocks, run as a group as `group_format` says. At least one
        /// when present.
        blocks?: Vec<PlannedChildBlock>,
    ]
);
