//! Calculations on one workout that read its device recordings and the
//! intensity references in effect (3.0.0 spec section 6; D302, D306, D309).
//!
//! - `best_mean_efforts`: the best mean power and speed over each duration.
//! - `time_in_power_zones`: seconds in each zone of the threshold power in
//!   effect.
//! - `time_in_zones_from_maximum_reference`: heart-rate zones from the
//!   maximum heart rate in effect, not a field on the workout (D301, D230).
//! - `banister_trimp_from_references`: Banister's TRIMP with the maximum in
//!   effect and the latest measured resting heart rate on or before the day.
//! - `work_capacity_balance_exponential`: the exponential model of work
//!   capacity above threshold (Skiba et al., 2012).
//! - `planned_blocks_against_laps`: each planned block against the lap that
//!   carried it out.
//!
//! Every function here is arithmetic on inputs already read. A calculation
//! reader reads them, and `recorded_inputs` lists every record and revision.

use serde::Serialize;

use super::methods::{covered_durations, round_to, sorted_samples};
use super::recorded::{Grid, ReadRecording};
use crate::json::Value;
use crate::model::{EvidenceReference, IntensityBasis, IntensityReferenceData};

/// Power zone boundaries as fractions of threshold power, the seven-level
/// scheme in common use: 55, 75, 90, 105, 120, and 150 %.
pub const DEFAULT_POWER_CUTS: [f64; 6] = [0.55, 0.75, 0.90, 1.05, 1.20, 1.50];

/// The durations best efforts report by default (spec section 6).
pub const DEFAULT_EFFORT_DURATIONS_S: [u64; 5] = [5, 60, 300, 1200, 3600];

/// An intensity reference used by a calculation, as the result names it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReferenceUsed {
    pub record_id: String,
    pub revision: u64,
    pub value: f64,
    pub unit: String,
    pub basis: IntensityBasis,
    pub method: String,
    pub effective_date: String,
    /// The sport it applies to; none means every sport.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sport: Option<String>,
}

impl ReferenceUsed {
    pub fn new(reference: EvidenceReference, data: &IntensityReferenceData) -> ReferenceUsed {
        ReferenceUsed {
            record_id: reference.record_id,
            revision: reference.revision,
            value: data.value,
            unit: data.unit.clone(),
            basis: data.basis,
            method: data.method.clone(),
            effective_date: data.effective_date.clone(),
            sport: data.sport.map(|sport| sport.as_str().to_string()),
        }
    }
}

// ---- best_mean_efforts ------------------------------------------------------------------------

/// One best effort.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct EffortFound {
    pub quantity: String,
    pub duration_s: u64,
    pub mean: f64,
    pub unit: String,
    pub start_at: String,
    pub end_at: String,
    pub recording_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BestEffortsResult {
    pub max_gap_s: u64,
    pub efforts: Vec<EffortFound>,
    /// Durations with no fully held effort, such as `power 3600 s`.
    pub not_found: Vec<String>,
}

/// The best fully held mean over each duration, per quantity, across the
/// workout's recordings of that quantity.
pub fn best_mean_efforts(
    quantities: &[(&str, &str, &[ReadRecording])],
    durations_s: &[u64],
    max_gap_s: u64,
) -> BestEffortsResult {
    let mut efforts = Vec::new();
    let mut not_found = Vec::new();
    for (quantity, unit, recordings) in quantities {
        if recordings.is_empty() {
            continue;
        }
        let grids: Vec<(Grid, &str)> = recordings
            .iter()
            .map(|recording| (recording.grid(max_gap_s), recording.reference.record_id.as_str()))
            .collect();
        for duration in durations_s {
            let best = grids
                .iter()
                .filter_map(|(grid, id)| grid.best_mean(*duration).map(|effort| (effort, *id)))
                .fold(None, |best: Option<(super::recorded::Effort, &str)>, (effort, id)| match &best {
                    Some((known, _)) if known.mean >= effort.mean => best,
                    _ => Some((effort, id)),
                });
            match best {
                Some((effort, id)) => efforts.push(EffortFound {
                    quantity: quantity.to_string(),
                    duration_s: *duration,
                    mean: round_to(effort.mean, 4),
                    unit: unit.to_string(),
                    start_at: effort.start_at,
                    end_at: effort.end_at,
                    recording_id: id.to_string(),
                }),
                None => not_found.push(format!("{quantity} {duration} s")),
            }
        }
    }
    BestEffortsResult { max_gap_s, efforts, not_found }
}

// ---- time_in_power_zones ----------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PowerZonesResult {
    pub seconds: Vec<f64>,
    pub uncovered_seconds: f64,
    pub boundaries_w: Vec<f64>,
    pub threshold: ReferenceUsed,
    pub max_gap_s: u64,
}

/// Seconds in each zone of threshold power. A boundary belongs to the zone
/// above it. An uncovered second is in no zone.
pub fn time_in_power_zones(grid: &Grid, threshold: ReferenceUsed, cuts: &[f64], max_gap_s: u64) -> PowerZonesResult {
    let mut seconds = vec![0.0; cuts.len() + 1];
    let mut uncovered = 0.0;
    for value in &grid.values {
        match value {
            Some(watts) => {
                let fraction = watts / threshold.value;
                let zone = cuts.iter().position(|cut| fraction < *cut).unwrap_or(cuts.len());
                seconds[zone] += 1.0;
            }
            None => uncovered += 1.0,
        }
    }
    PowerZonesResult {
        seconds,
        uncovered_seconds: uncovered,
        boundaries_w: cuts.iter().map(|cut| round_to(cut * threshold.value, 1)).collect(),
        threshold,
        max_gap_s,
    }
}

// ---- heart rate from a recording or the workout ----------------------------------------------

/// Heart-rate samples for a workout, as `(offset from the workout's start,
/// bpm)`: the workout's heart-rate recording when it has one, else the
/// `heart_rate_samples` an older workout holds.
pub fn heart_rate_samples(workout: &Value, recordings: &[ReadRecording]) -> (Vec<(i64, f64)>, &'static str) {
    let start = workout.get("start_at").and_then(Value::as_str).and_then(crate::model::time::parse_utc_timestamp);
    if let (Some(recording), Some(start)) = (recordings.first(), start) {
        let samples = recording
            .readings
            .iter()
            .filter_map(|reading| match reading.value {
                crate::model::ReadingValue::Number(bpm) => {
                    Some((recording.start_ms + reading.offset_ms as i64 - start, bpm))
                }
                _ => None,
            })
            .collect();
        return (samples, "heart_rate recording");
    }
    (sorted_samples(workout.get("heart_rate_samples").unwrap_or(&Value::Null)), "workout heart_rate_samples")
}

fn workout_span_ms(workout: &Value) -> Option<i64> {
    let at = |key: &str| workout.get(key).and_then(Value::as_str).and_then(crate::model::time::parse_utc_timestamp);
    Some(at("end_at")? - at("start_at")?)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReferenceZonesResult {
    pub seconds: Vec<f64>,
    pub uncovered_seconds: f64,
    pub boundaries_bpm: Vec<f64>,
    pub maximum: ReferenceUsed,
    pub heart_rate_from: String,
}

/// Seconds in each heart-rate zone, split at fractions of the maximum in
/// effect, crediting only covered time (D240's rule).
pub fn time_in_zones_from_reference(
    workout: &Value,
    samples: &[(i64, f64)],
    from: &str,
    maximum: ReferenceUsed,
    cuts: &[f64],
    max_gap_ms: i64,
) -> ReferenceZonesResult {
    let mut sorted = samples.to_vec();
    sorted.sort_by_key(|(offset, _)| *offset);
    let (durations, uncovered) = covered_durations(&sorted, workout_span_ms(workout), max_gap_ms);
    let mut seconds = vec![0.0; cuts.len() + 1];
    for (bpm, duration) in durations {
        let zone = cuts.iter().position(|cut| bpm / maximum.value < *cut).unwrap_or(cuts.len());
        seconds[zone] += duration as f64 / 1000.0;
    }
    ReferenceZonesResult {
        seconds: seconds.into_iter().map(|value| round_to(value, 3)).collect(),
        uncovered_seconds: round_to(uncovered as f64 / 1000.0, 3),
        boundaries_bpm: cuts.iter().map(|cut| round_to(cut * maximum.value, 1)).collect(),
        maximum,
        heart_rate_from: from.to_string(),
    }
}

// ---- banister_trimp_from_references -----------------------------------------------------------

/// The resting heart rate a load used: the latest measured value on or
/// before the workout's day.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RestingUsed {
    pub record_id: String,
    pub revision: u64,
    pub bpm: f64,
    pub recorded_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ReferenceTrimpResult {
    pub load: f64,
    pub weighting: String,
    pub coefficient: f64,
    pub exponent: f64,
    pub covered_minutes: f64,
    pub uncovered_minutes: f64,
    pub maximum: ReferenceUsed,
    pub resting: RestingUsed,
    pub heart_rate_from: String,
}

/// Banister's TRIMP: covered minutes × reserve × coefficient × e^(exponent ×
/// reserve), with the reserve `(bpm − resting) / (maximum − resting)` held to
/// 0 to 1 (D240).
#[allow(clippy::too_many_arguments)]
pub fn banister_trimp(
    workout: &Value,
    samples: &[(i64, f64)],
    from: &str,
    maximum: ReferenceUsed,
    resting: RestingUsed,
    weighting: (&str, f64, f64),
    max_gap_ms: i64,
) -> Result<ReferenceTrimpResult, String> {
    if maximum.value <= resting.bpm {
        return Err(format!(
            "the maximum heart rate in effect, {} bpm, is not above the resting heart rate, {} bpm",
            maximum.value, resting.bpm
        ));
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by_key(|(offset, _)| *offset);
    let (durations, uncovered) = covered_durations(&sorted, workout_span_ms(workout), max_gap_ms);
    let (label, coefficient, exponent) = weighting;
    let mut load = 0.0;
    let mut covered = 0i64;
    for (bpm, duration) in durations {
        let reserve = ((bpm - resting.bpm) / (maximum.value - resting.bpm)).clamp(0.0, 1.0);
        load += duration as f64 / 60_000.0 * reserve * coefficient * (exponent * reserve).exp();
        covered += duration;
    }
    Ok(ReferenceTrimpResult {
        load: round_to(load, 1),
        weighting: label.to_string(),
        coefficient,
        exponent,
        covered_minutes: round_to(covered as f64 / 60_000.0, 1),
        uncovered_minutes: round_to(uncovered as f64 / 60_000.0, 1),
        maximum,
        resting,
        heart_rate_from: from.to_string(),
    })
}

// ---- work_capacity_balance_exponential --------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BalanceResult {
    pub threshold: ReferenceUsed,
    pub capacity: ReferenceUsed,
    pub minimum_balance_kj: f64,
    pub minimum_at: String,
    pub final_balance_kj: f64,
    pub seconds_below_zero: u64,
    pub time_constant_s: f64,
    pub mean_shortfall_below_threshold_w: f64,
    pub uncovered_seconds: u64,
    pub max_gap_s: u64,
}

/// The exponential model (Skiba et al., 2012). Each second above threshold
/// power spends `P − CP` joules; spending recovers with time constant
/// `τ = 546 · e^(−0.01 · D) + 316` seconds, where `D` is the mean shortfall
/// below threshold over the seconds below it. The balance is
/// `W′ − Σ spent(u) · e^(−(t − u) / τ)`. An uncovered second spends nothing,
/// and recovery goes on through it.
pub fn work_capacity_balance(
    grid: &Grid,
    threshold: ReferenceUsed,
    capacity: ReferenceUsed,
    max_gap_s: u64,
) -> BalanceResult {
    let cp = threshold.value;
    let capacity_j = capacity.value * 1000.0;
    let below: Vec<f64> = grid.values.iter().flatten().filter(|watts| **watts < cp).map(|watts| cp - watts).collect();
    let shortfall = if below.is_empty() { 0.0 } else { below.iter().sum::<f64>() / below.len() as f64 };
    let tau = 546.0 * (-0.01 * shortfall).exp() + 316.0;
    let decay = (-1.0 / tau).exp();
    let mut spent = 0.0;
    let mut minimum = (capacity_j, 0usize);
    let mut below_zero = 0u64;
    let mut uncovered = 0u64;
    let mut balance = capacity_j;
    for (second, value) in grid.values.iter().enumerate() {
        spent *= decay;
        match value {
            Some(watts) if *watts > cp => spent += watts - cp,
            Some(_) => {}
            None => uncovered += 1,
        }
        balance = capacity_j - spent;
        if balance < minimum.0 {
            minimum = (balance, second + 1);
        }
        if balance < 0.0 {
            below_zero += 1;
        }
    }
    BalanceResult {
        threshold,
        capacity,
        minimum_balance_kj: round_to(minimum.0 / 1000.0, 4),
        minimum_at: crate::model::time::format_utc_millis(grid.start_ms + minimum.1 as i64 * 1000),
        final_balance_kj: round_to(balance / 1000.0, 4),
        seconds_below_zero: below_zero,
        time_constant_s: round_to(tau, 4),
        mean_shortfall_below_threshold_w: round_to(shortfall, 4),
        uncovered_seconds: uncovered,
        max_gap_s,
    }
}

// ---- planned_blocks_against_laps --------------------------------------------------------------

/// One target compared with the lap.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct TargetCompared {
    pub quantity: String,
    pub low: f64,
    pub high: f64,
    pub unit: String,
    /// The lap's measured value, when the lap has one.
    pub actual: Option<f64>,
    /// True inside `[low, high]`; none when there is no measured value.
    pub within: Option<bool>,
    /// The intensity reference a percent target was worked out from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_reference: Option<ReferenceUsed>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BlockCompared {
    pub block: String,
    pub lap: Option<String>,
    pub planned_duration_s: Option<f64>,
    pub actual_duration_s: Option<f64>,
    pub planned_distance_m: Option<f64>,
    pub actual_distance_m: Option<f64>,
    pub targets: Vec<TargetCompared>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PlanAgainstResult {
    pub workout_id: String,
    pub blocks: Vec<BlockCompared>,
    pub laps_without_block: u64,
    pub targets_met: u64,
    pub targets_missed: u64,
    pub targets_not_measured: u64,
}

/// A percent target worked out: its low, high, unit, and the reference used.
pub type ResolvedTarget = (f64, f64, String, ReferenceUsed);

/// One planned step in the order it is carried out: a rounds group repeats
/// its blocks `round_count` times; any other group is one step.
pub fn planned_steps(blocks: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for block in blocks {
        match (block.get("blocks").and_then(Value::as_array), block.get("group_format").and_then(Value::as_str)) {
            (Some(children), Some("rounds")) => {
                let rounds = block.get("round_count").and_then(Value::as_u64).unwrap_or(1);
                for _ in 0..rounds {
                    out.extend(planned_steps(children));
                }
            }
            _ => out.push(block.clone()),
        }
    }
    out
}

/// The lap summary a target quantity is compared with.
fn lap_value(lap: &Value, quantity: &str) -> Option<f64> {
    let name = match quantity {
        "power" => "average_power",
        "heart_rate" => "average_heart_rate",
        "speed" => "average_speed",
        "cadence" => "average_cadence",
        _ => return None,
    };
    lap.get("source_reported_summaries")?
        .as_array()?
        .iter()
        .find(|summary| summary.get("summary_type").and_then(Value::as_str) == Some(name))?
        .get("standard_value")?
        .as_f64()
}

/// Pair each planned step with the lap in the same place, in order. A target
/// written as a percent is turned into its absolute range by `resolve`, which
/// returns the range, unit, and reference used, or none when no reference is
/// in effect.
pub fn plan_against_laps(
    workout_id: &str,
    steps: &[Value],
    laps: &[Value],
    resolve: &mut dyn FnMut(&Value, &Value) -> Option<ResolvedTarget>,
) -> PlanAgainstResult {
    let mut blocks = Vec::new();
    let (mut met, mut missed, mut not_measured) = (0, 0, 0);
    for (index, step) in steps.iter().enumerate() {
        let lap = laps.get(index);
        let number = |value: Option<&Value>, key: &str| value.and_then(|value| value.get(key)).and_then(Value::as_f64);
        let actual_duration_s = lap.and_then(|lap| {
            let start = lap.get("start_offset_ms")?.as_f64()?;
            let end = lap.get("end_offset_ms")?.as_f64()?;
            Some(round_to((end - start) / 1000.0, 3))
        });
        let actual_distance_m = lap.and_then(|lap| lap_summary(lap, "distance"));
        let mut targets = Vec::new();
        for target in step.get("targets").and_then(Value::as_array).into_iter().flatten() {
            let quantity = target.get("quantity").and_then(Value::as_str).unwrap_or_default().to_string();
            let unit = target.get("unit").and_then(Value::as_str).unwrap_or_default();
            let (low, high, unit, from_reference) = if unit == "%" {
                match resolve(step, target) {
                    Some((low, high, unit, reference)) => (low, high, unit, Some(reference)),
                    None => {
                        not_measured += 1;
                        targets.push(TargetCompared {
                            quantity,
                            low: number(Some(target), "low").unwrap_or_default(),
                            high: number(Some(target), "high").unwrap_or_default(),
                            unit: unit.to_string(),
                            actual: None,
                            within: None,
                            from_reference: None,
                        });
                        continue;
                    }
                }
            } else {
                (
                    number(Some(target), "low").unwrap_or_default(),
                    number(Some(target), "high").unwrap_or_default(),
                    unit.to_string(),
                    None,
                )
            };
            let actual = lap.and_then(|lap| lap_value(lap, &quantity));
            let within = actual.map(|value| value >= low && value <= high);
            match within {
                Some(true) => met += 1,
                Some(false) => missed += 1,
                None => not_measured += 1,
            }
            targets.push(TargetCompared {
                quantity,
                low: round_to(low, 4),
                high: round_to(high, 4),
                unit,
                actual,
                within,
                from_reference,
            });
        }
        blocks.push(BlockCompared {
            block: step.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
            lap: lap.and_then(|lap| lap.get("label")).and_then(Value::as_str).map(str::to_string),
            planned_duration_s: number(Some(step), "planned_duration_s"),
            actual_duration_s,
            planned_distance_m: number(Some(step), "planned_distance_m"),
            actual_distance_m,
            targets,
        });
    }
    PlanAgainstResult {
        workout_id: workout_id.to_string(),
        blocks,
        laps_without_block: laps.len().saturating_sub(steps.len()) as u64,
        targets_met: met,
        targets_missed: missed,
        targets_not_measured: not_measured,
    }
}

fn lap_summary(lap: &Value, name: &str) -> Option<f64> {
    lap.get("source_reported_summaries")?
        .as_array()?
        .iter()
        .find(|summary| summary.get("summary_type").and_then(Value::as_str) == Some(name))?
        .get("standard_value")?
        .as_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(value: f64, unit: &str) -> ReferenceUsed {
        ReferenceUsed {
            record_id: "ref".into(),
            revision: 1,
            value,
            unit: unit.into(),
            basis: IntensityBasis::Set,
            method: "athlete_statement".into(),
            effective_date: "2026-01-01".into(),
            sport: Some("cycling".into()),
        }
    }

    fn grid(values: Vec<Option<f64>>) -> Grid {
        Grid { start_ms: 0, values }
    }

    #[test]
    fn power_zones_put_a_boundary_in_the_zone_above() {
        let values = vec![Some(100.0), Some(137.5), Some(200.0), Some(250.0), Some(262.5), Some(400.0), None];
        let result = time_in_power_zones(&grid(values), reference(250.0, "W"), &DEFAULT_POWER_CUTS, 5);
        assert_eq!(result.seconds, [1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0]);
        assert_eq!(result.uncovered_seconds, 1.0);
        assert_eq!(result.boundaries_w, [137.5, 187.5, 225.0, 262.5, 300.0, 375.0]);
    }

    #[test]
    fn work_capacity_balance_spends_above_threshold_and_recovers_below() {
        // 60 s at 350 W over a 250 W threshold spends 6 kJ of 20 kJ; then 60 s
        // at 150 W recovers with τ = 546 · e^(−1) + 316.
        let mut values = vec![Some(350.0); 60];
        values.extend(vec![Some(150.0); 60]);
        let result = work_capacity_balance(&grid(values), reference(250.0, "W"), reference(20.0, "kJ"), 5);
        let tau = 546.0 * (-1.0f64).exp() + 316.0;
        assert_eq!(result.time_constant_s, round_to(tau, 4));
        let decay = (-1.0 / tau).exp();
        let mut spent = 0.0;
        for _ in 0..60 {
            spent = spent * decay + 100.0;
        }
        assert_eq!(result.minimum_balance_kj, round_to((20_000.0 - spent) / 1000.0, 4));
        assert_eq!(result.minimum_at, "1970-01-01T00:01:00.000Z");
        let final_spent = spent * decay.powi(60);
        assert_eq!(result.final_balance_kj, round_to((20_000.0 - final_spent) / 1000.0, 4));
        assert_eq!(result.seconds_below_zero, 0);
    }

    #[test]
    fn rounds_repeat_and_targets_compare_with_lap_averages() {
        let blocks: Vec<Value> = serde_json::from_str(
            r#"[{"block_type":"warmup","title":"Warm up","planned_duration_s":600},
                {"block_type":"group","title":"Intervals","group_format":"rounds","round_count":2,"blocks":[
                  {"block_type":"work","title":"Hard","planned_duration_s":300,
                   "targets":[{"quantity":"power","low":280,"high":300,"unit":"W"}]}]}]"#,
        )
        .unwrap();
        let steps = planned_steps(&blocks);
        assert_eq!(steps.len(), 3);
        let laps: Vec<Value> = serde_json::from_str(
            r#"[{"label":"lap 1","start_offset_ms":0,"end_offset_ms":600000,"source_reported_summaries":[]},
                {"label":"lap 2","start_offset_ms":600000,"end_offset_ms":900000,"source_reported_summaries":[
                  {"summary_type":"average_power","standard_value":291,"standard_unit":"W"}]},
                {"label":"lap 3","start_offset_ms":900000,"end_offset_ms":1200000,"source_reported_summaries":[
                  {"summary_type":"average_power","standard_value":276,"standard_unit":"W"}]},
                {"label":"lap 4","start_offset_ms":1200000,"end_offset_ms":1300000,"source_reported_summaries":[]}]"#,
        )
        .unwrap();
        let result = plan_against_laps("w", &steps, &laps, &mut |_, _| None);
        assert_eq!((result.targets_met, result.targets_missed, result.laps_without_block), (1, 1, 1));
        assert_eq!(result.blocks[1].actual_duration_s, Some(300.0));
        assert_eq!(result.blocks[2].targets[0].within, Some(false));
    }
}
