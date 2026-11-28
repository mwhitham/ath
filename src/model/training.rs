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
        Running = "running",
        Walking = "walking",
        Cycling = "cycling",
        Swimming = "swimming",
        Rowing = "rowing",
        CrossCountrySkiing = "cross_country_skiing",
        Strength = "strength",
        FunctionalFitness = "functional_fitness",
        Other = "other",
    }
}

model_enum! {
    /// The machine that produced the numbers (D295). `none` means no machine.
    /// `unknown` means the source did not say; it never matches a threshold
    /// automatically.
    pub enum Machine {
        None = "none",
        Treadmill = "treadmill",
        StationaryBike = "stationary_bike",
        AirBike = "air_bike",
        RowingMachine = "rowing_machine",
        SkiErg = "ski_erg",
        Other = "other",
        Unknown = "unknown",
    }
}

model_object! {
    /// Who made a machine and which model it is, as the source or the athlete
    /// supplied them.
    pub struct MachineDetails {
        manufacturer?: String,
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
    pub struct Environment {
        altitude_m?: f64,
        temperature_c?: f64,
        humidity_pct?: f64 = percent(),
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
        time_s?: f64 = nonnegative(),
        distance_m?: f64 = nonnegative(),
        work_kj?: f64 = nonnegative(),
        work_above_threshold_kj?: f64 = nonnegative(),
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

/// Check that `machine` is present wherever `sport` is (D295). `path` is the
/// path of the object that holds them.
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
        ThresholdPower = "threshold_power",
        ThresholdHeartRate = "threshold_heart_rate",
        ThresholdSpeed = "threshold_speed",
        MaximumHeartRate = "maximum_heart_rate",
        OneRepMax = "one_rep_max",
        WorkCapacityAboveThreshold = "work_capacity_above_threshold",
        PeakPower = "peak_power",
        TimeToExhaustion = "time_to_exhaustion",
        AerobicThresholdHeartRate = "aerobic_threshold_heart_rate",
        AerobicThresholdPower = "aerobic_threshold_power",
        AerobicThresholdSpeed = "aerobic_threshold_speed",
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
        Test = "test",
        /// A formula or a fitted model, named by `method`.
        Model = "model",
        /// A setting a device holds, such as the threshold a watch uses for zones.
        Device = "device",
        /// A person set it on purpose.
        Set = "set",
        /// Taken from the athlete's own ordinary recordings. Needs evidence.
        Recorded = "recorded",
    }
}

model_object! {
    /// One dated value that training intensity is set against (D294).
    pub struct IntensityReferenceData {
        authorship: AuthoredRecordMetadata,
        quantity: IntensityQuantity,
        value: f64 = super::schema::positive(),
        unit: String,
        sport?: Sport,
        machine?: Machine,
        machine_details?: MachineDetails,
        movement?: String,
        effective_date: String = calendar_date(),
        basis: IntensityBasis,
        method: String,
        environment?: Environment,
        after?: After,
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
        Planned = "planned",
        Completed = "completed",
        Skipped = "skipped",
        DidNotFinish = "did_not_finish",
        Cancelled = "cancelled",
    }
}

model_enum! {
    pub enum EventPriority {
        A = "A",
        B = "B",
        C = "C",
    }
}

model_object! {
    /// One piece of an event. Its label matches the result's segment label.
    pub struct EventSegment {
        label: String,
        sport: Sport,
        machine: Machine,
        machine_details?: MachineDetails,
        distance_m?: f64 = super::schema::positive(),
        expected_duration_s?: f64 = super::schema::positive(),
    }
}

model_object! {
    /// A part of the event that matters, and how far into it it comes.
    pub struct KeyEffort {
        description: String,
        after?: After,
        expected_duration_s?: f64 = super::schema::positive(),
    }
}

model_object! {
    /// A race or competition (D299).
    pub struct EventData {
        authorship: AuthoredRecordMetadata,
        title: String,
        completion_status: EventCompletionStatus,
        start_date: String = calendar_date(),
        end_date?: String = calendar_date(),
        start_at?: String = utc_timestamp(),
        priority?: EventPriority,
        event_type?: String,
        segments: Vec<EventSegment>,
        expected_environment?: Environment,
        key_efforts?: Vec<KeyEffort>,
        description?: String,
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
        authorship: AuthoredRecordMetadata,
        subjects: Vec<EvidenceReference>,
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
        name: String,
        value: Value = super::schema::json_value(),
    }
}

model_object! {
    /// One value a calculation produced.
    pub struct CalculationValue {
        name: String,
        value: f64,
        unit: String,
    }
}

model_object! {
    /// One saved calculation result (D308). Its evidence lists every record
    /// and revision the calculation read.
    pub struct CalculationResultData {
        authorship: AuthoredRecordMetadata,
        calculation: String,
        method: String,
        method_file_sha256?: String = super::common::sha256(),
        parameters: Vec<CalculationParameter>,
        period_start?: String = calendar_date(),
        period_end?: String = calendar_date(),
        results: Vec<CalculationValue>,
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
        ApprovalSubject = "approval_subject",
        /// A workout or benchmark result of an event (D299).
        EventResult = "event_result",
        /// The one intensity reference a target is pinned to (D300).
        TargetReference = "target_reference",
        /// The threshold an `after` value counts work above (D296).
        AfterThreshold = "after_threshold",
    }
}

/// One reference from inside a record's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordLink {
    pub role: RecordLinkRole,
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
    pub fn record_links(&self) -> Vec<RecordLink> {
        let mut links = Vec::new();
        after_links(self.after.as_ref(), &mut links);
        links
    }
}

impl EventData {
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
    pub fn record_links(&self) -> Vec<RecordLink> {
        self.subjects.iter().map(|subject| RecordLink::exact(RecordLinkRole::ApprovalSubject, subject)).collect()
    }
}
