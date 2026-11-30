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
    #[cfg_attr(feature = "uniffi", uniffi(name = "TrainingEnvironment"))]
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
        value: crate::json::JsonValue = super::schema::json_value(),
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

// ---- Planned blocks: groups, roles, and targets (spec section 4.5, D300) --

model_enum! {
    /// How a group of blocks runs.
    pub enum GroupFormat {
        /// A set number of rounds.
        Rounds = "rounds",
        /// As many rounds as possible in `time_cap_s`.
        Amrap = "amrap",
        /// A new round starts every `round_interval_s`.
        Emom = "emom",
        /// The work done as fast as possible, with an optional `time_cap_s`.
        ForTime = "for_time",
    }
}

model_enum! {
    pub enum BlockRole {
        WarmUp = "warm_up",
        Work = "work",
        Recovery = "recovery",
        Rest = "rest",
        CoolDown = "cool_down",
    }
}

model_enum! {
    /// What ends a block.
    pub enum EndsBy {
        Time = "time",
        Distance = "distance",
        Reps = "reps",
        Energy = "energy",
        Open = "open",
    }
}

model_enum! {
    pub enum TargetQuantity {
        Power = "power",
        HeartRate = "heart_rate",
        Speed = "speed",
        Cadence = "cadence",
        Load = "load",
        Effort = "effort",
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
        quantity: TargetQuantity,
        low: f64,
        high: f64,
        unit: String,
        relative_to?: IntensityQuantity,
        relative_to_record?: EvidenceReference,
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
                block_type: String,
                title: String,
                instructions?: String,
                planned_duration_s?: f64 = super::schema::positive(),
                planned_distance_m?: f64 = super::schema::positive(),
                planned_reps?: u64 = super::schema::positive_int(),
                planned_weight_kg?: f64 = super::schema::positive(),
                $($children)*
                group_format?: GroupFormat,
                round_count?: u64 = super::schema::positive_int(),
                time_cap_s?: f64 = super::schema::positive(),
                round_interval_s?: f64 = super::schema::positive(),
                block_role?: BlockRole,
                movement?: String,
                sport?: Sport,
                machine?: Machine,
                machine_details?: MachineDetails,
                reps_by_round?: Vec<u64> = reps_by_round(),
                planned_energy_kcal?: f64 = super::schema::positive(),
                ends_by?: EndsBy,
                targets?: Vec<PlannedTarget>,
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
    [blocks?: Vec<PlannedLeafBlock>,]
);

/// Every target in a block and its children, with whether a sport and machine
/// apply to it from the block, a parent block, or the session.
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
        AskAll = "ask_all",
        AskRequiredOnly = "ask_required_only",
        AskNone = "ask_none",
    }
}

model_object! {
    /// The machine the athlete uses for a sport unless they say otherwise.
    pub struct MachineDefault {
        sport: Sport,
        machine: Machine,
        machine_details?: MachineDetails,
    }
}

model_object! {
    /// The athlete's own statements about how they train and want to be
    /// asked (D297). An agent saves them only after the athlete confirms.
    pub struct AthletePreferences {
        main_sports?: Vec<Sport>,
        machine_defaults?: Vec<MachineDefault>,
        follow_up_questions?: FollowUpQuestions,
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

// ---- Original file fingerprint (spec section 4.6, D307) -------------------

model_enum! {
    pub enum OriginalFileFormat {
        Fit = "fit",
        Gpx = "gpx",
        Tcx = "tcx",
        AppleHealthExport = "apple_health_export",
        Other = "other",
    }
}

model_enum! {
    /// Whether the file holds this workout or a whole account export.
    pub enum OriginalFileScope {
        Workout = "workout",
        AccountExport = "account_export",
    }
}

model_object! {
    /// The fingerprint of the smallest file that holds the workout. The file
    /// itself is not kept (D153, D307).
    pub struct OriginalFile {
        sha256: String = super::common::sha256(),
        format: OriginalFileFormat,
        byte_count: u64 = super::schema::positive_int(),
        file_name?: String,
        entry?: String,
        scope: OriginalFileScope,
    }
}

// ---- Injury and illness reports (spec section 4.9, D310) ------------------

model_enum! {
    pub enum Side {
        Left = "left",
        Right = "right",
        Both = "both",
    }
}

model_enum! {
    pub enum Onset {
        Sudden = "sudden",
        Gradual = "gradual",
    }
}

model_enum! {
    pub enum ProblemStatus {
        New = "new",
        Ongoing = "ongoing",
        Resolved = "resolved",
    }
}

model_enum! {
    /// How much the problem changed training over the past 7 days.
    pub enum TrainingImpact {
        Full = "full",
        Reduced = "reduced",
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
    [blocks?: Vec<PlannedChildBlock>,]
);
