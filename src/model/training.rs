//! Shapes that 3.0.0 adds for training context (spec section 4.1): what the
//! body is doing, the machine that produced the numbers, the surroundings,
//! and how far into a session or event something happens.
//!
//! Each shape has one meaning wherever a record uses it (D291). A record that
//! has `sport` also has `machine` (D295). `environment` describes only the
//! surroundings, and `after` only what was already done (D296).

use std::sync::LazyLock;

use super::common::EvidenceReference;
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
