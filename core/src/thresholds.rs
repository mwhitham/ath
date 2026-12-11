//! Threshold methods and maximum heart-rate estimates (D318–D322).
//!
//! This module is arithmetic only. It reads no database and no file. The
//! caller finds the best efforts, the test readings, or the birth year, checks
//! the parameters with the `check_*` functions, and passes plain numbers in.
//!
//! The arithmetic follows `thresholds-from-rides-study.md` (the main study),
//! `threshold-methods-supplement.md` (the supplement), and
//! `maximum-heart-rate-study.md` in `build-history/v3.0.0/appendix/`. All sums
//! run over efforts in order of increasing duration, and each formula is
//! evaluated in the order written, so every build gives the same bits
//! (supplement 2.2). Only reported values are rounded, to four decimal places.
//! Percentages and labels use the unrounded values.

use chrono::{Days, NaiveDate};
use serde::Serialize;

/// Main study 5.2.
pub const CRITICAL_POWER_LINEAR_WORK_TIME: &str = "critical_power_linear_work_time";
/// Supplement 4.1.
pub const CRITICAL_POWER_LINEAR_INVERSE_TIME: &str = "critical_power_linear_inverse_time";
/// Supplement 4.2.
pub const CRITICAL_POWER_HYPERBOLIC: &str = "critical_power_hyperbolic";
/// Supplement 4.3.
pub const CRITICAL_POWER_THREE_PARAMETER: &str = "critical_power_three_parameter";
/// Main study 5.4.
pub const FRACTION_OF_BEST_20_MINUTE_POWER: &str = "fraction_of_best_20_minute_power";
/// Supplement 5.
pub const FRACTION_OF_BEST_8_MINUTE_POWER: &str = "fraction_of_best_8_minute_power";
/// Supplement 6.2.
pub const THREE_MINUTE_ALL_OUT_CYCLING_TEST: &str = "three_minute_all_out_cycling_test";
/// Supplement 6.3.
pub const THREE_MINUTE_ALL_OUT_ROWING_TEST: &str = "three_minute_all_out_rowing_test";
/// Main study 5.3.
pub const CRITICAL_SPEED_LINEAR_DISTANCE_TIME: &str = "critical_speed_linear_distance_time";
/// Supplement 7.2.
pub const CRITICAL_SPEED_LINEAR_INVERSE_TIME: &str = "critical_speed_linear_inverse_time";
/// Supplement 7.3.
pub const CRITICAL_SPEED_HYPERBOLIC: &str = "critical_speed_hyperbolic";
/// Supplement 7.4.
pub const CRITICAL_SPEED_THREE_PARAMETER: &str = "critical_speed_three_parameter";
/// Supplement 6.4.
pub const THREE_MINUTE_ALL_OUT_RUNNING_TEST: &str = "three_minute_all_out_running_test";
/// Supplement 8.1.
pub const CRITICAL_SWIM_SPEED_400_AND_200_M: &str = "critical_swim_speed_400_and_200_m";
/// Supplement 8.2.
pub const THIRTY_MINUTE_RUNNING_TIME_TRIAL: &str = "thirty_minute_running_time_trial";
/// Supplement 9.1.
pub const BEST_1_SECOND_POWER: &str = "best_1_second_power";
/// Supplement 9.1.
pub const BEST_5_SECOND_POWER: &str = "best_5_second_power";
/// Maximum heart-rate study 8.1.
pub const AGE_FORMULA_208_MINUS_0_7_AGE: &str = "age_formula_208_minus_0_7_age";
/// Maximum heart-rate study 8.2.
pub const HIGHEST_HEART_RATE_HELD_5_S: &str = "highest_heart_rate_held_5_s";

/// The seventeen threshold operations, in the order of supplement section 12.
pub const THRESHOLD_OPERATIONS: [&str; 17] = [
    CRITICAL_POWER_LINEAR_WORK_TIME,
    CRITICAL_POWER_LINEAR_INVERSE_TIME,
    CRITICAL_POWER_HYPERBOLIC,
    CRITICAL_POWER_THREE_PARAMETER,
    FRACTION_OF_BEST_20_MINUTE_POWER,
    FRACTION_OF_BEST_8_MINUTE_POWER,
    THREE_MINUTE_ALL_OUT_CYCLING_TEST,
    THREE_MINUTE_ALL_OUT_ROWING_TEST,
    CRITICAL_SPEED_LINEAR_DISTANCE_TIME,
    CRITICAL_SPEED_LINEAR_INVERSE_TIME,
    CRITICAL_SPEED_HYPERBOLIC,
    CRITICAL_SPEED_THREE_PARAMETER,
    THREE_MINUTE_ALL_OUT_RUNNING_TEST,
    CRITICAL_SWIM_SPEED_400_AND_200_M,
    THIRTY_MINUTE_RUNNING_TIME_TRIAL,
    BEST_1_SECOND_POWER,
    BEST_5_SECOND_POWER,
];

/// Default durations for the two-parameter fits (main study 5.1).
pub const TWO_PARAMETER_DEFAULT_DURATIONS_S: [u32; 4] = [180, 420, 720, 1200];
/// Default durations for the three-parameter fits (supplement 4.3).
pub const THREE_PARAMETER_DEFAULT_DURATIONS_S: [u32; 6] = [30, 60, 180, 420, 720, 1200];
/// Default look-back window for every windowed threshold method.
pub const DEFAULT_WINDOW_DAYS: u32 = 90;
/// The `resistance_mode` values of the 3-minute cycling test (supplement 6.2).
pub const RESISTANCE_MODES: [&str; 3] = ["fixed_resistance", "constant_cadence", "free"];

/// Fit quality limits (Hill and Smith, 1994; supplement 2.3).
const THRESHOLD_SE_LIMIT_PCT: f64 = 5.0;
const CAPACITY_SE_LIMIT_PCT: f64 = 10.0;
const MAX_ITERATIONS: u32 = 100;
const MAX_STEP_HALVINGS: u32 = 30;
const CONVERGENCE: f64 = 1e-10;
const BEND_HINT: &str = "the short efforts do not bend the curve; use a two-parameter method";
const DAY_MS: i64 = 86_400_000;

fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

/// Dates are written as `YYYY-MM-DD`.
fn serialize_date<S: serde::Serializer>(date: &NaiveDate, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(&date.format("%Y-%m-%d"))
}

/// A refusal: the operation it came from and a plain sentence saying why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThresholdError {
    /// The operation that refused, such as `critical_power_hyperbolic`.
    /// It is `threshold` when the operation name itself is not known.
    pub operation: &'static str,
    /// A plain sentence that says why, such as "needs a best effort of 720 s or
    /// longer".
    pub message: String,
}

impl ThresholdError {
    fn new(operation: &'static str, message: impl Into<String>) -> Self {
        ThresholdError { operation, message: message.into() }
    }
}

impl std::fmt::Display for ThresholdError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.operation, self.message)
    }
}

impl std::error::Error for ThresholdError {}

// ---------------------------------------------------------------------------
// Parameter checks
// ---------------------------------------------------------------------------

fn is_two_parameter_fit(operation: &str) -> bool {
    matches!(
        operation,
        CRITICAL_POWER_LINEAR_WORK_TIME
            | CRITICAL_POWER_LINEAR_INVERSE_TIME
            | CRITICAL_POWER_HYPERBOLIC
            | CRITICAL_SPEED_LINEAR_DISTANCE_TIME
            | CRITICAL_SPEED_LINEAR_INVERSE_TIME
            | CRITICAL_SPEED_HYPERBOLIC
    )
}

fn is_three_parameter_fit(operation: &str) -> bool {
    matches!(operation, CRITICAL_POWER_THREE_PARAMETER | CRITICAL_SPEED_THREE_PARAMETER)
}

fn known_operation(operation: &str) -> Result<&'static str, ThresholdError> {
    THRESHOLD_OPERATIONS
        .iter()
        .copied()
        .find(|name| *name == operation)
        .ok_or_else(|| ThresholdError::new("threshold", format!("{operation} is not a threshold operation")))
}

/// The default `durations_s` of a fitted method, or None for a method that
/// takes no durations.
pub fn default_durations_s(operation: &str) -> Option<&'static [u32]> {
    if is_two_parameter_fit(operation) {
        Some(&TWO_PARAMETER_DEFAULT_DURATIONS_S)
    } else if is_three_parameter_fit(operation) {
        Some(&THREE_PARAMETER_DEFAULT_DURATIONS_S)
    } else {
        None
    }
}

/// Checks `durations_s`. Two-parameter fits take 3 to 6 durations from 120
/// to 1200 s (main study 5.1). Three-parameter fits take 4 to 8 from 20 to
/// 1200 s (supplement 4.3). The durations must all differ.
pub fn check_durations(operation: &str, durations_s: &[u32]) -> Result<(), ThresholdError> {
    let name = known_operation(operation)?;
    let (fewest, most, shortest, longest) = if is_two_parameter_fit(name) {
        (3, 6, 120, 1200)
    } else if is_three_parameter_fit(name) {
        (4, 8, 20, 1200)
    } else {
        return Err(ThresholdError::new(name, "this method takes no durations_s"));
    };
    if durations_s.len() < fewest || durations_s.len() > most {
        return Err(ThresholdError::new(
            name,
            format!("durations_s needs {fewest} to {most} durations; found {}", durations_s.len()),
        ));
    }
    if let Some(bad) = durations_s.iter().find(|value| **value < shortest || **value > longest) {
        return Err(ThresholdError::new(
            name,
            format!("each duration must be from {shortest} to {longest} s; found {bad} s"),
        ));
    }
    for (index, value) in durations_s.iter().enumerate() {
        if durations_s[..index].contains(value) {
            return Err(ThresholdError::new(name, format!("durations_s lists {value} s twice")));
        }
    }
    Ok(())
}

/// Checks `window_days`: 1 to 365 for the peak power methods (supplement
/// 9.1), 1 to 180 for the fitted and fraction methods (main study 5.1). The
/// test methods read one named workout and take no window.
pub fn check_window_days(operation: &str, window_days: u32) -> Result<(), ThresholdError> {
    let name = known_operation(operation)?;
    let longest = match name {
        BEST_1_SECOND_POWER | BEST_5_SECOND_POWER => 365,
        FRACTION_OF_BEST_20_MINUTE_POWER | FRACTION_OF_BEST_8_MINUTE_POWER => 180,
        _ if is_two_parameter_fit(name) || is_three_parameter_fit(name) => 180,
        _ => return Err(ThresholdError::new(name, "this method reads a named test and takes no window_days")),
    };
    if !(1..=longest).contains(&window_days) {
        return Err(ThresholdError::new(name, format!("window_days must be from 1 to {longest}; found {window_days}")));
    }
    Ok(())
}

/// The default `fraction` of a fraction rule: 0.95 for 20 minutes, 0.90 for
/// 8 minutes.
pub fn default_fraction(operation: &str) -> Option<f64> {
    match operation {
        FRACTION_OF_BEST_20_MINUTE_POWER => Some(0.95),
        FRACTION_OF_BEST_8_MINUTE_POWER => Some(0.90),
        _ => None,
    }
}

/// Checks `fraction`: 0.80 to 1.00 for both fraction rules.
pub fn check_fraction(operation: &str, fraction: f64) -> Result<(), ThresholdError> {
    let name = known_operation(operation)?;
    if default_fraction(name).is_none() {
        return Err(ThresholdError::new(name, "this method takes no fraction"));
    }
    if !(0.80..=1.00).contains(&fraction) {
        return Err(ThresholdError::new(name, format!("fraction must be from 0.80 to 1.00; found {fraction}")));
    }
    Ok(())
}

/// Checks `resistance_mode` for the 3-minute cycling test. It is required.
pub fn check_resistance_mode(resistance_mode: &str) -> Result<(), ThresholdError> {
    if RESISTANCE_MODES.contains(&resistance_mode) {
        Ok(())
    } else {
        Err(ThresholdError::new(
            THREE_MINUTE_ALL_OUT_CYCLING_TEST,
            format!("resistance_mode must be fixed_resistance, constant_cadence, or free; found {resistance_mode:?}"),
        ))
    }
}

/// Checks the `sport` and `machine` an operation accepts (supplement section
/// 12). `machine: unknown` never matches (D295).
pub fn check_sport_machine(operation: &str, sport: &str, machine: &str) -> Result<(), ThresholdError> {
    let name = known_operation(operation)?;
    if machine == "unknown" {
        return Err(ThresholdError::new(name, "machine unknown never matches a threshold"));
    }
    let cycling_or_rowing_machine = sport == "cycling" || (sport == "rowing" && machine == "rowing_machine");
    let running_none_or_treadmill = sport == "running" && (machine == "none" || machine == "treadmill");
    let (allowed, rule) = match name {
        CRITICAL_POWER_LINEAR_WORK_TIME
        | FRACTION_OF_BEST_20_MINUTE_POWER
        | FRACTION_OF_BEST_8_MINUTE_POWER
        | THREE_MINUTE_ALL_OUT_CYCLING_TEST => (sport == "cycling", "sport cycling"),
        CRITICAL_POWER_LINEAR_INVERSE_TIME
        | CRITICAL_POWER_HYPERBOLIC
        | CRITICAL_POWER_THREE_PARAMETER
        | BEST_1_SECOND_POWER
        | BEST_5_SECOND_POWER => {
            (cycling_or_rowing_machine, "sport cycling, or sport rowing on machine rowing_machine")
        }
        THREE_MINUTE_ALL_OUT_ROWING_TEST => {
            (sport == "rowing" && machine == "rowing_machine", "sport rowing on machine rowing_machine")
        }
        CRITICAL_SPEED_LINEAR_DISTANCE_TIME => (true, "any sport"),
        CRITICAL_SPEED_LINEAR_INVERSE_TIME
        | CRITICAL_SPEED_HYPERBOLIC
        | CRITICAL_SPEED_THREE_PARAMETER
        | THIRTY_MINUTE_RUNNING_TIME_TRIAL => (running_none_or_treadmill, "sport running on machine none or treadmill"),
        THREE_MINUTE_ALL_OUT_RUNNING_TEST => (
            sport == "running" && machine == "none",
            "sport running on machine none; a treadmill cannot run an all-out test",
        ),
        CRITICAL_SWIM_SPEED_400_AND_200_M => {
            (sport == "swimming" && machine == "none", "sport swimming on machine none")
        }
        _ => (false, "a known operation"),
    };
    if allowed {
        Ok(())
    } else {
        Err(ThresholdError::new(name, format!("this method needs {rule}; found sport {sport} on machine {machine}")))
    }
}

// ---------------------------------------------------------------------------
// Best efforts and their labels
// ---------------------------------------------------------------------------

/// One best effort: the duration in seconds and the best mean power (W) or
/// mean speed (m/s) over it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BestEffort {
    /// The effort's duration in seconds.
    pub duration_s: f64,
    /// The best mean over that duration: power in watts (W) for the power
    /// methods, or speed in metres per second (m/s) for the speed methods.
    pub mean: f64,
}

/// Where one best effort came from, for the labels in main study 5.1.
/// `start_ms` and `end_ms` are instants; the range is `[start_ms, end_ms)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct EffortOrigin {
    /// The ID of the workout record the effort came from.
    pub workout: String,
    /// The ID of the source record (the device or app) that wrote the
    /// recording the effort came from.
    pub source: String,
    /// Where the effort starts, in milliseconds since 1970-01-01 UTC.
    pub start_ms: i64,
    /// Where the effort ends, in milliseconds since 1970-01-01 UTC. The effort
    /// runs up to this instant, not including it.
    pub end_ms: i64,
}

/// The labels every fitted method reports (main study 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct EffortLabels {
    /// The number of distinct workouts the efforts came from. A value of 1
    /// means every effort came from one workout, which is reliable only for a
    /// dedicated test with recovery between the efforts.
    pub rides_used: u64,
    /// The number of effort pairs whose time ranges overlap, such as a
    /// best 7 minutes inside the best 12 minutes. Such efforts are not
    /// independent; the fit still runs.
    pub overlapping_efforts: u64,
    /// The number of distinct sources (devices or apps) the efforts came from.
    /// More than 1 means two power meters or two watches were combined.
    pub sources_used: u64,
}

/// Counts the distinct workouts, the effort pairs whose time ranges overlap,
/// and the distinct device sources.
pub fn effort_labels(origins: &[EffortOrigin]) -> EffortLabels {
    let mut workouts: Vec<&str> = origins.iter().map(|origin| origin.workout.as_str()).collect();
    workouts.sort_unstable();
    workouts.dedup();
    let mut sources: Vec<&str> = origins.iter().map(|origin| origin.source.as_str()).collect();
    sources.sort_unstable();
    sources.dedup();
    let mut overlapping_efforts = 0;
    for (index, first) in origins.iter().enumerate() {
        for second in &origins[index + 1..] {
            if first.start_ms < second.end_ms && second.start_ms < first.end_ms {
                overlapping_efforts += 1;
            }
        }
    }
    EffortLabels { rides_used: workouts.len() as u64, overlapping_efforts, sources_used: sources.len() as u64 }
}

#[derive(Clone, Copy)]
enum Measure {
    Power,
    Speed,
}

impl Measure {
    fn mean_name(self) -> &'static str {
        match self {
            Measure::Power => "best mean power",
            Measure::Speed => "best mean speed",
        }
    }
    fn threshold_name(self) -> &'static str {
        match self {
            Measure::Power => "threshold power",
            Measure::Speed => "threshold speed",
        }
    }
    fn capacity_name(self) -> &'static str {
        match self {
            Measure::Power => "work capacity above threshold",
            Measure::Speed => "distance above threshold",
        }
    }
    fn unit(self) -> &'static str {
        match self {
            Measure::Power => "W",
            Measure::Speed => "m/s",
        }
    }
}

/// The effort count and range a fitted method needs (refusals 1 and 2 of
/// main study 5.1, and their three-parameter form in supplement 4.3).
struct EffortRule {
    fewest: usize,
    shortest_at_most_s: f64,
    longest_at_least_s: f64,
}

const TWO_PARAMETER_RULE: EffortRule = EffortRule { fewest: 3, shortest_at_most_s: 300.0, longest_at_least_s: 720.0 };
const THREE_PARAMETER_RULE: EffortRule = EffortRule { fewest: 4, shortest_at_most_s: 60.0, longest_at_least_s: 720.0 };

/// Sorts the efforts by duration and applies refusals 1 and 2 and the
/// falling-values refusal (supplement 2.3).
fn prepare_efforts(
    operation: &'static str,
    efforts: &[BestEffort],
    measure: Measure,
    rule: &EffortRule,
) -> Result<Vec<BestEffort>, ThresholdError> {
    if efforts.iter().any(|effort| {
        !(effort.duration_s.is_finite() && effort.duration_s > 0.0 && effort.mean.is_finite() && effort.mean > 0.0)
    }) {
        return Err(ThresholdError::new(operation, "every best effort needs a positive duration and a positive mean"));
    }
    let mut sorted = efforts.to_vec();
    sorted.sort_by(|left, right| left.duration_s.total_cmp(&right.duration_s));
    if sorted.windows(2).any(|pair| pair[0].duration_s == pair[1].duration_s) {
        return Err(ThresholdError::new(operation, "two best efforts have the same duration"));
    }
    if sorted.len() < rule.fewest {
        return Err(ThresholdError::new(
            operation,
            format!("needs fully covered best efforts at {} or more durations; found {}", rule.fewest, sorted.len()),
        ));
    }
    if sorted[0].duration_s > rule.shortest_at_most_s {
        return Err(ThresholdError::new(
            operation,
            format!("needs a best effort of {} s or shorter", rule.shortest_at_most_s),
        ));
    }
    if sorted[sorted.len() - 1].duration_s < rule.longest_at_least_s {
        return Err(ThresholdError::new(
            operation,
            format!("needs a best effort of {} s or longer", rule.longest_at_least_s),
        ));
    }
    for pair in sorted.windows(2) {
        if pair[1].mean >= pair[0].mean {
            return Err(ThresholdError::new(
                operation,
                format!(
                    "the {} at {} s is not lower than at {} s, so the shorter effort was not maximal",
                    measure.mean_name(),
                    pair[1].duration_s,
                    pair[0].duration_s
                ),
            ));
        }
    }
    Ok(sorted)
}

/// Refusals 3 and 4 of main study 5.1.
fn check_fitted(
    operation: &'static str,
    measure: Measure,
    threshold: f64,
    capacity: f64,
    longest: &BestEffort,
) -> Result<(), ThresholdError> {
    if !(threshold.is_finite() && threshold > 0.0) {
        return Err(ThresholdError::new(
            operation,
            format!("the fitted {} is zero or negative", measure.threshold_name()),
        ));
    }
    if !(capacity.is_finite() && capacity > 0.0) {
        return Err(ThresholdError::new(
            operation,
            format!("the fitted {} is zero or negative", measure.capacity_name()),
        ));
    }
    if threshold >= longest.mean {
        return Err(ThresholdError::new(
            operation,
            format!(
                "the fitted {} ({} {unit}) is not lower than the {} at the longest duration, {} s ({} {unit})",
                measure.threshold_name(),
                round4(threshold),
                measure.mean_name(),
                longest.duration_s,
                round4(longest.mean),
                unit = measure.unit(),
            ),
        ));
    }
    Ok(())
}

fn fit_acceptable(threshold_se_pct: f64, capacity_se_pct: f64) -> bool {
    threshold_se_pct <= THRESHOLD_SE_LIMIT_PCT && capacity_se_pct <= CAPACITY_SE_LIMIT_PCT
}

// ---------------------------------------------------------------------------
// Linear fits
// ---------------------------------------------------------------------------

/// The unrounded output of a two-parameter fit.
#[derive(Debug, Clone, Copy)]
struct TwoParameterFit {
    threshold: f64,
    capacity: f64,
    threshold_se: f64,
    capacity_se: f64,
}

/// Ordinary least squares of work (or distance) against time (main study 5.2).
fn linear_work_time(efforts: &[BestEffort]) -> TwoParameterFit {
    let n = efforts.len() as f64;
    let work: Vec<f64> = efforts.iter().map(|effort| effort.mean * effort.duration_s).collect();
    let mut sum_t = 0.0;
    let mut sum_w = 0.0;
    for (effort, w) in efforts.iter().zip(&work) {
        sum_t += effort.duration_s;
        sum_w += w;
    }
    let mean_t = sum_t / n;
    let mean_w = sum_w / n;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    for (effort, w) in efforts.iter().zip(&work) {
        let dt = effort.duration_s - mean_t;
        sxx += dt * dt;
        sxy += dt * (w - mean_w);
    }
    let threshold = sxy / sxx;
    let capacity = mean_w - threshold * mean_t;
    let mut squares = 0.0;
    for (effort, w) in efforts.iter().zip(&work) {
        let e = w - (threshold * effort.duration_s + capacity);
        squares += e * e;
    }
    let s2 = squares / (n - 2.0);
    TwoParameterFit {
        threshold,
        capacity,
        threshold_se: (s2 / sxx).sqrt(),
        capacity_se: (s2 * (1.0 / n + mean_t * mean_t / sxx)).sqrt(),
    }
}

/// Ordinary least squares of power (or speed) against 1 / time (supplement 4.1).
fn linear_inverse_time(efforts: &[BestEffort]) -> TwoParameterFit {
    let n = efforts.len() as f64;
    let x: Vec<f64> = efforts.iter().map(|effort| 1.0 / effort.duration_s).collect();
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    for (effort, xi) in efforts.iter().zip(&x) {
        sum_x += xi;
        sum_y += effort.mean;
    }
    let mean_x = sum_x / n;
    let mean_y = sum_y / n;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    for (effort, xi) in efforts.iter().zip(&x) {
        let dx = xi - mean_x;
        sxx += dx * dx;
        sxy += dx * (effort.mean - mean_y);
    }
    let capacity = sxy / sxx;
    let threshold = mean_y - capacity * mean_x;
    let mut squares = 0.0;
    for (effort, xi) in efforts.iter().zip(&x) {
        let e = effort.mean - (threshold + capacity * xi);
        squares += e * e;
    }
    let s2 = squares / (n - 2.0);
    TwoParameterFit {
        threshold,
        capacity,
        threshold_se: (s2 * (1.0 / n + mean_x * mean_x / sxx)).sqrt(),
        capacity_se: (s2 / sxx).sqrt(),
    }
}

// ---------------------------------------------------------------------------
// The nonlinear fitting procedure (supplement section 3)
// ---------------------------------------------------------------------------

/// Why a nonlinear fit stopped without an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FitFailure {
    SingularMatrix,
    NoAcceptedStep,
    TooManyIterations,
}

impl FitFailure {
    fn message(self) -> &'static str {
        match self {
            FitFailure::SingularMatrix => "the fit did not converge: a singular matrix",
            FitFailure::NoAcceptedStep => "the fit did not converge: no accepted step",
            FitFailure::TooManyIterations => "the fit did not converge: 100 iterations",
        }
    }
}

/// One fitted model: `p` parameters, observed values, and the model value
/// and derivative row for each effort.
trait Model {
    fn observed(&self) -> &[f64];
    fn value(&self, index: usize, theta: &[f64]) -> f64;
    fn row(&self, index: usize, theta: &[f64]) -> Vec<f64>;
    fn in_bounds(&self, theta: &[f64]) -> bool;
}

struct NonlinearFit {
    theta: Vec<f64>,
    /// `s² · A⁻¹` at the final parameters.
    covariance: Vec<Vec<f64>>,
    iterations: u32,
    sum_of_squares: f64,
}

fn sum_of_squares(model: &dyn Model, theta: &[f64]) -> f64 {
    let mut total = 0.0;
    for (index, y) in model.observed().iter().enumerate() {
        let r = y - model.value(index, theta);
        total += r * r;
    }
    total
}

/// `A = Σ jᵀj` and `g = Σ jᵀr`, summed in order of increasing duration.
fn normal_equations(model: &dyn Model, theta: &[f64]) -> (Vec<Vec<f64>>, Vec<f64>) {
    let p = theta.len();
    let mut a = vec![vec![0.0; p]; p];
    let mut g = vec![0.0; p];
    for (index, y) in model.observed().iter().enumerate() {
        let j = model.row(index, theta);
        let r = y - model.value(index, theta);
        for row in 0..p {
            for column in 0..p {
                a[row][column] += j[row] * j[column];
            }
            g[row] += j[row] * r;
        }
    }
    (a, g)
}

fn usable_determinant(det: f64) -> bool {
    det.is_finite() && det > 0.0
}

/// The inverse of `A` as supplement section 3 writes it. None when the
/// determinant is zero, negative, or not finite.
fn inverse(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    match a.len() {
        2 => {
            let det = a[0][0] * a[1][1] - a[0][1] * a[1][0];
            usable_determinant(det)
                .then(|| vec![vec![a[1][1] / det, -a[0][1] / det], vec![-a[1][0] / det, a[0][0] / det]])
        }
        3 => {
            let (a_, b, c) = (a[0][0], a[0][1], a[0][2]);
            let (d, e, f) = (a[1][0], a[1][1], a[1][2]);
            let (g, h, i) = (a[2][0], a[2][1], a[2][2]);
            let cofactor = [
                [e * i - f * h, -(b * i - c * h), b * f - c * e],
                [-(d * i - f * g), a_ * i - c * g, -(a_ * f - c * d)],
                [d * h - e * g, -(a_ * h - b * g), a_ * e - b * d],
            ];
            let det = a_ * cofactor[0][0] + b * cofactor[1][0] + c * cofactor[2][0];
            usable_determinant(det)
                .then(|| cofactor.iter().map(|row| row.iter().map(|value| value / det).collect()).collect())
        }
        _ => None,
    }
}

/// Solves `A · δ = g` with the formulas of supplement section 3.
fn step(a: &[Vec<f64>], g: &[f64]) -> Option<Vec<f64>> {
    if a.len() == 2 {
        let det = a[0][0] * a[1][1] - a[0][1] * a[1][0];
        if !usable_determinant(det) {
            return None;
        }
        return Some(vec![(g[0] * a[1][1] - a[0][1] * g[1]) / det, (a[0][0] * g[1] - a[1][0] * g[0]) / det]);
    }
    let inverse = inverse(a)?;
    Some(
        inverse
            .iter()
            .map(|row| {
                let mut total = 0.0;
                for (value, g_s) in row.iter().zip(g) {
                    total += value * g_s;
                }
                total
            })
            .collect(),
    )
}

/// Damped Gauss–Newton with a fixed start, step rule, and stopping rule.
fn gauss_newton(model: &dyn Model, start: Vec<f64>) -> Result<NonlinearFit, FitFailure> {
    let p = start.len();
    let mut theta = start;
    let mut s = sum_of_squares(model, &theta);
    let mut converged_at = None;
    for m in 1..=MAX_ITERATIONS {
        let (a, g) = normal_equations(model, &theta);
        let delta = step(&a, &g).ok_or(FitFailure::SingularMatrix)?;
        let mut lambda = 1.0;
        let mut accepted = None;
        for _ in 0..=MAX_STEP_HALVINGS {
            let candidate: Vec<f64> = theta.iter().zip(&delta).map(|(value, d)| value + lambda * d).collect();
            if model.in_bounds(&candidate) {
                let candidate_s = sum_of_squares(model, &candidate);
                if candidate_s <= s {
                    accepted = Some((candidate, candidate_s));
                    break;
                }
            }
            lambda /= 2.0;
        }
        let (next, next_s) = accepted.ok_or(FitFailure::NoAcceptedStep)?;
        let converged = (0..p).all(|r| (next[r] - theta[r]).abs() <= CONVERGENCE * next[r].abs());
        theta = next;
        s = next_s;
        if converged {
            converged_at = Some(m);
            break;
        }
    }
    let iterations = converged_at.ok_or(FitFailure::TooManyIterations)?;
    let (a, _) = normal_equations(model, &theta);
    let inverse = inverse(&a).ok_or(FitFailure::SingularMatrix)?;
    let s2 = s / (model.observed().len() - p) as f64;
    let covariance = inverse.iter().map(|row| row.iter().map(|value| s2 * value).collect()).collect();
    Ok(NonlinearFit { theta, covariance, iterations, sum_of_squares: s })
}

/// `t = W′ / (P − CP)` fitted on time (supplement 4.2 and 7.3).
struct Hyperbolic {
    times: Vec<f64>,
    means: Vec<f64>,
    lowest_mean: f64,
}

impl Model for Hyperbolic {
    fn observed(&self) -> &[f64] {
        &self.times
    }
    fn value(&self, index: usize, theta: &[f64]) -> f64 {
        theta[1] / (self.means[index] - theta[0])
    }
    fn row(&self, index: usize, theta: &[f64]) -> Vec<f64> {
        let d = self.means[index] - theta[0];
        vec![theta[1] / (d * d), 1.0 / d]
    }
    fn in_bounds(&self, theta: &[f64]) -> bool {
        0.0 < theta[0] && theta[0] < self.lowest_mean && theta[1] > 0.0
    }
}

/// `P = CP + W′ / (t + k)` fitted on power or speed (supplement 4.3 and 7.4).
struct ThreeParameter {
    times: Vec<f64>,
    means: Vec<f64>,
}

impl Model for ThreeParameter {
    fn observed(&self) -> &[f64] {
        &self.means
    }
    fn value(&self, index: usize, theta: &[f64]) -> f64 {
        theta[0] + theta[1] / (self.times[index] + theta[2])
    }
    fn row(&self, index: usize, theta: &[f64]) -> Vec<f64> {
        let u = self.times[index] + theta[2];
        vec![1.0, 1.0 / u, -theta[1] / (u * u)]
    }
    fn in_bounds(&self, theta: &[f64]) -> bool {
        theta[0] > 0.0 && theta[1] > 0.0 && theta[2] > 0.0
    }
}

struct HyperbolicOutcome {
    fit: TwoParameterFit,
    iterations: u32,
    sum_of_squares: f64,
    start: TwoParameterFit,
}

fn hyperbolic(
    operation: &'static str,
    efforts: &[BestEffort],
    measure: Measure,
) -> Result<HyperbolicOutcome, ThresholdError> {
    let start = linear_work_time(efforts);
    let longest = &efforts[efforts.len() - 1];
    check_fitted(operation, measure, start.threshold, start.capacity, longest)?;
    let model = Hyperbolic {
        times: efforts.iter().map(|effort| effort.duration_s).collect(),
        means: efforts.iter().map(|effort| effort.mean).collect(),
        lowest_mean: efforts.iter().map(|effort| effort.mean).fold(f64::INFINITY, f64::min),
    };
    let fit = gauss_newton(&model, vec![start.threshold, start.capacity])
        .map_err(|failure| ThresholdError::new(operation, failure.message()))?;
    check_fitted(operation, measure, fit.theta[0], fit.theta[1], longest)?;
    Ok(HyperbolicOutcome {
        fit: TwoParameterFit {
            threshold: fit.theta[0],
            capacity: fit.theta[1],
            threshold_se: fit.covariance[0][0].sqrt(),
            capacity_se: fit.covariance[1][1].sqrt(),
        },
        iterations: fit.iterations,
        sum_of_squares: fit.sum_of_squares,
        start,
    })
}

struct ThreeParameterOutcome {
    threshold: f64,
    capacity: f64,
    time_offset: f64,
    maximal: f64,
    threshold_se: f64,
    capacity_se: f64,
    time_offset_se: f64,
    maximal_se: f64,
    iterations: u32,
    sum_of_squares: f64,
    start: [f64; 3],
}

fn three_parameter(
    operation: &'static str,
    efforts: &[BestEffort],
    measure: Measure,
) -> Result<ThreeParameterOutcome, ThresholdError> {
    let linear = linear_work_time(efforts);
    let longest = &efforts[efforts.len() - 1];
    check_fitted(operation, measure, linear.threshold, linear.capacity, longest)?;
    let shortest = &efforts[0];
    let mut k0 = linear.capacity / (shortest.mean - linear.threshold) - shortest.duration_s;
    if k0 < 1.0 {
        k0 = 1.0;
    }
    let model = ThreeParameter {
        times: efforts.iter().map(|effort| effort.duration_s).collect(),
        means: efforts.iter().map(|effort| effort.mean).collect(),
    };
    let fit = gauss_newton(&model, vec![linear.threshold, linear.capacity, k0]).map_err(|failure| {
        let message = match failure {
            FitFailure::SingularMatrix => failure.message().to_string(),
            _ => format!("{}; {BEND_HINT}", failure.message()),
        };
        ThresholdError::new(operation, message)
    })?;
    let (threshold, capacity, k) = (fit.theta[0], fit.theta[1], fit.theta[2]);
    check_fitted(operation, measure, threshold, capacity, longest)?;
    let gradient = [1.0, 1.0 / k, -capacity / (k * k)];
    let mut variance = 0.0;
    for (r, g_r) in gradient.iter().enumerate() {
        for (s, g_s) in gradient.iter().enumerate() {
            variance += g_r * fit.covariance[r][s] * g_s;
        }
    }
    Ok(ThreeParameterOutcome {
        threshold,
        capacity,
        time_offset: k,
        maximal: threshold + capacity / k,
        threshold_se: fit.covariance[0][0].sqrt(),
        capacity_se: fit.covariance[1][1].sqrt(),
        time_offset_se: fit.covariance[2][2].sqrt(),
        maximal_se: variance.sqrt(),
        iterations: fit.iterations,
        sum_of_squares: fit.sum_of_squares,
        start: [linear.threshold, linear.capacity, k0],
    })
}

// ---------------------------------------------------------------------------
// Critical power
// ---------------------------------------------------------------------------

/// The result of a two-parameter critical power fit (main study 5.2,
/// supplement 4.1 and 4.2). The nonlinear form adds `iterations`,
/// `sum_of_squares`, and its starting values. `sum_of_squares` is the final
/// sum of squared errors, in seconds squared; it is not the variance.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CriticalPowerResult {
    /// The operation that made this result: `critical_power_linear_work_time`,
    /// `critical_power_linear_inverse_time`, or `critical_power_hyperbolic`.
    pub operation: String,
    /// The critical power (`CP`) from the fit, in watts: the highest power that can be held
    /// without steadily using up a limited store of work.
    pub threshold_power: f64,
    /// The work capacity above critical power (`W′`) from the fit, in kilojoules: the limited
    /// amount of extra work that can be done above critical power before stopping.
    pub work_capacity_above_threshold: f64,
    /// The standard error of `threshold_power`, in watts.
    pub threshold_power_standard_error: f64,
    /// The standard error of `threshold_power` as a percentage of it.
    pub threshold_power_standard_error_pct: f64,
    /// The standard error of `work_capacity_above_threshold`, in kilojoules.
    pub work_capacity_above_threshold_standard_error: f64,
    /// The standard error of `work_capacity_above_threshold` as a percentage of it.
    pub work_capacity_above_threshold_standard_error_pct: f64,
    /// True when the standard error of `threshold_power` is at most 5 % of it
    /// and the standard error of `work_capacity_above_threshold` is at most
    /// 10 % of it.
    pub fit_acceptable: bool,
    /// The iteration at which the nonlinear fit converged, from 1 to 100.
    /// Present only for `critical_power_hyperbolic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iterations: Option<u32>,
    /// The final sum of squared errors between the effort durations and the
    /// fitted durations, in seconds squared. Present only for
    /// `critical_power_hyperbolic`, which fits on time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sum_of_squares: Option<f64>,
    /// The starting critical power for the nonlinear fit, in watts, unrounded,
    /// so a reader can repeat the fit. Present only for
    /// `critical_power_hyperbolic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_threshold: Option<f64>,
    /// The starting work capacity above critical power for the nonlinear fit,
    /// in joules, unrounded. Present only for `critical_power_hyperbolic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_capacity: Option<f64>,
    /// The efforts used, in order of increasing duration.
    pub efforts: Vec<BestEffort>,
}

fn power_result(operation: &'static str, fit: TwoParameterFit, efforts: Vec<BestEffort>) -> CriticalPowerResult {
    let threshold_pct = fit.threshold_se / fit.threshold * 100.0;
    let capacity_pct = fit.capacity_se / fit.capacity * 100.0;
    CriticalPowerResult {
        operation: operation.to_string(),
        threshold_power: round4(fit.threshold),
        work_capacity_above_threshold: round4(fit.capacity / 1000.0),
        threshold_power_standard_error: round4(fit.threshold_se),
        threshold_power_standard_error_pct: round4(threshold_pct),
        work_capacity_above_threshold_standard_error: round4(fit.capacity_se / 1000.0),
        work_capacity_above_threshold_standard_error_pct: round4(capacity_pct),
        fit_acceptable: fit_acceptable(threshold_pct, capacity_pct),
        iterations: None,
        sum_of_squares: None,
        start_threshold: None,
        start_capacity: None,
        efforts,
    }
}

/// `critical_power_linear_work_time`: work against time (main study 5.2).
pub fn critical_power_linear_work_time(efforts: &[BestEffort]) -> Result<CriticalPowerResult, ThresholdError> {
    let operation = CRITICAL_POWER_LINEAR_WORK_TIME;
    let sorted = prepare_efforts(operation, efforts, Measure::Power, &TWO_PARAMETER_RULE)?;
    let fit = linear_work_time(&sorted);
    check_fitted(operation, Measure::Power, fit.threshold, fit.capacity, &sorted[sorted.len() - 1])?;
    Ok(power_result(operation, fit, sorted))
}

/// `critical_power_linear_inverse_time`: power against 1 / time (supplement 4.1).
pub fn critical_power_linear_inverse_time(efforts: &[BestEffort]) -> Result<CriticalPowerResult, ThresholdError> {
    let operation = CRITICAL_POWER_LINEAR_INVERSE_TIME;
    let sorted = prepare_efforts(operation, efforts, Measure::Power, &TWO_PARAMETER_RULE)?;
    let fit = linear_inverse_time(&sorted);
    check_fitted(operation, Measure::Power, fit.threshold, fit.capacity, &sorted[sorted.len() - 1])?;
    Ok(power_result(operation, fit, sorted))
}

/// `critical_power_hyperbolic`: `t = W′ / (P − CP)` fitted on time
/// (supplement 4.2), starting from the work-time fit.
pub fn critical_power_hyperbolic(efforts: &[BestEffort]) -> Result<CriticalPowerResult, ThresholdError> {
    let operation = CRITICAL_POWER_HYPERBOLIC;
    let sorted = prepare_efforts(operation, efforts, Measure::Power, &TWO_PARAMETER_RULE)?;
    let outcome = hyperbolic(operation, &sorted, Measure::Power)?;
    let mut result = power_result(operation, outcome.fit, sorted);
    result.iterations = Some(outcome.iterations);
    result.sum_of_squares = Some(round4(outcome.sum_of_squares));
    result.start_threshold = Some(outcome.start.threshold);
    result.start_capacity = Some(outcome.start.capacity);
    Ok(result)
}

/// The result of `critical_power_three_parameter` (supplement 4.3).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CriticalPowerThreeParameterResult {
    /// The operation that made this result: always `critical_power_three_parameter`.
    pub operation: String,
    /// The critical power (`CP`) from the fit, in watts: the highest power that can be held
    /// without steadily using up a limited store of work.
    pub threshold_power: f64,
    /// The work capacity above critical power (`W′`) from the fit, in kilojoules: the limited
    /// amount of extra work that can be done above critical power before stopping.
    pub work_capacity_above_threshold: f64,
    /// The power at which the model's time to exhaustion is zero (`CP + W′ / k`), in
    /// watts. It runs well below measured maximal power, so it stays in the
    /// calculation result and is never saved as `peak_power`.
    pub maximal_power_from_model: f64,
    /// The model's time offset `k`, in seconds: the `k` in
    /// `P = CP + W′ / (t + k)`.
    pub time_offset: f64,
    /// The standard error of `threshold_power`, in watts.
    pub threshold_power_standard_error: f64,
    /// The standard error of `threshold_power` as a percentage of it.
    pub threshold_power_standard_error_pct: f64,
    /// The standard error of `work_capacity_above_threshold`, in kilojoules.
    pub work_capacity_above_threshold_standard_error: f64,
    /// The standard error of `work_capacity_above_threshold` as a percentage of it.
    pub work_capacity_above_threshold_standard_error_pct: f64,
    /// The standard error of `time_offset`, in seconds.
    pub time_offset_standard_error: f64,
    /// The standard error of `time_offset` as a percentage of it.
    pub time_offset_standard_error_pct: f64,
    /// The standard error of `maximal_power_from_model`, in watts.
    pub maximal_power_from_model_standard_error: f64,
    /// True when the standard error of `threshold_power` is at most 5 % of it
    /// and the standard error of `work_capacity_above_threshold` is at most
    /// 10 % of it. `time_offset` and `maximal_power_from_model` are not
    /// part of this check.
    pub fit_acceptable: bool,
    /// The iteration at which the nonlinear fit converged, from 1 to 100.
    pub iterations: u32,
    /// The final sum of squared errors between the best mean powers and the
    /// fitted powers, in watts squared.
    pub sum_of_squares: f64,
    /// The starting critical power for the fit, in watts, unrounded, so a
    /// reader can repeat the fit.
    pub start_threshold: f64,
    /// The starting work capacity above threshold (`W′`) for the fit, in
    /// joules, unrounded.
    pub start_capacity: f64,
    /// The starting time offset (`k`) for the fit, in seconds, unrounded.
    pub start_time_offset: f64,
    /// The efforts used, in order of increasing duration.
    pub efforts: Vec<BestEffort>,
}

/// `critical_power_three_parameter`: `P = CP + W′ / (t + k)` fitted on power.
pub fn critical_power_three_parameter(
    efforts: &[BestEffort],
) -> Result<CriticalPowerThreeParameterResult, ThresholdError> {
    let operation = CRITICAL_POWER_THREE_PARAMETER;
    let sorted = prepare_efforts(operation, efforts, Measure::Power, &THREE_PARAMETER_RULE)?;
    let fit = three_parameter(operation, &sorted, Measure::Power)?;
    let threshold_pct = fit.threshold_se / fit.threshold * 100.0;
    let capacity_pct = fit.capacity_se / fit.capacity * 100.0;
    Ok(CriticalPowerThreeParameterResult {
        operation: operation.to_string(),
        threshold_power: round4(fit.threshold),
        work_capacity_above_threshold: round4(fit.capacity / 1000.0),
        maximal_power_from_model: round4(fit.maximal),
        time_offset: round4(fit.time_offset),
        threshold_power_standard_error: round4(fit.threshold_se),
        threshold_power_standard_error_pct: round4(threshold_pct),
        work_capacity_above_threshold_standard_error: round4(fit.capacity_se / 1000.0),
        work_capacity_above_threshold_standard_error_pct: round4(capacity_pct),
        time_offset_standard_error: round4(fit.time_offset_se),
        time_offset_standard_error_pct: round4(fit.time_offset_se / fit.time_offset * 100.0),
        maximal_power_from_model_standard_error: round4(fit.maximal_se),
        fit_acceptable: fit_acceptable(threshold_pct, capacity_pct),
        iterations: fit.iterations,
        sum_of_squares: round4(fit.sum_of_squares),
        start_threshold: fit.start[0],
        start_capacity: fit.start[1],
        start_time_offset: fit.start[2],
        efforts: sorted,
    })
}

// ---------------------------------------------------------------------------
// Critical speed
// ---------------------------------------------------------------------------

/// The result of a two-parameter critical speed fit (main study 5.3,
/// supplement 7.2 and 7.3).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CriticalSpeedResult {
    /// The operation that made this result:
    /// `critical_speed_linear_distance_time`, `critical_speed_linear_inverse_time`,
    /// or `critical_speed_hyperbolic`.
    pub operation: String,
    /// The critical speed (`CS`) from the fit, in m/s.
    pub threshold_speed: f64,
    /// The distance that can be covered above critical speed (`D′`), from the fit, in metres.
    pub distance_above_threshold: f64,
    /// The standard error of `threshold_speed`, in m/s.
    pub threshold_speed_standard_error: f64,
    /// The standard error of `threshold_speed` as a percentage of it.
    pub threshold_speed_standard_error_pct: f64,
    /// The standard error of `distance_above_threshold`, in metres.
    pub distance_above_threshold_standard_error: f64,
    /// The standard error of `distance_above_threshold` as a percentage of it.
    pub distance_above_threshold_standard_error_pct: f64,
    /// True when the standard error of `threshold_speed` is at most 5 % of it
    /// and the standard error of `distance_above_threshold` is at most 10 % of
    /// it.
    pub fit_acceptable: bool,
    /// The iteration at which the nonlinear fit converged, from 1 to 100.
    /// Present only for `critical_speed_hyperbolic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iterations: Option<u32>,
    /// The final sum of squared errors between the effort durations and the
    /// fitted durations, in seconds squared. Present only for
    /// `critical_speed_hyperbolic`, which fits on time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sum_of_squares: Option<f64>,
    /// The starting threshold speed for the nonlinear fit, in m/s,
    /// unrounded, so a reader can repeat the fit. Present only for
    /// `critical_speed_hyperbolic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_threshold: Option<f64>,
    /// The starting distance above threshold for the nonlinear fit, in
    /// metres, unrounded. Present only for `critical_speed_hyperbolic`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_capacity: Option<f64>,
    /// The efforts used, in order of increasing duration.
    pub efforts: Vec<BestEffort>,
}

fn speed_result(operation: &'static str, fit: TwoParameterFit, efforts: Vec<BestEffort>) -> CriticalSpeedResult {
    let threshold_pct = fit.threshold_se / fit.threshold * 100.0;
    let capacity_pct = fit.capacity_se / fit.capacity * 100.0;
    CriticalSpeedResult {
        operation: operation.to_string(),
        threshold_speed: round4(fit.threshold),
        distance_above_threshold: round4(fit.capacity),
        threshold_speed_standard_error: round4(fit.threshold_se),
        threshold_speed_standard_error_pct: round4(threshold_pct),
        distance_above_threshold_standard_error: round4(fit.capacity_se),
        distance_above_threshold_standard_error_pct: round4(capacity_pct),
        fit_acceptable: fit_acceptable(threshold_pct, capacity_pct),
        iterations: None,
        sum_of_squares: None,
        start_threshold: None,
        start_capacity: None,
        efforts,
    }
}

/// `critical_speed_linear_distance_time`: distance against time (main study 5.3).
pub fn critical_speed_linear_distance_time(efforts: &[BestEffort]) -> Result<CriticalSpeedResult, ThresholdError> {
    let operation = CRITICAL_SPEED_LINEAR_DISTANCE_TIME;
    let sorted = prepare_efforts(operation, efforts, Measure::Speed, &TWO_PARAMETER_RULE)?;
    let fit = linear_work_time(&sorted);
    check_fitted(operation, Measure::Speed, fit.threshold, fit.capacity, &sorted[sorted.len() - 1])?;
    Ok(speed_result(operation, fit, sorted))
}

/// `critical_speed_linear_inverse_time`: speed against 1 / time (supplement 7.2).
pub fn critical_speed_linear_inverse_time(efforts: &[BestEffort]) -> Result<CriticalSpeedResult, ThresholdError> {
    let operation = CRITICAL_SPEED_LINEAR_INVERSE_TIME;
    let sorted = prepare_efforts(operation, efforts, Measure::Speed, &TWO_PARAMETER_RULE)?;
    let fit = linear_inverse_time(&sorted);
    check_fitted(operation, Measure::Speed, fit.threshold, fit.capacity, &sorted[sorted.len() - 1])?;
    Ok(speed_result(operation, fit, sorted))
}

/// `critical_speed_hyperbolic`: `t = D′ / (v − CS)` fitted on time
/// (supplement 7.3), starting from the distance-time fit.
pub fn critical_speed_hyperbolic(efforts: &[BestEffort]) -> Result<CriticalSpeedResult, ThresholdError> {
    let operation = CRITICAL_SPEED_HYPERBOLIC;
    let sorted = prepare_efforts(operation, efforts, Measure::Speed, &TWO_PARAMETER_RULE)?;
    let outcome = hyperbolic(operation, &sorted, Measure::Speed)?;
    let mut result = speed_result(operation, outcome.fit, sorted);
    result.iterations = Some(outcome.iterations);
    result.sum_of_squares = Some(round4(outcome.sum_of_squares));
    result.start_threshold = Some(outcome.start.threshold);
    result.start_capacity = Some(outcome.start.capacity);
    Ok(result)
}

/// The result of `critical_speed_three_parameter` (supplement 7.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CriticalSpeedThreeParameterResult {
    /// The operation that made this result: always `critical_speed_three_parameter`.
    pub operation: String,
    /// The critical speed (`CS`) from the fit, in m/s.
    pub threshold_speed: f64,
    /// The distance that can be covered above critical speed (`D′`), from the fit, in metres.
    pub distance_above_threshold: f64,
    /// The speed at which the model's time to exhaustion is zero (`CS + D′ / k`), in
    /// m/s. It is an extrapolation, so it stays in the calculation result and is never
    /// saved.
    pub maximal_speed_from_model: f64,
    /// The model's time offset `k`, in seconds: the `k` in
    /// `v = CS + D′ / (t + k)`.
    pub time_offset: f64,
    /// The standard error of `threshold_speed`, in m/s.
    pub threshold_speed_standard_error: f64,
    /// The standard error of `threshold_speed` as a percentage of it.
    pub threshold_speed_standard_error_pct: f64,
    /// The standard error of `distance_above_threshold`, in metres.
    pub distance_above_threshold_standard_error: f64,
    /// The standard error of `distance_above_threshold` as a percentage of it.
    pub distance_above_threshold_standard_error_pct: f64,
    /// The standard error of `time_offset`, in seconds.
    pub time_offset_standard_error: f64,
    /// The standard error of `time_offset` as a percentage of it.
    pub time_offset_standard_error_pct: f64,
    /// The standard error of `maximal_speed_from_model`, in m/s.
    pub maximal_speed_from_model_standard_error: f64,
    /// True when the standard error of `threshold_speed` is at most 5 % of it
    /// and the standard error of `distance_above_threshold` is at most 10 % of
    /// it. `time_offset` and `maximal_speed_from_model` are not part of this
    /// check.
    pub fit_acceptable: bool,
    /// The iteration at which the nonlinear fit converged, from 1 to 100.
    pub iterations: u32,
    /// The final sum of squared errors between the best mean speeds and the
    /// fitted speeds, in (m/s)².
    pub sum_of_squares: f64,
    /// The starting threshold speed for the fit, in m/s, unrounded, so a
    /// reader can repeat the fit.
    pub start_threshold: f64,
    /// The starting distance above threshold for the fit, in metres,
    /// unrounded.
    pub start_capacity: f64,
    /// The starting time offset (`k`) for the fit, in seconds, unrounded.
    pub start_time_offset: f64,
    /// The efforts used, in order of increasing duration.
    pub efforts: Vec<BestEffort>,
}

/// `critical_speed_three_parameter`: `v = CS + D′ / (t + k)` fitted on speed.
pub fn critical_speed_three_parameter(
    efforts: &[BestEffort],
) -> Result<CriticalSpeedThreeParameterResult, ThresholdError> {
    let operation = CRITICAL_SPEED_THREE_PARAMETER;
    let sorted = prepare_efforts(operation, efforts, Measure::Speed, &THREE_PARAMETER_RULE)?;
    let fit = three_parameter(operation, &sorted, Measure::Speed)?;
    let threshold_pct = fit.threshold_se / fit.threshold * 100.0;
    let capacity_pct = fit.capacity_se / fit.capacity * 100.0;
    Ok(CriticalSpeedThreeParameterResult {
        operation: operation.to_string(),
        threshold_speed: round4(fit.threshold),
        distance_above_threshold: round4(fit.capacity),
        maximal_speed_from_model: round4(fit.maximal),
        time_offset: round4(fit.time_offset),
        threshold_speed_standard_error: round4(fit.threshold_se),
        threshold_speed_standard_error_pct: round4(threshold_pct),
        distance_above_threshold_standard_error: round4(fit.capacity_se),
        distance_above_threshold_standard_error_pct: round4(capacity_pct),
        time_offset_standard_error: round4(fit.time_offset_se),
        time_offset_standard_error_pct: round4(fit.time_offset_se / fit.time_offset * 100.0),
        maximal_speed_from_model_standard_error: round4(fit.maximal_se),
        fit_acceptable: fit_acceptable(threshold_pct, capacity_pct),
        iterations: fit.iterations,
        sum_of_squares: round4(fit.sum_of_squares),
        start_threshold: fit.start[0],
        start_capacity: fit.start[1],
        start_time_offset: fit.start[2],
        efforts: sorted,
    })
}

// ---------------------------------------------------------------------------
// Fixed-fraction rules
// ---------------------------------------------------------------------------

/// The result of `fraction_of_best_20_minute_power` (main study 5.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct FractionOf20MinuteResult {
    /// The operation that made this result: always `fraction_of_best_20_minute_power`.
    pub operation: String,
    /// The threshold power, in watts: `fraction` × `best_20_minute_power`.
    pub threshold_power: f64,
    /// The best mean power over a fully recorded 1200 seconds (20 minutes)
    /// in the window, in watts.
    pub best_20_minute_power: f64,
    /// The fraction of `best_20_minute_power` taken as the threshold, from 0.80
    /// to 1.00. The default is 0.95.
    pub fraction: f64,
}

/// The result of `fraction_of_best_8_minute_power` (supplement 5).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct FractionOf8MinuteResult {
    /// The operation that made this result: always `fraction_of_best_8_minute_power`.
    pub operation: String,
    /// The threshold power, in watts: `fraction` × `best_8_minute_power`.
    pub threshold_power: f64,
    /// The best mean power over a fully recorded 480 seconds (8 minutes)
    /// in the window, in watts.
    pub best_8_minute_power: f64,
    /// The fraction of `best_8_minute_power` taken as the threshold, from 0.80
    /// to 1.00. The default is 0.90.
    pub fraction: f64,
}

fn fraction_rule(
    operation: &'static str,
    best: Option<f64>,
    fraction: f64,
    seconds: u32,
) -> Result<f64, ThresholdError> {
    check_fraction(operation, fraction)?;
    match best {
        Some(power) if power.is_finite() && power > 0.0 => Ok(power),
        _ => Err(ThresholdError::new(operation, format!("no fully covered {seconds}-second effort in the window"))),
    }
}

/// `fraction_of_best_20_minute_power`: `fraction × P_1200`. `best_1200_s_power`
/// is the best fully covered 1200-second mean power in the window, or None.
pub fn fraction_of_best_20_minute_power(
    best_1200_s_power: Option<f64>,
    fraction: f64,
) -> Result<FractionOf20MinuteResult, ThresholdError> {
    let operation = FRACTION_OF_BEST_20_MINUTE_POWER;
    let power = fraction_rule(operation, best_1200_s_power, fraction, 1200)?;
    Ok(FractionOf20MinuteResult {
        operation: operation.to_string(),
        threshold_power: round4(fraction * power),
        best_20_minute_power: round4(power),
        fraction,
    })
}

/// `fraction_of_best_8_minute_power`: `fraction × P_480`.
pub fn fraction_of_best_8_minute_power(
    best_480_s_power: Option<f64>,
    fraction: f64,
) -> Result<FractionOf8MinuteResult, ThresholdError> {
    let operation = FRACTION_OF_BEST_8_MINUTE_POWER;
    let power = fraction_rule(operation, best_480_s_power, fraction, 480)?;
    Ok(FractionOf8MinuteResult {
        operation: operation.to_string(),
        threshold_power: round4(fraction * power),
        best_8_minute_power: round4(power),
        fraction,
    })
}

// ---------------------------------------------------------------------------
// Readings
// ---------------------------------------------------------------------------

fn sorted_readings(readings: &[(i64, f64)]) -> Vec<(i64, f64)> {
    let mut sorted = readings.to_vec();
    sorted.sort_by_key(|reading| reading.0);
    sorted
}

/// The time integral `Σ value · Δt` (value-seconds) over `[from_ms, to_ms)`.
/// Each reading covers from its time to the next reading or for
/// `interval_ms`, whichever is shorter. None when any millisecond of the
/// span is uncovered.
fn covered_integral(sorted: &[(i64, f64)], interval_ms: i64, from_ms: i64, to_ms: i64) -> Option<f64> {
    let first = sorted.partition_point(|reading| reading.0 <= from_ms).saturating_sub(1);
    let mut total = 0.0;
    let mut covered = 0;
    for (index, &(at, value)) in sorted.iter().enumerate().skip(first) {
        if at >= to_ms {
            break;
        }
        let end = match sorted.get(index + 1) {
            Some(&(next, _)) => next.min(at + interval_ms),
            None => at + interval_ms,
        };
        let start = at.max(from_ms);
        let stop = end.min(to_ms);
        if stop > start {
            total += value * ((stop - start) as f64 / 1000.0);
            covered += stop - start;
        }
    }
    (covered == to_ms - from_ms).then_some(total)
}

/// Distance readings (cumulative metres) that cover `[0, end_ms]` with no
/// gap between neighbours over `interval_ms`.
struct DistanceSeries {
    readings: Vec<(i64, f64)>,
}

impl DistanceSeries {
    fn new(
        operation: &'static str,
        readings: &[(i64, f64)],
        interval_ms: i64,
        end_ms: i64,
    ) -> Result<Self, ThresholdError> {
        if readings.is_empty() {
            return Err(ThresholdError::new(operation, "needs a distance recording"));
        }
        let sorted = sorted_readings(readings);
        let first = sorted.partition_point(|reading| reading.0 <= 0);
        let last = sorted.partition_point(|reading| reading.0 < end_ms);
        if first == 0 || last == sorted.len() {
            return Err(ThresholdError::new(
                operation,
                format!("the distance readings do not cover the whole {} s", end_ms / 1000),
            ));
        }
        let span = &sorted[first - 1..=last];
        if span.windows(2).any(|pair| pair[1].0 - pair[0].0 > interval_ms) {
            return Err(ThresholdError::new(
                operation,
                format!("the distance readings have a gap inside the {} s", end_ms / 1000),
            ));
        }
        Ok(DistanceSeries { readings: span.to_vec() })
    }

    /// The distance reading at `at_ms`, interpolated linearly between the
    /// readings on either side when none falls exactly there.
    fn reading_at(&self, at_ms: i64) -> f64 {
        let after = self.readings.partition_point(|reading| reading.0 < at_ms);
        let (t_b, d_b) = self.readings[after];
        if t_b == at_ms || after == 0 {
            return d_b;
        }
        let (t_a, d_a) = self.readings[after - 1];
        d_a + (d_b - d_a) * ((at_ms - t_a) as f64 / (t_b - t_a) as f64)
    }

    /// `d(s)`: distance covered from the test start to `at_ms`.
    fn covered(&self, at_ms: i64) -> f64 {
        self.reading_at(at_ms) - self.reading_at(0)
    }
}

fn check_test_interval(operation: &'static str, interval_ms: i64) -> Result<(), ThresholdError> {
    if interval_ms <= 0 {
        return Err(ThresholdError::new(operation, "the recording interval must be positive"));
    }
    if interval_ms > 1000 {
        return Err(ThresholdError::new(operation, "the recording interval is longer than 1 s"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 3-minute all-out tests
// ---------------------------------------------------------------------------

/// The result of `three_minute_all_out_cycling_test` (supplement 6.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ThreeMinuteCyclingResult {
    /// The operation that made this result: always `three_minute_all_out_cycling_test`.
    pub operation: String,
    /// The end-test power, in watts: the mean power over the last 30 s of the 180 s test.
    /// It is the test's estimate of critical power.
    pub threshold_power: f64,
    /// The work above end-test power in the first 150 s, in kilojoules: the work over
    /// the first 150 s minus `threshold_power` × 150 s.
    pub work_capacity_above_threshold: f64,
    /// The mean power over the first 150 s of the test, in watts.
    pub mean_power_first_150_s: f64,
    /// The mean power over the whole 180 s test, in watts.
    pub mean_power_180_s: f64,
    /// Seconds from the test start to the first highest power reading. Over 30 s
    /// suggests the athlete did not start all out.
    pub highest_reading_time_s: f64,
    /// The mean power over the first 30 s of the test, in watts.
    pub mean_first_30_s: f64,
    /// `mean_first_30_s` divided by `threshold_power`. A value near 1 means
    /// the athlete paced the effort, so the test is not valid.
    pub end_test_ratio: f64,
    /// How the bike set resistance during the test: `fixed_resistance`,
    /// `constant_cadence`, or `free` (the rider changes gear, or the trainer
    /// sets no mode).
    pub resistance_mode: String,
}

/// The result of `three_minute_all_out_rowing_test` (supplement 6.3).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ThreeMinuteRowingResult {
    /// The operation that made this result: always `three_minute_all_out_rowing_test`.
    pub operation: String,
    /// The end-test power, in watts: the mean power over the last 30 s of the 180 s test.
    /// It is the test's estimate of critical power.
    pub threshold_power: f64,
    /// The work above end-test power in the first 150 s, in kilojoules. It did not track
    /// `W′` in the one study of this test, so it stays in the calculation result and is
    /// never saved.
    pub work_above_end_test_power: f64,
    /// The mean power over the first 150 s of the test, in watts.
    pub mean_power_first_150_s: f64,
    /// The mean power over the whole 180 s test, in watts.
    pub mean_power_180_s: f64,
    /// Seconds from the test start to the first highest power reading. Over 30 s
    /// suggests the athlete did not start all out.
    pub highest_reading_time_s: f64,
    /// The mean power over the first 30 s of the test, in watts.
    pub mean_first_30_s: f64,
    /// `mean_first_30_s` divided by `threshold_power`. A value near 1 means
    /// the athlete paced the effort, so the test is not valid.
    pub end_test_ratio: f64,
}

struct PowerTest {
    threshold: f64,
    work_above: f64,
    mean_150: f64,
    mean_180: f64,
    highest_time_s: f64,
    mean_first_30: f64,
}

/// Shared arithmetic of supplement 6.2 and 6.3. Offsets are milliseconds
/// from the test start.
fn power_test(operation: &'static str, power: &[(i64, f64)], interval_ms: i64) -> Result<PowerTest, ThresholdError> {
    check_test_interval(operation, interval_ms)?;
    let sorted = sorted_readings(power);
    let gap = || ThresholdError::new(operation, "the power readings do not cover the whole 180 s");
    let first_150 = covered_integral(&sorted, interval_ms, 0, 150_000).ok_or_else(gap)?;
    let last_30 = covered_integral(&sorted, interval_ms, 150_000, 180_000).ok_or_else(gap)?;
    let whole = covered_integral(&sorted, interval_ms, 0, 180_000).ok_or_else(gap)?;
    let first_30 = covered_integral(&sorted, interval_ms, 0, 30_000).ok_or_else(gap)?;
    let threshold = last_30 / 30.0;
    let work_above = first_150 - threshold * 150.0;
    let mean_150 = first_150 / 150.0;
    if mean_150 <= threshold {
        return Err(ThresholdError::new(
            operation,
            "the mean power over the first 150 s is not higher than the end-test power, so the test was not all out",
        ));
    }
    let mut highest: Option<(i64, f64)> = None;
    for &(at, value) in sorted.iter().filter(|reading| (0..180_000).contains(&reading.0)) {
        if highest.is_none_or(|(_, best)| value > best) {
            highest = Some((at, value));
        }
    }
    Ok(PowerTest {
        threshold,
        work_above,
        mean_150,
        mean_180: whole / 180.0,
        highest_time_s: highest.map_or(0.0, |(at, _)| at as f64 / 1000.0),
        mean_first_30: first_30 / 30.0,
    })
}

/// `three_minute_all_out_cycling_test`. `power` holds `(offset_ms, watts)`
/// from the test start; `interval_ms` is the recording interval.
pub fn three_minute_all_out_cycling_test(
    power: &[(i64, f64)],
    interval_ms: i64,
    resistance_mode: &str,
) -> Result<ThreeMinuteCyclingResult, ThresholdError> {
    let operation = THREE_MINUTE_ALL_OUT_CYCLING_TEST;
    check_resistance_mode(resistance_mode)?;
    let test = power_test(operation, power, interval_ms)?;
    Ok(ThreeMinuteCyclingResult {
        operation: operation.to_string(),
        threshold_power: round4(test.threshold),
        work_capacity_above_threshold: round4(test.work_above / 1000.0),
        mean_power_first_150_s: round4(test.mean_150),
        mean_power_180_s: round4(test.mean_180),
        highest_reading_time_s: round4(test.highest_time_s),
        mean_first_30_s: round4(test.mean_first_30),
        end_test_ratio: round4(test.mean_first_30 / test.threshold),
        resistance_mode: resistance_mode.to_string(),
    })
}

/// `three_minute_all_out_rowing_test`: the same arithmetic on a rowing machine.
pub fn three_minute_all_out_rowing_test(
    power: &[(i64, f64)],
    interval_ms: i64,
) -> Result<ThreeMinuteRowingResult, ThresholdError> {
    let operation = THREE_MINUTE_ALL_OUT_ROWING_TEST;
    let test = power_test(operation, power, interval_ms)?;
    Ok(ThreeMinuteRowingResult {
        operation: operation.to_string(),
        threshold_power: round4(test.threshold),
        work_above_end_test_power: round4(test.work_above / 1000.0),
        mean_power_first_150_s: round4(test.mean_150),
        mean_power_180_s: round4(test.mean_180),
        highest_reading_time_s: round4(test.highest_time_s),
        mean_first_30_s: round4(test.mean_first_30),
        end_test_ratio: round4(test.mean_first_30 / test.threshold),
    })
}

/// The result of `three_minute_all_out_running_test` (supplement 6.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ThreeMinuteRunningResult {
    /// The operation that made this result: always `three_minute_all_out_running_test`.
    pub operation: String,
    /// The end-test speed, in m/s: the distance covered in the last 30 s of the
    /// 180 s test, divided by 30 s. It is the test's estimate of critical speed.
    pub threshold_speed: f64,
    /// The distance covered above end-test speed in the first 150 s, in metres: the
    /// distance over the first 150 s minus `threshold_speed` × 150 s.
    pub distance_above_threshold: f64,
    /// The mean speed over the first 150 s of the test, in m/s.
    pub mean_speed_first_150_s: f64,
    /// Seconds from the test start to the start of the fastest stretch between two
    /// distance readings. Over 30 s suggests the athlete did not start all out.
    pub highest_reading_time_s: f64,
    /// The mean speed over the first 30 s of the test, in m/s.
    pub mean_first_30_s: f64,
    /// `mean_first_30_s` divided by `threshold_speed`. A value near 1 means
    /// the athlete paced the effort, so the test is not valid.
    pub end_test_ratio: f64,
}

/// `three_minute_all_out_running_test`. `distance` holds `(offset_ms,
/// cumulative metres)` from the test start. Speed readings are never used
/// in its place.
pub fn three_minute_all_out_running_test(
    distance: &[(i64, f64)],
    interval_ms: i64,
) -> Result<ThreeMinuteRunningResult, ThresholdError> {
    let operation = THREE_MINUTE_ALL_OUT_RUNNING_TEST;
    check_test_interval(operation, interval_ms)?;
    let series = DistanceSeries::new(operation, distance, interval_ms, 180_000)?;
    let d_150 = series.covered(150_000);
    let d_180 = series.covered(180_000);
    let threshold = (d_180 - d_150) / 30.0;
    let capacity = d_150 - threshold * 150.0;
    let mean_150 = d_150 / 150.0;
    if mean_150 <= threshold {
        return Err(ThresholdError::new(
            operation,
            "the mean speed over the first 150 s is not higher than the end-test speed, so the test was not all out",
        ));
    }
    let mean_first_30 = series.covered(30_000) / 30.0;
    let mut highest: Option<(i64, f64)> = None;
    for pair in series.readings.windows(2) {
        let (t_a, d_a) = pair[0];
        let (t_b, d_b) = pair[1];
        if !(0..180_000).contains(&t_a) || t_b <= t_a {
            continue;
        }
        let speed = (d_b - d_a) / ((t_b - t_a) as f64 / 1000.0);
        if highest.is_none_or(|(_, best)| speed > best) {
            highest = Some((t_a, speed));
        }
    }
    Ok(ThreeMinuteRunningResult {
        operation: operation.to_string(),
        threshold_speed: round4(threshold),
        distance_above_threshold: round4(capacity),
        mean_speed_first_150_s: round4(mean_150),
        highest_reading_time_s: round4(highest.map_or(0.0, |(at, _)| at as f64 / 1000.0)),
        mean_first_30_s: round4(mean_first_30),
        end_test_ratio: round4(mean_first_30 / threshold),
    })
}

// ---------------------------------------------------------------------------
// Field tests for threshold speed and heart rate
// ---------------------------------------------------------------------------

/// One timed swim for `critical_swim_speed_400_and_200_m`: its distance,
/// its elapsed time, and its start instant.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Swim {
    /// The swim's distance in metres. It must be exactly 400 for the 400 m
    /// swim and exactly 200 for the 200 m swim.
    pub distance_m: f64,
    /// The swim's elapsed time in seconds. It must be more than 0.
    pub elapsed_s: f64,
    /// When the swim started, in milliseconds since 1970-01-01 UTC. The two
    /// swims must start no more than 7 days apart.
    pub start_ms: i64,
}

/// The result of `critical_swim_speed_400_and_200_m` (supplement 8.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CriticalSwimSpeedResult {
    /// The operation that made this result: always `critical_swim_speed_400_and_200_m`.
    pub operation: String,
    /// The critical swim speed, in m/s: 200 m divided by the 400 m time minus
    /// the 200 m time.
    pub threshold_speed: f64,
    /// The distance that can be covered above critical swim speed (`D′`), in metres:
    /// 400 m minus `threshold_speed` × the 400 m time. It was not reliable in studies,
    /// so it stays in the calculation result and is never saved.
    pub distance_above_threshold: f64,
    /// The elapsed time of the 400 m swim, in seconds.
    pub time_400_m: f64,
    /// The elapsed time of the 200 m swim, in seconds.
    pub time_200_m: f64,
}

/// `critical_swim_speed_400_and_200_m`: `CSS = 200 / (T400 − T200)` and
/// `D′ = 400 − CSS · T400`.
pub fn critical_swim_speed_400_and_200_m(
    swim_400: Swim,
    swim_200: Swim,
) -> Result<CriticalSwimSpeedResult, ThresholdError> {
    let operation = CRITICAL_SWIM_SPEED_400_AND_200_M;
    for (swim, expected) in [(swim_400, 400.0), (swim_200, 200.0)] {
        if swim.distance_m != expected {
            return Err(ThresholdError::new(
                operation,
                format!("the {expected} m swim is {} m, not exactly {expected} m", swim.distance_m),
            ));
        }
        if !(swim.elapsed_s.is_finite() && swim.elapsed_s > 0.0) {
            return Err(ThresholdError::new(operation, format!("the {expected} m swim needs a positive time")));
        }
    }
    let t400 = swim_400.elapsed_s;
    let t200 = swim_200.elapsed_s;
    if t400 <= 2.0 * t200 {
        return Err(ThresholdError::new(
            operation,
            "the 400 m time is not more than twice the 200 m time, so one swim was not maximal",
        ));
    }
    if (swim_400.start_ms - swim_200.start_ms).abs() > 7 * DAY_MS {
        return Err(ThresholdError::new(operation, "the two swims are more than 7 days apart"));
    }
    let threshold = (400.0 - 200.0) / (t400 - t200);
    let capacity = 400.0 - threshold * t400;
    Ok(CriticalSwimSpeedResult {
        operation: operation.to_string(),
        threshold_speed: round4(threshold),
        distance_above_threshold: round4(capacity),
        time_400_m: round4(t400),
        time_200_m: round4(t200),
    })
}

/// The result of `thirty_minute_running_time_trial` (supplement 8.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ThirtyMinuteTimeTrialResult {
    /// The operation that made this result: always `thirty_minute_running_time_trial`.
    pub operation: String,
    /// The threshold speed, in m/s: the distance covered in the 30 minutes
    /// divided by 1800 s.
    pub threshold_speed: f64,
    /// The threshold heart rate, in beats per minute: the time-weighted
    /// mean heart rate over the whole 30 minutes.
    pub threshold_heart_rate: f64,
    /// The distance covered in the 30 minutes, in metres.
    pub distance_30_min: f64,
    /// The time-weighted mean heart rate over the first 10 minutes, in beats per
    /// minute. With `heart_rate_last_20_min`, it shows how far heart rate rose.
    pub heart_rate_first_10_min: f64,
    /// The time-weighted mean heart rate over the last 20 minutes, in
    /// beats per minute.
    pub heart_rate_last_20_min: f64,
}

/// `thirty_minute_running_time_trial`. Both lists hold `(offset_ms, value)`
/// from the test start: cumulative metres, and heart rate in bpm.
pub fn thirty_minute_running_time_trial(
    distance: &[(i64, f64)],
    distance_interval_ms: i64,
    heart_rate: &[(i64, f64)],
    heart_rate_interval_ms: i64,
) -> Result<ThirtyMinuteTimeTrialResult, ThresholdError> {
    let operation = THIRTY_MINUTE_RUNNING_TIME_TRIAL;
    if distance_interval_ms <= 0 || heart_rate_interval_ms <= 0 {
        return Err(ThresholdError::new(operation, "the recording interval must be positive"));
    }
    let series = DistanceSeries::new(operation, distance, distance_interval_ms, 1_800_000)?;
    if heart_rate.is_empty() {
        return Err(ThresholdError::new(operation, "needs a heart-rate recording"));
    }
    let sorted = sorted_readings(heart_rate);
    let gap = || ThresholdError::new(operation, "the heart-rate readings do not cover the whole 1800 s");
    let whole = covered_integral(&sorted, heart_rate_interval_ms, 0, 1_800_000).ok_or_else(gap)?;
    let first_10 = covered_integral(&sorted, heart_rate_interval_ms, 0, 600_000).ok_or_else(gap)?;
    let last_20 = covered_integral(&sorted, heart_rate_interval_ms, 600_000, 1_800_000).ok_or_else(gap)?;
    let covered = series.reading_at(1_800_000) - series.reading_at(0);
    Ok(ThirtyMinuteTimeTrialResult {
        operation: operation.to_string(),
        threshold_speed: round4(covered / 1800.0),
        threshold_heart_rate: round4(whole / 1800.0),
        distance_30_min: round4(covered),
        heart_rate_first_10_min: round4(first_10 / 600.0),
        heart_rate_last_20_min: round4(last_20 / 1200.0),
    })
}

// ---------------------------------------------------------------------------
// Peak power
// ---------------------------------------------------------------------------

/// One reading in a result: milliseconds from the recording's start, and the
/// value. It is written as a two-item list, `[offset_ms, value]`, as the
/// published results have always been.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(into = "(i64, f64)")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct TimedReading {
    /// Milliseconds from the recording's start.
    pub offset_ms: i64,
    /// The reading's value, such as power in watts.
    pub value: f64,
}

impl From<TimedReading> for (i64, f64) {
    fn from(reading: TimedReading) -> Self {
        (reading.offset_ms, reading.value)
    }
}

impl From<(i64, f64)> for TimedReading {
    fn from((offset_ms, value): (i64, f64)) -> Self {
        TimedReading { offset_ms, value }
    }
}

/// One power recording in the window: `(offset_ms, watts)` and its interval.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PowerRecording {
    /// The power readings, each as `(offset_ms, watts)`: milliseconds from the
    /// recording's start, and the power.
    pub readings: Vec<(i64, f64)>,
    /// The recording interval in milliseconds. Each reading counts until the
    /// next reading or for this long, whichever is shorter. A recording with
    /// an interval of 0 or less is skipped.
    pub interval_ms: i64,
}

/// The result of `best_1_second_power` or `best_5_second_power` (supplement 9.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PeakPowerResult {
    /// The operation that made this result: `best_1_second_power` or
    /// `best_5_second_power`.
    pub operation: String,
    /// The highest mean power over 1 second or 5 seconds in the recordings, in
    /// watts.
    pub peak_power: f64,
    /// The position in the input list of the recording that holds the best
    /// effort, counting from 0.
    pub recording_index: u64,
    /// Where the effort starts, in milliseconds from the recording's start.
    pub start_offset_ms: i64,
    /// Where the effort ends, in milliseconds from the recording's start.
    /// The effort runs up to this time, not including it.
    pub end_offset_ms: i64,
    /// The readings from 5 s before the effort to 5 s after it.
    pub readings_around_best: Vec<crate::thresholds::TimedReading>,
}

fn best_power(
    operation: &'static str,
    recordings: &[PowerRecording],
    duration_ms: i64,
) -> Result<PeakPowerResult, ThresholdError> {
    if duration_ms == 1000
        && !recordings.iter().any(|recording| recording.interval_ms > 0 && recording.interval_ms <= 1000)
    {
        return Err(ThresholdError::new(operation, "no recording in the window has an interval of 1 s or shorter"));
    }
    let mut best: Option<(f64, usize, i64)> = None;
    let mut sorted_recordings = Vec::with_capacity(recordings.len());
    for (index, recording) in recordings.iter().enumerate() {
        let sorted = sorted_readings(&recording.readings);
        if recording.interval_ms > 0 {
            for &(start, _) in &sorted {
                if let Some(integral) = covered_integral(&sorted, recording.interval_ms, start, start + duration_ms) {
                    let mean = integral / (duration_ms as f64 / 1000.0);
                    if best.is_none_or(|(value, _, _)| mean > value) {
                        best = Some((mean, index, start));
                    }
                }
            }
        }
        sorted_recordings.push(sorted);
    }
    let (peak, index, start) = best.ok_or_else(|| {
        ThresholdError::new(operation, format!("no fully covered {}-second effort in the window", duration_ms / 1000))
    })?;
    let end = start + duration_ms;
    let readings_around_best = sorted_recordings[index]
        .iter()
        .copied()
        .filter(|reading| reading.0 >= start - 5000 && reading.0 < end + 5000)
        .map(TimedReading::from)
        .collect();
    Ok(PeakPowerResult {
        operation: operation.to_string(),
        peak_power: round4(peak),
        recording_index: index as u64,
        start_offset_ms: start,
        end_offset_ms: end,
        readings_around_best,
    })
}

/// `best_1_second_power`: the highest 1-second mean power in the recordings.
pub fn best_1_second_power(recordings: &[PowerRecording]) -> Result<PeakPowerResult, ThresholdError> {
    best_power(BEST_1_SECOND_POWER, recordings, 1000)
}

/// `best_5_second_power`: the highest 5-second mean power in the recordings.
pub fn best_5_second_power(recordings: &[PowerRecording]) -> Result<PeakPowerResult, ThresholdError> {
    best_power(BEST_5_SECOND_POWER, recordings, 5000)
}

// ---------------------------------------------------------------------------
// Maximum heart rate
// ---------------------------------------------------------------------------

/// The result of `age_formula_208_minus_0_7_age` (maximum heart-rate study 8.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct AgeFormulaResult {
    /// The operation that made this result: always `age_formula_208_minus_0_7_age`.
    pub operation: String,
    /// The estimated maximum heart rate in beats per minute:
    /// 208 − 0.7 × age, rounded half up to a whole number.
    pub maximum_heart_rate_bpm: i64,
    /// The age used, in years: the estimate's year minus the birth year. It
    /// can be one year high, because only the years are compared.
    pub age_years: i64,
    /// How far the formula is typically off, in beats per minute.
    /// Always 10.
    pub typical_error_bpm: i64,
}

/// Why the age formula gave no value. `reason` is `missing` (with
/// `missing: ["birth_year"]`) or `age_outside_source_range`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgeFormulaRefusal {
    /// The operation that refused: always `age_formula_208_minus_0_7_age`.
    pub operation: &'static str,
    /// Why there is no value: `missing` when the birth year is absent, or
    /// `age_outside_source_range` when the age is outside 18 to 80.
    pub reason: &'static str,
    /// The inputs that were absent: `["birth_year"]` when `reason` is
    /// `missing`. Empty otherwise.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<&'static str>,
    /// The age in years, when it is outside 18 to 80. Absent when the birth
    /// year is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub age_years: Option<i64>,
    /// A plain sentence that says why there is no value.
    pub message: String,
}

/// `age_formula_208_minus_0_7_age`: age is the estimate's year minus
/// `birth_year`; `tenths = 2080 − 7 × age`; `bpm = (tenths + 5) div 10`.
pub fn age_formula_208_minus_0_7_age(
    birth_year: Option<i32>,
    estimate_year: i32,
) -> Result<AgeFormulaResult, AgeFormulaRefusal> {
    let operation = AGE_FORMULA_208_MINUS_0_7_AGE;
    let Some(birth_year) = birth_year else {
        return Err(AgeFormulaRefusal {
            operation,
            reason: "missing",
            missing: vec!["birth_year"],
            age_years: None,
            message: "needs birth_year in the athlete profile".to_string(),
        });
    };
    let age = i64::from(estimate_year) - i64::from(birth_year);
    if !(18..=80).contains(&age) {
        return Err(AgeFormulaRefusal {
            operation,
            reason: "age_outside_source_range",
            missing: Vec::new(),
            age_years: Some(age),
            message: format!("the formula is for ages 18 to 80; the age is {age}"),
        });
    }
    let tenths = 2080 - 7 * age;
    Ok(AgeFormulaResult {
        operation: operation.to_string(),
        maximum_heart_rate_bpm: (tenths + 5).div_euclid(10),
        age_years: age,
        typical_error_bpm: 10,
    })
}

/// One heart-rate recording for `highest_heart_rate_held_5_s`. Offsets are
/// milliseconds into the workout. `step_rate` is empty when the workout has
/// no step-rate recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeartRateRecording {
    /// The ID of the workout record the readings belong to.
    pub workout: String,
    /// The ID of the record that holds the heart-rate readings: a device
    /// recording, or the workout itself when the readings are stored on it.
    pub recording: String,
    /// When the workout started, in milliseconds since 1970-01-01 UTC. When two
    /// workouts hold the same highest value, the one that started later is
    /// reported.
    pub workout_start_ms: i64,
    /// The workout's start date in the athlete's time zone.
    #[serde(serialize_with = "serialize_date")]
    pub workout_date: NaiveDate,
    /// The workout's sport, such as `running`. The step-rate check runs only
    /// for `running`.
    pub sport: String,
    /// The heart-rate readings, each as `(offset_ms, bpm)`. Readings below 30
    /// or above 250 beats per minute are ignored.
    pub heart_rate: Vec<(i64, f64)>,
    /// The step-rate readings, each as `(offset_ms, steps per minute)`. Empty
    /// when the workout has no step-rate recording.
    pub step_rate: Vec<(i64, f64)>,
}

/// Where the held value was found.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HeldHeartRateFound {
    /// The ID of the workout the held value came from.
    pub workout: String,
    /// The ID of the record that holds those heart-rate readings: a device
    /// recording, or the workout itself when the readings are stored on it.
    pub recording: String,
    /// Seconds into the workout at the start of the run.
    pub time_s: f64,
    /// The workout's sport, such as `running`.
    pub sport: String,
}

/// A run left out because it matched the step rate.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ExcludedRun {
    /// The ID of the workout the run was in.
    pub workout: String,
    /// Seconds into the workout at the start of the run.
    pub time_s: f64,
    /// The run's held value in beats per minute: its lowest reading.
    pub value_bpm: f64,
    /// Why the run was left out: always `matches_step_rate`. Every reading in
    /// the run was within 2 of the nearest step-rate reading, so the watch was
    /// probably counting steps.
    pub reason: String,
}

/// The result of `highest_heart_rate_held_5_s` (maximum heart-rate study 8.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HeldHeartRateResult {
    /// The operation that made this result: always `highest_heart_rate_held_5_s`.
    pub operation: String,
    /// The highest heart rate held for 5 seconds, in beats per minute.
    /// The true maximum is at least this value. Absent when no value held
    /// for 5 seconds was found.
    pub maximum_heart_rate_bpm: Option<f64>,
    /// True when `maximum_heart_rate_bpm` is present. A held value is a lower
    /// bound, because ordinary sessions rarely reach the true maximum.
    pub lower_bound: bool,
    /// Where the held value was found. Absent when there is no held value.
    pub found_in: Option<HeldHeartRateFound>,
    /// The highest single heart-rate reading in the workouts read, in beats per
    /// minute. Readings below 30 or above 250 are ignored. Absent when there
    /// were no readings.
    pub highest_single_reading_bpm: Option<f64>,
    /// The number of distinct workouts in the window, and of the chosen sport
    /// when one was given, whose heart-rate readings were read.
    pub workouts_read: u64,
    /// The number of those workouts with at least one value held for 5
    /// seconds that was not left out for matching the step rate.
    pub workouts_with_runs: u64,
    /// Runs left out because they matched the step rate.
    pub excluded: Vec<ExcludedRun>,
    /// What the estimate lacked: `["held_heart_rate_readings"]` when no value
    /// was held for 5 seconds. Empty when a value was found.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// The first day of the window, `YYYY-MM-DD`: 365 days before `period_end`.
    pub period_start: String,
    /// The last day of the window, `YYYY-MM-DD`: the date the estimate is for.
    pub period_end: String,
}

const HOLD_MS: i64 = 5000;
const LARGEST_GAP_MS: i64 = 5000;
const LOWEST_BPM: f64 = 30.0;
const HIGHEST_BPM: f64 = 250.0;
const STEP_RATE_MATCH: f64 = 2.0;
const STEP_RATE_NEAREST_MS: i64 = 2000;

/// The step-rate reading nearest in time to `at_ms`, within 2 s. The earlier
/// reading wins a tie.
fn nearest_step_rate(step_rate: &[(i64, f64)], at_ms: i64) -> Option<f64> {
    let after = step_rate.partition_point(|reading| reading.0 < at_ms);
    let candidates = [after.checked_sub(1).and_then(|index| step_rate.get(index)), step_rate.get(after)];
    let mut nearest: Option<(i64, f64)> = None;
    for &(at, value) in candidates.into_iter().flatten() {
        let distance = (at - at_ms).abs();
        if distance <= STEP_RATE_NEAREST_MS && nearest.is_none_or(|(best, _)| distance < best) {
            nearest = Some((distance, value));
        }
    }
    nearest.map(|(_, value)| value)
}

/// `highest_heart_rate_held_5_s`: the highest value held for 5 s across the
/// recordings of workouts that start from `date − 365 days` through `date`.
/// `sport`, when given, keeps only workouts of that sport.
pub fn highest_heart_rate_held_5_s(
    date: NaiveDate,
    sport: Option<&str>,
    recordings: &[HeartRateRecording],
) -> HeldHeartRateResult {
    let period_start = date.checked_sub_days(Days::new(365)).unwrap_or(NaiveDate::MIN);
    let mut workouts_read: Vec<&str> = Vec::new();
    let mut workouts_with_runs: Vec<&str> = Vec::new();
    let mut highest_single: Option<f64> = None;
    let mut excluded = Vec::new();
    // (held value, workout start, found)
    let mut best: Option<(f64, i64, HeldHeartRateFound)> = None;
    for recording in recordings {
        if recording.workout_date < period_start || recording.workout_date > date {
            continue;
        }
        if sport.is_some_and(|wanted| wanted != recording.sport) {
            continue;
        }
        if !workouts_read.contains(&recording.workout.as_str()) {
            workouts_read.push(&recording.workout);
        }
        let readings: Vec<(i64, f64)> = sorted_readings(&recording.heart_rate)
            .into_iter()
            .filter(|reading| (LOWEST_BPM..=HIGHEST_BPM).contains(&reading.1))
            .collect();
        for &(_, value) in &readings {
            if highest_single.is_none_or(|top| value > top) {
                highest_single = Some(value);
            }
        }
        let step_rate = sorted_readings(&recording.step_rate);
        let check_cadence = recording.sport == "running" && !step_rate.is_empty();
        let mut recording_best: Option<(f64, i64)> = None;
        for k in 0..readings.len() {
            let start = readings[k].0;
            let Some(offset) = readings[k + 1..].iter().position(|reading| reading.0 - start >= HOLD_MS) else {
                continue;
            };
            let run = &readings[k..=k + 1 + offset];
            if run.windows(2).any(|pair| pair[1].0 - pair[0].0 > LARGEST_GAP_MS) {
                continue;
            }
            let held = run.iter().map(|reading| reading.1).fold(f64::INFINITY, f64::min);
            if check_cadence
                && run.iter().all(|&(at, bpm)| {
                    nearest_step_rate(&step_rate, at).is_some_and(|steps| (bpm - steps).abs() <= STEP_RATE_MATCH)
                })
            {
                excluded.push(ExcludedRun {
                    workout: recording.workout.clone(),
                    time_s: start as f64 / 1000.0,
                    value_bpm: held,
                    reason: "matches_step_rate".to_string(),
                });
                continue;
            }
            if recording_best.is_none_or(|(value, _)| held > value) {
                recording_best = Some((held, start));
            }
        }
        let Some((held, start)) = recording_best else {
            continue;
        };
        if !workouts_with_runs.contains(&recording.workout.as_str()) {
            workouts_with_runs.push(&recording.workout);
        }
        let better = best.as_ref().is_none_or(|(value, workout_start, _)| {
            held > *value || (held == *value && recording.workout_start_ms > *workout_start)
        });
        if better {
            best = Some((
                held,
                recording.workout_start_ms,
                HeldHeartRateFound {
                    workout: recording.workout.clone(),
                    recording: recording.recording.clone(),
                    time_s: start as f64 / 1000.0,
                    sport: recording.sport.clone(),
                },
            ));
        }
    }
    let (maximum, found_in) = match best {
        Some((value, _, found)) => (Some(value), Some(found)),
        None => (None, None),
    };
    HeldHeartRateResult {
        operation: HIGHEST_HEART_RATE_HELD_5_S.to_string(),
        lower_bound: maximum.is_some(),
        missing: if maximum.is_none() { vec!["held_heart_rate_readings".to_string()] } else { Vec::new() },
        maximum_heart_rate_bpm: maximum,
        found_in,
        highest_single_reading_bpm: highest_single,
        workouts_read: workouts_read.len() as u64,
        workouts_with_runs: workouts_with_runs.len() as u64,
        excluded,
        period_start: period_start.format("%Y-%m-%d").to_string(),
        period_end: date.format("%Y-%m-%d").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn efforts(pairs: &[(f64, f64)]) -> Vec<BestEffort> {
        pairs.iter().map(|&(duration_s, mean)| BestEffort { duration_s, mean }).collect()
    }

    fn main_study_power() -> Vec<BestEffort> {
        efforts(&[(180.0, 360.0), (420.0, 298.0), (720.0, 278.0), (1200.0, 266.0)])
    }

    fn main_study_speed() -> Vec<BestEffort> {
        efforts(&[(180.0, 5.0), (420.0, 4.5), (720.0, 4.3), (1200.0, 4.2)])
    }

    /// Ten equal 1-second readings per 10-second block, from offset 0.
    fn blocks(values: &[f64]) -> Vec<(i64, f64)> {
        let mut readings = Vec::new();
        for (block, value) in values.iter().enumerate() {
            for second in 0..10 {
                readings.push((((block * 10 + second) * 1000) as i64, *value));
            }
        }
        readings
    }

    fn seconds(values: &[f64]) -> Vec<(i64, f64)> {
        values.iter().enumerate().map(|(index, value)| ((index * 1000) as i64, *value)).collect()
    }

    // Main study 7.1.
    #[test]
    fn critical_power_linear_work_time_acceptable_fit() {
        let result = critical_power_linear_work_time(&main_study_power()).unwrap();
        assert_eq!(result.threshold_power, 249.3354);
        assert_eq!(result.work_capacity_above_threshold, 20.2487);
        assert_eq!(result.threshold_power_standard_error, 0.5570);
        assert_eq!(result.threshold_power_standard_error_pct, 0.2234);
        assert_eq!(result.work_capacity_above_threshold_standard_error, 0.4100);
        assert_eq!(result.work_capacity_above_threshold_standard_error_pct, 2.0247);
        assert!(result.fit_acceptable);
        assert_eq!(result.iterations, None);
    }

    // Main study 7.2.
    #[test]
    fn critical_power_linear_work_time_fit_not_acceptable() {
        let input = efforts(&[(180.0, 360.0), (420.0, 298.0), (720.0, 262.0), (1200.0, 250.0)]);
        let result = critical_power_linear_work_time(&input).unwrap();
        assert_eq!(result.threshold_power, 228.6646);
        assert_eq!(result.work_capacity_above_threshold, 25.5913);
        assert_eq!(result.threshold_power_standard_error_pct, 1.7608);
        assert_eq!(result.work_capacity_above_threshold_standard_error_pct, 11.5806);
        assert!(!result.fit_acceptable);
        assert_eq!(round4(249.3354 - result.threshold_power), 20.6708);
    }

    // Main study 7.3.
    #[test]
    fn critical_power_refused_without_a_long_effort() {
        let input = efforts(&[(180.0, 360.0), (300.0, 320.0), (420.0, 298.0)]);
        let error = critical_power_linear_work_time(&input).unwrap_err();
        assert_eq!(error.message, "needs a best effort of 720 s or longer");
    }

    // Main study 7.4.
    #[test]
    fn fraction_of_best_20_minute_power_example() {
        let result = fraction_of_best_20_minute_power(Some(266.0), 0.95).unwrap();
        assert_eq!(result.threshold_power, 252.7);
        assert_eq!(result.best_20_minute_power, 266.0);
        assert_eq!(round4(result.threshold_power - 249.3354), 3.3646);
    }

    // Main study 7.5.
    #[test]
    fn critical_speed_linear_distance_time_example() {
        let result = critical_speed_linear_distance_time(&main_study_speed()).unwrap();
        assert_eq!(result.threshold_speed, 4.0537);
        assert_eq!(result.distance_above_threshold, 177.6522);
        assert_eq!(result.threshold_speed_standard_error, 0.0115);
        assert_eq!(result.threshold_speed_standard_error_pct, 0.2843);
        assert_eq!(result.distance_above_threshold_standard_error, 8.4826);
        assert_eq!(result.distance_above_threshold_standard_error_pct, 4.7749);
        assert!(result.fit_acceptable);
    }

    // Supplement 4.1.
    #[test]
    fn critical_power_linear_inverse_time_example() {
        let result = critical_power_linear_inverse_time(&main_study_power()).unwrap();
        assert_eq!(result.threshold_power, 250.1873);
        assert_eq!(result.work_capacity_above_threshold, 19.8106);
        assert_eq!(result.threshold_power_standard_error, 0.6202);
        assert_eq!(result.threshold_power_standard_error_pct, 0.2479);
        assert_eq!(result.work_capacity_above_threshold_standard_error, 0.1982);
        assert_eq!(result.work_capacity_above_threshold_standard_error_pct, 1.0005);
        assert!(result.fit_acceptable);
        assert_eq!(round4(result.threshold_power - 249.3354), 0.8519);
    }

    // Supplement 4.2.
    #[test]
    fn critical_power_hyperbolic_example() {
        let result = critical_power_hyperbolic(&main_study_power()).unwrap();
        assert_eq!(round_to(result.start_threshold.unwrap(), 8), 249.33540373);
        assert_eq!(round_to(result.start_capacity.unwrap(), 8), 20248.69565217);
        assert_eq!(result.threshold_power, 248.5715);
        assert_eq!(result.work_capacity_above_threshold, 20.9516);
        assert_eq!(result.threshold_power_standard_error, 0.4215);
        assert_eq!(result.threshold_power_standard_error_pct, 0.1696);
        assert_eq!(result.work_capacity_above_threshold_standard_error, 0.4416);
        assert_eq!(result.work_capacity_above_threshold_standard_error_pct, 2.1077);
        assert!(result.fit_acceptable);
        assert_eq!(result.iterations, Some(6));
        assert_eq!(result.sum_of_squares, Some(148.8867));
    }

    // Supplement 4.2: the parameters after iteration 1.
    #[test]
    fn critical_power_hyperbolic_first_iteration() {
        let sorted = main_study_power();
        let start = linear_work_time(&sorted);
        let model = Hyperbolic {
            times: sorted.iter().map(|effort| effort.duration_s).collect(),
            means: sorted.iter().map(|effort| effort.mean).collect(),
            lowest_mean: 266.0,
        };
        let (a, g) = normal_equations(&model, &[start.threshold, start.capacity]);
        let delta = step(&a, &g).unwrap();
        let after = [start.threshold + delta[0], start.capacity + delta[1]];
        assert!(model.in_bounds(&after));
        assert!(sum_of_squares(&model, &after) <= sum_of_squares(&model, &[start.threshold, start.capacity]));
        assert_eq!(round_to(after[0], 8), 248.58427778);
        assert_eq!(round_to(after[1], 8), 20943.73206163);
    }

    fn round_to(value: f64, places: i32) -> f64 {
        let factor = 10f64.powi(places);
        (value * factor).round() / factor
    }

    // Supplement 4.3.
    #[test]
    fn critical_power_three_parameter_example() {
        let input =
            efforts(&[(30.0, 720.0), (60.0, 540.0), (180.0, 360.0), (420.0, 298.0), (720.0, 278.0), (1200.0, 266.0)]);
        let result = critical_power_three_parameter(&input).unwrap();
        assert_eq!(round_to(result.start_threshold, 8), 252.74685193);
        assert_eq!(round_to(result.start_capacity, 8), 17275.11940947);
        assert_eq!(round_to(result.start_time_offset, 8), 6.97164905);
        assert_eq!(result.threshold_power, 246.4142);
        assert_eq!(result.work_capacity_above_threshold, 22.8676);
        assert_eq!(result.maximal_power_from_model, 1499.7462);
        assert_eq!(result.time_offset, 18.2454);
        assert_eq!(result.threshold_power_standard_error, 1.1373);
        assert_eq!(result.threshold_power_standard_error_pct, 0.4616);
        assert_eq!(result.work_capacity_above_threshold_standard_error, 0.3618);
        assert_eq!(result.work_capacity_above_threshold_standard_error_pct, 1.5822);
        assert_eq!(result.time_offset_standard_error, 0.7367);
        assert_eq!(result.time_offset_standard_error_pct, 4.0377);
        assert_eq!(result.maximal_power_from_model_standard_error, 32.3048);
        assert!(result.fit_acceptable);
        // The supplement prints 6. The stated stopping rule stops at 5: the
        // largest relative change at iteration 5 is about 2e-16, and at
        // iteration 4 about 7e-7. Reported to the maintainer; not changed.
        assert_eq!(result.iterations, 5);
        assert_eq!(result.sum_of_squares, 6.4324);
        assert_eq!(round4(249.3354 - result.threshold_power), 2.9212);
        assert_eq!(round4(result.work_capacity_above_threshold - 20.2487), 2.6189);
    }

    // Supplement 4.3, refused example.
    #[test]
    fn critical_power_three_parameter_refuses_when_short_efforts_do_not_bend() {
        let input =
            efforts(&[(30.0, 900.0), (60.0, 560.0), (180.0, 360.0), (420.0, 298.0), (720.0, 278.0), (1200.0, 266.0)]);
        let error = critical_power_three_parameter(&input).unwrap_err();
        assert!(error.message.starts_with("the fit did not converge: no accepted step"), "{}", error.message);
        assert!(error.message.ends_with(BEND_HINT), "{}", error.message);
    }

    // Supplement 5.
    #[test]
    fn fraction_of_best_8_minute_power_example() {
        let result = fraction_of_best_8_minute_power(Some(292.0), 0.90).unwrap();
        assert_eq!(result.threshold_power, 262.8);
        assert_eq!(result.best_8_minute_power, 292.0);
    }

    #[test]
    fn fraction_rules_refuse_without_an_effort() {
        let error = fraction_of_best_20_minute_power(None, 0.95).unwrap_err();
        assert_eq!(error.message, "no fully covered 1200-second effort in the window");
        let error = fraction_of_best_8_minute_power(None, 0.90).unwrap_err();
        assert_eq!(error.message, "no fully covered 480-second effort in the window");
    }

    const CYCLING_BLOCKS: [f64; 18] = [
        780.0, 700.0, 610.0, 530.0, 470.0, 420.0, 380.0, 350.0, 330.0, 315.0, 305.0, 298.0, 293.0, 290.0, 289.0, 288.0,
        287.0, 286.0,
    ];

    // Supplement 6.2.
    #[test]
    fn three_minute_cycling_test_example() {
        let readings = blocks(&CYCLING_BLOCKS);
        let sorted = sorted_readings(&readings);
        assert_eq!(covered_integral(&sorted, 1000, 0, 150_000), Some(63_600.0));
        assert_eq!(covered_integral(&sorted, 1000, 150_000, 180_000), Some(8_610.0));
        let result = three_minute_all_out_cycling_test(&readings, 1000, "constant_cadence").unwrap();
        assert_eq!(result.threshold_power, 287.0);
        assert_eq!(result.work_capacity_above_threshold, 20.55);
        assert_eq!(result.mean_power_first_150_s, 424.0);
        assert_eq!(result.mean_power_180_s, 401.1667);
        assert_eq!(result.highest_reading_time_s, 0.0);
        assert_eq!(result.mean_first_30_s, 696.6667);
        assert_eq!(result.end_test_ratio, 2.4274);
    }

    #[test]
    fn three_minute_tests_refuse_gaps_slow_intervals_and_pacing() {
        let mut readings = blocks(&CYCLING_BLOCKS);
        readings.retain(|reading| reading.0 != 165_000);
        let error = three_minute_all_out_cycling_test(&readings, 1000, "free").unwrap_err();
        assert_eq!(error.message, "the power readings do not cover the whole 180 s");
        let error = three_minute_all_out_cycling_test(&blocks(&CYCLING_BLOCKS), 2000, "free").unwrap_err();
        assert_eq!(error.message, "the recording interval is longer than 1 s");
        let error = three_minute_all_out_cycling_test(&blocks(&CYCLING_BLOCKS), 1000, "gears").unwrap_err();
        assert!(error.message.starts_with("resistance_mode must be"));
        let paced = blocks(&[280.0; 18]);
        let error = three_minute_all_out_rowing_test(&paced, 1000).unwrap_err();
        assert!(error.message.contains("not higher than the end-test power"));
    }

    // Supplement 6.3.
    #[test]
    fn three_minute_rowing_test_example() {
        let readings = blocks(&[
            620.0, 560.0, 500.0, 450.0, 410.0, 380.0, 355.0, 335.0, 320.0, 310.0, 300.0, 295.0, 290.0, 288.0, 286.0,
            284.0, 283.0, 282.0,
        ]);
        let result = three_minute_all_out_rowing_test(&readings, 1000).unwrap();
        assert_eq!(result.threshold_power, 283.0);
        assert_eq!(result.work_above_end_test_power, 14.54);
        assert_eq!(result.mean_power_first_150_s, 379.9333);
        assert_eq!(result.end_test_ratio, 1.9788);
    }

    /// 1-second distance readings along straight lines through the given
    /// `(second, metres)` points.
    fn distance_through(points: &[(i64, f64)]) -> Vec<(i64, f64)> {
        let mut readings = vec![(0, points[0].1)];
        for pair in points.windows(2) {
            let ((s_a, d_a), (s_b, d_b)) = (pair[0], pair[1]);
            for second in s_a + 1..=s_b {
                let distance =
                    if second == s_b { d_b } else { d_a + (d_b - d_a) * ((second - s_a) as f64 / (s_b - s_a) as f64) };
                readings.push((second * 1000, distance));
            }
        }
        readings
    }

    // Supplement 6.4.
    #[test]
    fn three_minute_running_test_example() {
        let readings = distance_through(&[(0, 0.0), (150, 822.0), (180, 949.0)]);
        let result = three_minute_all_out_running_test(&readings, 1000).unwrap();
        assert_eq!(result.threshold_speed, 4.2333);
        assert_eq!(result.distance_above_threshold, 187.0);
        assert_eq!(result.mean_speed_first_150_s, 5.48);
    }

    #[test]
    fn three_minute_running_test_interpolates_and_refuses_without_distance() {
        // A reading falls exactly at 150 s. After it the readings are half a
        // second off the whole seconds, so d(30) and d(180) are interpolated
        // and the test start lies between two readings.
        let mut readings: Vec<(i64, f64)> =
            (-1..=150).map(|second| (second * 1000 + 500, (second * 1000 + 500) as f64 * 0.00548)).collect();
        readings.insert(151, (150_000, 822.0));
        readings.truncate(151 + 1);
        readings.extend((150..=180).map(|second| {
            let at = second * 1000 + 500;
            (at, 822.0 + (at - 150_000) as f64 * 127.0 / 30_000.0)
        }));
        let result = three_minute_all_out_running_test(&readings, 1000).unwrap();
        assert_eq!(result.threshold_speed, 4.2333);
        assert_eq!(result.distance_above_threshold, 187.0);
        let error = three_minute_all_out_running_test(&[], 1000).unwrap_err();
        assert_eq!(error.message, "needs a distance recording");
    }

    // Supplement 7.2.
    #[test]
    fn critical_speed_linear_inverse_time_example() {
        let result = critical_speed_linear_inverse_time(&main_study_speed()).unwrap();
        assert_eq!(result.threshold_speed, 4.0722);
        assert_eq!(result.distance_above_threshold, 168.4556);
        assert_eq!(result.threshold_speed_standard_error, 0.0189);
        assert_eq!(result.threshold_speed_standard_error_pct, 0.4642);
        assert_eq!(result.distance_above_threshold_standard_error, 6.0414);
        assert_eq!(result.distance_above_threshold_standard_error_pct, 3.5864);
        assert!(result.fit_acceptable);
    }

    // Supplement 7.3.
    #[test]
    fn critical_speed_hyperbolic_example() {
        let result = critical_speed_hyperbolic(&main_study_speed()).unwrap();
        assert_eq!(round_to(result.start_threshold.unwrap(), 8), 4.05372671);
        assert_eq!(round_to(result.start_capacity.unwrap(), 8), 177.65217391);
        assert_eq!(result.threshold_speed, 4.0466);
        assert_eq!(result.distance_above_threshold, 184.0011);
        assert_eq!(result.threshold_speed_standard_error, 0.0062);
        assert_eq!(result.threshold_speed_standard_error_pct, 0.1535);
        assert_eq!(result.distance_above_threshold_standard_error, 6.4993);
        assert_eq!(result.distance_above_threshold_standard_error_pct, 3.5322);
        assert!(result.fit_acceptable);
        assert_eq!(result.iterations, Some(5));
        assert_eq!(result.sum_of_squares, Some(407.4455));
    }

    // Supplement 7.4.
    #[test]
    fn critical_speed_three_parameter_example() {
        let input = efforts(&[(30.0, 7.2), (60.0, 6.3), (180.0, 5.0), (420.0, 4.5), (720.0, 4.3), (1200.0, 4.2)]);
        let result = critical_speed_three_parameter(&input).unwrap();
        assert_eq!(round_to(result.start_threshold, 8), 4.10178029);
        assert_eq!(round_to(result.start_capacity, 8), 135.72557534);
        assert_eq!(round_to(result.start_time_offset, 8), 13.80760175);
        assert_eq!(result.threshold_speed, 3.9988);
        assert_eq!(result.distance_above_threshold, 230.3592);
        assert_eq!(result.maximal_speed_from_model, 9.5287);
        assert_eq!(result.time_offset, 41.6574);
        assert_eq!(result.threshold_speed_standard_error, 0.0292);
        assert_eq!(result.threshold_speed_standard_error_pct, 0.7314);
        assert_eq!(result.distance_above_threshold_standard_error, 12.7192);
        assert_eq!(result.distance_above_threshold_standard_error_pct, 5.5215);
        assert_eq!(result.time_offset_standard_error, 3.7496);
        assert_eq!(result.time_offset_standard_error_pct, 9.001);
        assert_eq!(result.maximal_speed_from_model_standard_error, 0.227);
        assert!(result.fit_acceptable);
        assert_eq!(result.iterations, 9);
        assert_eq!(result.sum_of_squares, 0.0031);
    }

    // Supplement 8.1.
    #[test]
    fn critical_swim_speed_example() {
        let swim_400 = Swim { distance_m: 400.0, elapsed_s: 330.0, start_ms: 0 };
        let swim_200 = Swim { distance_m: 200.0, elapsed_s: 155.0, start_ms: 1_000_000 };
        let result = critical_swim_speed_400_and_200_m(swim_400, swim_200).unwrap();
        assert_eq!(result.threshold_speed, 1.1429);
        assert_eq!(result.distance_above_threshold, 22.8571);
        assert_eq!(result.time_400_m, 330.0);
        assert_eq!(result.time_200_m, 155.0);
    }

    #[test]
    fn critical_swim_speed_refusals() {
        let swim_400 = Swim { distance_m: 400.0, elapsed_s: 330.0, start_ms: 0 };
        let swim_200 = Swim { distance_m: 200.0, elapsed_s: 155.0, start_ms: 0 };
        let short = Swim { distance_m: 375.0, ..swim_400 };
        let error = critical_swim_speed_400_and_200_m(short, swim_200).unwrap_err();
        assert_eq!(error.message, "the 400 m swim is 375 m, not exactly 400 m");
        let fast = Swim { elapsed_s: 310.0, ..swim_400 };
        let error = critical_swim_speed_400_and_200_m(fast, swim_200).unwrap_err();
        assert!(error.message.starts_with("the 400 m time is not more than twice"));
        let late = Swim { start_ms: 7 * DAY_MS + 1, ..swim_200 };
        let error = critical_swim_speed_400_and_200_m(swim_400, late).unwrap_err();
        assert_eq!(error.message, "the two swims are more than 7 days apart");
        let week = Swim { start_ms: 7 * DAY_MS, ..swim_200 };
        assert!(critical_swim_speed_400_and_200_m(swim_400, week).is_ok());
    }

    // Supplement 8.2.
    #[test]
    fn thirty_minute_running_time_trial_example() {
        let distance: Vec<(i64, f64)> = (0..=1800).map(|second| (second * 1000, second as f64 * 4.4)).collect();
        let mut heart_rate = Vec::new();
        for (block, bpm) in [158.0, 164.0, 166.0, 167.0, 168.0, 170.0].iter().enumerate() {
            for second in 0..300 {
                heart_rate.push((((block * 300 + second) * 1000) as i64, *bpm));
            }
        }
        let result = thirty_minute_running_time_trial(&distance, 1000, &heart_rate, 1000).unwrap();
        assert_eq!(result.threshold_speed, 4.4);
        assert_eq!(result.threshold_heart_rate, 165.5);
        assert_eq!(result.distance_30_min, 7920.0);
        assert_eq!(result.heart_rate_first_10_min, 161.0);
        assert_eq!(result.heart_rate_last_20_min, 167.75);

        let mut gapped = heart_rate.clone();
        gapped.retain(|reading| reading.0 != 900_000);
        let error = thirty_minute_running_time_trial(&distance, 1000, &gapped, 1000).unwrap_err();
        assert_eq!(error.message, "the heart-rate readings do not cover the whole 1800 s");
        let error = thirty_minute_running_time_trial(&distance[..1700], 1000, &heart_rate, 1000).unwrap_err();
        assert_eq!(error.message, "the distance readings do not cover the whole 1800 s");
    }

    // Supplement 9.1.
    #[test]
    fn best_power_example() {
        let readings =
            seconds(&[300.0, 320.0, 900.0, 1180.0, 1250.0, 1210.0, 1120.0, 1010.0, 850.0, 400.0, 350.0, 300.0]);
        let recordings = [
            PowerRecording { readings: seconds(&[200.0; 30]), interval_ms: 1000 },
            PowerRecording { readings, interval_ms: 1000 },
        ];
        let one = best_1_second_power(&recordings).unwrap();
        assert_eq!(one.peak_power, 1250.0);
        assert_eq!(one.recording_index, 1);
        let five = best_5_second_power(&recordings).unwrap();
        assert_eq!(five.peak_power, 1154.0);
        assert_eq!((five.start_offset_ms, five.end_offset_ms), (3000, 8000));
        assert_eq!(five.readings_around_best.first(), Some(&TimedReading::from((0, 300.0))));
        assert_eq!(five.readings_around_best.last(), Some(&TimedReading::from((11_000, 300.0))));
    }

    #[test]
    fn best_power_refusals() {
        let slow = [PowerRecording { readings: vec![(0, 500.0), (2000, 600.0), (4000, 550.0)], interval_ms: 2000 }];
        let error = best_1_second_power(&slow).unwrap_err();
        assert_eq!(error.message, "no recording in the window has an interval of 1 s or shorter");
        let short = [PowerRecording { readings: seconds(&[500.0; 4]), interval_ms: 1000 }];
        let error = best_5_second_power(&short).unwrap_err();
        assert_eq!(error.message, "no fully covered 5-second effort in the window");
    }

    // Maximum heart-rate study 9.1.
    #[test]
    fn age_formula_examples() {
        let a = age_formula_208_minus_0_7_age(Some(1990), 2026).unwrap();
        assert_eq!((a.maximum_heart_rate_bpm, a.age_years, a.typical_error_bpm), (183, 36, 10));
        let b = age_formula_208_minus_0_7_age(Some(1991), 2026).unwrap();
        assert_eq!((b.maximum_heart_rate_bpm, b.age_years), (184, 35));
        let c = age_formula_208_minus_0_7_age(None, 2026).unwrap_err();
        assert_eq!((c.reason, c.missing.clone()), ("missing", vec!["birth_year"]));
        let d = age_formula_208_minus_0_7_age(Some(2009), 2026).unwrap_err();
        assert_eq!((d.reason, d.age_years), ("age_outside_source_range", Some(17)));
        let e = age_formula_208_minus_0_7_age(Some(1946), 2026).unwrap();
        assert_eq!((e.maximum_heart_rate_bpm, e.age_years), (152, 80));
        let f = age_formula_208_minus_0_7_age(Some(1945), 2026).unwrap_err();
        assert_eq!((f.reason, f.age_years), ("age_outside_source_range", Some(81)));
    }

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn heart_rate_recording(
        workout: &str,
        day: &str,
        start_ms: i64,
        heart_rate: Vec<(i64, f64)>,
        step_rate: Vec<(i64, f64)>,
    ) -> HeartRateRecording {
        HeartRateRecording {
            workout: workout.to_string(),
            recording: format!("{workout}-heart-rate"),
            workout_start_ms: start_ms,
            workout_date: date(day),
            sport: "running".to_string(),
            heart_rate,
            step_rate,
        }
    }

    fn held_heart_rate_workouts() -> Vec<HeartRateRecording> {
        let workout_1 = heart_rate_recording(
            "workout-1",
            "2026-10-01",
            1,
            seconds(&[170.0, 172.0, 175.0, 201.0, 176.0, 178.0, 180.0, 181.0, 182.0, 182.0, 181.0, 179.0, 177.0]),
            Vec::new(),
        );
        let mut workout_2_readings: Vec<(i64, f64)> = (0..4).map(|second| (second * 1000, 190.0)).collect();
        workout_2_readings.extend((10..16).map(|second| (second * 1000, 185.0)));
        let workout_2 = heart_rate_recording("workout-2", "2026-11-10", 2, workout_2_readings, Vec::new());
        let workout_3 = heart_rate_recording(
            "workout-3",
            "2026-11-20",
            3,
            seconds(&[188.0; 6]),
            seconds(&[188.0, 187.0, 188.0, 189.0, 188.0, 188.0]),
        );
        let workout_4 = heart_rate_recording("workout-4", "2025-06-01", 0, seconds(&[195.0; 10]), Vec::new());
        vec![workout_1, workout_2, workout_3, workout_4]
    }

    // Maximum heart-rate study 9.2.
    #[test]
    fn highest_heart_rate_held_5_s_example() {
        let result = highest_heart_rate_held_5_s(date("2026-11-27"), None, &held_heart_rate_workouts());
        assert_eq!(result.maximum_heart_rate_bpm, Some(185.0));
        assert!(result.lower_bound);
        let found = result.found_in.clone().unwrap();
        assert_eq!((found.workout.as_str(), found.time_s, found.sport.as_str()), ("workout-2", 10.0, "running"));
        assert_eq!(result.highest_single_reading_bpm, Some(201.0));
        assert_eq!(result.workouts_read, 3);
        assert_eq!(result.workouts_with_runs, 2);
        assert_eq!(
            result.excluded,
            vec![ExcludedRun {
                workout: "workout-3".to_string(),
                time_s: 0.0,
                value_bpm: 188.0,
                reason: "matches_step_rate".to_string(),
            }]
        );
        assert_eq!(result.period_start, "2025-11-27");
        assert_eq!(result.period_end, "2026-11-27");
        assert!(result.missing.is_empty());
    }

    #[test]
    fn highest_heart_rate_held_5_s_without_workout_2() {
        let mut workouts = held_heart_rate_workouts();
        workouts.remove(1);
        let result = highest_heart_rate_held_5_s(date("2026-11-27"), None, &workouts);
        assert_eq!(result.maximum_heart_rate_bpm, Some(179.0));
        assert_eq!(result.found_in.unwrap().time_s, 6.0);
    }

    #[test]
    fn highest_heart_rate_held_5_s_with_only_workouts_3_and_4() {
        let workouts: Vec<HeartRateRecording> = held_heart_rate_workouts().into_iter().skip(2).collect();
        let result = highest_heart_rate_held_5_s(date("2026-11-27"), None, &workouts);
        assert_eq!(result.maximum_heart_rate_bpm, None);
        assert!(!result.lower_bound);
        assert_eq!(result.missing, vec!["held_heart_rate_readings"]);
        assert_eq!(result.excluded.len(), 1);
        assert_eq!(result.workouts_read, 1);
    }

    #[test]
    fn highest_heart_rate_held_5_s_drops_impossible_values_and_breaks_ties_by_latest() {
        let early = heart_rate_recording(
            "early",
            "2026-11-01",
            10,
            seconds(&[260.0, 180.0, 180.0, 180.0, 180.0, 180.0, 180.0]),
            Vec::new(),
        );
        let late = heart_rate_recording("late", "2026-11-02", 20, seconds(&[180.0; 6]), Vec::new());
        let result = highest_heart_rate_held_5_s(date("2026-11-27"), None, &[early, late]);
        assert_eq!(result.highest_single_reading_bpm, Some(180.0));
        assert_eq!(result.found_in.unwrap().workout, "late");
        let cycling = HeartRateRecording { sport: "cycling".to_string(), ..held_heart_rate_workouts().remove(0) };
        let result = highest_heart_rate_held_5_s(date("2026-11-27"), Some("running"), &[cycling]);
        assert_eq!(result.workouts_read, 0);
    }

    // Parameter checks.
    #[test]
    fn duration_checks() {
        assert!(check_durations(CRITICAL_POWER_LINEAR_WORK_TIME, &TWO_PARAMETER_DEFAULT_DURATIONS_S).is_ok());
        assert!(check_durations(CRITICAL_SPEED_THREE_PARAMETER, &THREE_PARAMETER_DEFAULT_DURATIONS_S).is_ok());
        assert!(check_durations(CRITICAL_POWER_HYPERBOLIC, &[180, 420]).is_err());
        assert!(check_durations(CRITICAL_POWER_HYPERBOLIC, &[120, 200, 300, 400, 500, 600, 700]).is_err());
        assert!(check_durations(CRITICAL_POWER_LINEAR_INVERSE_TIME, &[119, 420, 720]).is_err());
        assert!(check_durations(CRITICAL_POWER_LINEAR_INVERSE_TIME, &[180, 420, 1201]).is_err());
        assert!(check_durations(CRITICAL_SPEED_LINEAR_DISTANCE_TIME, &[180, 420, 420]).is_err());
        assert!(check_durations(CRITICAL_POWER_THREE_PARAMETER, &[30, 60, 720]).is_err());
        assert!(check_durations(CRITICAL_POWER_THREE_PARAMETER, &[19, 60, 180, 720]).is_err());
        assert!(check_durations(CRITICAL_POWER_THREE_PARAMETER, &[20, 60, 180, 1200]).is_ok());
        assert!(check_durations(FRACTION_OF_BEST_20_MINUTE_POWER, &[1200]).is_err());
        assert!(check_durations("critical_power_exponential", &[180, 420, 720]).is_err());
        assert_eq!(default_durations_s(CRITICAL_SPEED_HYPERBOLIC), Some(&TWO_PARAMETER_DEFAULT_DURATIONS_S[..]));
        assert_eq!(default_durations_s(BEST_5_SECOND_POWER), None);
    }

    #[test]
    fn window_and_fraction_checks() {
        assert!(check_window_days(CRITICAL_POWER_LINEAR_WORK_TIME, DEFAULT_WINDOW_DAYS).is_ok());
        assert!(check_window_days(CRITICAL_POWER_LINEAR_WORK_TIME, 180).is_ok());
        assert!(check_window_days(CRITICAL_POWER_LINEAR_WORK_TIME, 181).is_err());
        assert!(check_window_days(FRACTION_OF_BEST_8_MINUTE_POWER, 0).is_err());
        assert!(check_window_days(BEST_1_SECOND_POWER, 365).is_ok());
        assert!(check_window_days(BEST_1_SECOND_POWER, 366).is_err());
        assert!(check_window_days(THREE_MINUTE_ALL_OUT_CYCLING_TEST, 90).is_err());
        assert!(check_fraction(FRACTION_OF_BEST_20_MINUTE_POWER, 0.80).is_ok());
        assert!(check_fraction(FRACTION_OF_BEST_20_MINUTE_POWER, 1.00).is_ok());
        assert!(check_fraction(FRACTION_OF_BEST_20_MINUTE_POWER, 0.79).is_err());
        assert!(check_fraction(FRACTION_OF_BEST_8_MINUTE_POWER, 1.01).is_err());
        assert!(check_fraction(CRITICAL_POWER_HYPERBOLIC, 0.9).is_err());
        assert!(fraction_of_best_20_minute_power(Some(266.0), 1.2).is_err());
        assert_eq!(default_fraction(FRACTION_OF_BEST_8_MINUTE_POWER), Some(0.90));
        for mode in RESISTANCE_MODES {
            assert!(check_resistance_mode(mode).is_ok());
        }
    }

    #[test]
    fn sport_and_machine_checks() {
        for operation in THRESHOLD_OPERATIONS {
            assert!(check_sport_machine(operation, "cycling", "unknown").is_err(), "{operation}");
            assert!(check_sport_machine(operation, "running", "unknown").is_err(), "{operation}");
        }
        assert!(check_sport_machine(CRITICAL_POWER_LINEAR_WORK_TIME, "cycling", "stationary_bike").is_ok());
        assert!(check_sport_machine(CRITICAL_POWER_LINEAR_WORK_TIME, "rowing", "rowing_machine").is_err());
        for operation in [
            CRITICAL_POWER_LINEAR_INVERSE_TIME,
            CRITICAL_POWER_HYPERBOLIC,
            CRITICAL_POWER_THREE_PARAMETER,
            BEST_1_SECOND_POWER,
            BEST_5_SECOND_POWER,
        ] {
            assert!(check_sport_machine(operation, "cycling", "none").is_ok());
            assert!(check_sport_machine(operation, "rowing", "rowing_machine").is_ok());
            assert!(check_sport_machine(operation, "rowing", "none").is_err());
        }
        assert!(check_sport_machine(FRACTION_OF_BEST_20_MINUTE_POWER, "rowing", "rowing_machine").is_err());
        assert!(check_sport_machine(FRACTION_OF_BEST_8_MINUTE_POWER, "cycling", "none").is_ok());
        assert!(check_sport_machine(THREE_MINUTE_ALL_OUT_CYCLING_TEST, "cycling", "stationary_bike").is_ok());
        assert!(check_sport_machine(THREE_MINUTE_ALL_OUT_ROWING_TEST, "rowing", "rowing_machine").is_ok());
        assert!(check_sport_machine(THREE_MINUTE_ALL_OUT_ROWING_TEST, "rowing", "none").is_err());
        assert!(check_sport_machine(CRITICAL_SPEED_LINEAR_DISTANCE_TIME, "swimming", "none").is_ok());
        for operation in [
            CRITICAL_SPEED_LINEAR_INVERSE_TIME,
            CRITICAL_SPEED_HYPERBOLIC,
            CRITICAL_SPEED_THREE_PARAMETER,
            THIRTY_MINUTE_RUNNING_TIME_TRIAL,
        ] {
            assert!(check_sport_machine(operation, "running", "none").is_ok());
            assert!(check_sport_machine(operation, "running", "treadmill").is_ok());
            assert!(check_sport_machine(operation, "running", "other").is_err());
            assert!(check_sport_machine(operation, "swimming", "none").is_err());
        }
        assert!(check_sport_machine(THREE_MINUTE_ALL_OUT_RUNNING_TEST, "running", "none").is_ok());
        assert!(check_sport_machine(THREE_MINUTE_ALL_OUT_RUNNING_TEST, "running", "treadmill").is_err());
        assert!(check_sport_machine(CRITICAL_SWIM_SPEED_400_AND_200_M, "swimming", "none").is_ok());
        assert!(check_sport_machine(CRITICAL_SWIM_SPEED_400_AND_200_M, "running", "none").is_err());
        assert!(check_sport_machine(HIGHEST_HEART_RATE_HELD_5_S, "running", "none").is_err());
    }

    #[test]
    fn effort_refusals() {
        let error = critical_power_linear_work_time(&main_study_power()[1..3]).unwrap_err();
        assert_eq!(error.message, "needs fully covered best efforts at 3 or more durations; found 2");
        let late = efforts(&[(420.0, 298.0), (720.0, 278.0), (1200.0, 266.0)]);
        let error = critical_power_linear_inverse_time(&late).unwrap_err();
        assert_eq!(error.message, "needs a best effort of 300 s or shorter");
        let error = critical_power_three_parameter(&main_study_power()[..3]).unwrap_err();
        assert_eq!(error.message, "needs fully covered best efforts at 4 or more durations; found 3");
        let error = critical_power_three_parameter(&main_study_power()).unwrap_err();
        assert_eq!(error.message, "needs a best effort of 60 s or shorter");
        let not_falling = efforts(&[(180.0, 360.0), (420.0, 298.0), (720.0, 300.0), (1200.0, 266.0)]);
        let error = critical_power_hyperbolic(&not_falling).unwrap_err();
        assert_eq!(
            error.message,
            "the best mean power at 720 s is not lower than at 420 s, so the shorter effort was not maximal"
        );
        let error =
            critical_speed_linear_distance_time(&efforts(&[(180.0, 5.0), (420.0, 4.5), (720.0, 4.5)])).unwrap_err();
        assert!(error.message.starts_with("the best mean speed at 720 s"));
    }

    #[test]
    fn refusals_three_and_four() {
        // A long effort far below the others puts the inverse-time intercept
        // above the 1200-second power.
        let input = efforts(&[(180.0, 360.0), (420.0, 340.0), (720.0, 330.0), (1200.0, 300.0)]);
        let error = critical_power_linear_inverse_time(&input).unwrap_err();
        assert!(
            error.message.starts_with("the fitted threshold power (")
                && error
                    .message
                    .ends_with("is not lower than the best mean power at the longest duration, 1200 s (300 W)"),
            "{}",
            error.message
        );
        let longest = BestEffort { duration_s: 1200.0, mean: 4.2 };
        let error = check_fitted(CRITICAL_SPEED_HYPERBOLIC, Measure::Speed, -0.1, 100.0, &longest).unwrap_err();
        assert_eq!(error.message, "the fitted threshold speed is zero or negative");
        let error = check_fitted(CRITICAL_SPEED_HYPERBOLIC, Measure::Speed, 4.0, 0.0, &longest).unwrap_err();
        assert_eq!(error.message, "the fitted distance above threshold is zero or negative");
    }

    #[test]
    fn effort_labels_count_workouts_overlaps_and_sources() {
        let origin = |workout: &str, source: &str, start_ms: i64, end_ms: i64| EffortOrigin {
            workout: workout.to_string(),
            source: source.to_string(),
            start_ms,
            end_ms,
        };
        let labels = effort_labels(&[
            origin("ride-1", "meter-a", 0, 720_000),
            origin("ride-1", "meter-a", 100_000, 520_000),
            origin("ride-2", "meter-b", 10_000_000, 10_180_000),
            origin("ride-3", "meter-a", 20_000_000, 21_200_000),
        ]);
        assert_eq!(labels, EffortLabels { rides_used: 3, overlapping_efforts: 1, sources_used: 2 });
        let touching = effort_labels(&[origin("ride", "a", 0, 1000), origin("ride", "a", 1000, 2000)]);
        assert_eq!(touching.overlapping_efforts, 0);
    }
}
