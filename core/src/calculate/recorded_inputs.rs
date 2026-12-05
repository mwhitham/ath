//! Run the 3.0.0 workout operations on what a reader read for them (D302).
//!
//! A reader answers one request for these operations: the workout's
//! recordings, the intensity references in effect, the resting heart rate,
//! and for a planned session the workout that carried it out. Each problem it
//! found means no result. Every record and revision read is listed.

use super::definition::OneRecordCalculation;
use super::record::{Context, MethodInputs, OneRecordResult, StoredRecord};
use super::recorded::ReadRecording;
use super::workout_ops::{self, ReferenceUsed};
use crate::json::Value;
use crate::model::EvidenceReference;

fn note_recordings(context: &mut Context<'_>, recordings: &[ReadRecording]) {
    context.inputs.extend(recordings.iter().map(|recording| recording.reference.clone()));
}

fn note_reference(context: &mut Context<'_>, reference: &Option<ReferenceUsed>) {
    if let Some(reference) = reference {
        context.inputs.push(EvidenceReference { record_id: reference.record_id.clone(), revision: reference.revision });
    }
}

/// The recording with the most covered seconds, when a workout has two.
fn main_recording(recordings: &[ReadRecording], max_gap_s: u64) -> Option<&ReadRecording> {
    recordings.iter().max_by_key(|recording| recording.grid(max_gap_s).covered_seconds())
}

/// Run an operation on inputs already read.
pub(crate) fn run(
    context: &mut Context<'_>,
    calculation: &OneRecordCalculation,
    record: &StoredRecord,
    extra: &MethodInputs,
) -> Option<OneRecordResult> {
    use OneRecordCalculation::*;
    let inputs = &extra.recorded;
    context.missing.extend(inputs.problems.iter().cloned());
    context.exclusions.extend(inputs.notes.iter().cloned());
    note_reference(context, &inputs.maximum);
    note_reference(context, &inputs.threshold);
    note_reference(context, &inputs.capacity);
    if let Some(resting) = &inputs.resting {
        context.inputs.push(EvidenceReference { record_id: resting.record_id.clone(), revision: resting.revision });
    }
    if !inputs.problems.is_empty() {
        return None;
    }
    // What each operation cannot run without, named when it was not read.
    let needed: &[(&str, bool)] = match calculation {
        TimeInPowerZones { .. } => &[("threshold_power", inputs.threshold.is_none())],
        TimeInZonesFromMaximumReference { .. } => &[("maximum_heart_rate", inputs.maximum.is_none())],
        BanisterTrimpFromReferences { .. } => {
            &[("maximum_heart_rate", inputs.maximum.is_none()), ("resting_heart_rate", inputs.resting.is_none())]
        }
        WorkCapacityBalance { .. } => &[
            ("threshold_power", inputs.threshold.is_none()),
            ("work_capacity_above_threshold", inputs.capacity.is_none()),
        ],
        PlannedBlocksAgainstLaps => &[("completed_workout_session_id", inputs.workout.is_none())],
        _ => &[],
    };
    let absent: Vec<String> = needed.iter().filter(|(_, absent)| *absent).map(|(name, _)| name.to_string()).collect();
    if !absent.is_empty() {
        context.missing.extend(absent);
        return None;
    }
    match calculation {
        BestMeanEfforts { durations_s, max_gap_s } => {
            note_recordings(context, &inputs.power);
            note_recordings(context, &inputs.speed);
            let result = workout_ops::best_mean_efforts(
                &[("power", "W", &inputs.power), ("speed", "m/s", &inputs.speed)],
                durations_s,
                *max_gap_s,
            );
            Some(OneRecordResult::BestEfforts(result))
        }
        TimeInPowerZones { cuts, max_gap_s } => {
            note_recordings(context, &inputs.power);
            let recording = main_recording(&inputs.power, *max_gap_s)?;
            let threshold = inputs.threshold.clone()?;
            Some(OneRecordResult::PowerZones(workout_ops::time_in_power_zones(
                &recording.grid(*max_gap_s),
                threshold,
                cuts,
                *max_gap_s,
            )))
        }
        TimeInZonesFromMaximumReference { cuts, max_gap_ms } => {
            note_recordings(context, &inputs.heart_rate);
            let (samples, from) = workout_ops::heart_rate_samples(&record.data, &inputs.heart_rate);
            let maximum = inputs.maximum.clone()?;
            Some(OneRecordResult::ReferenceZones(workout_ops::time_in_zones_from_reference(
                &record.data,
                &samples,
                from,
                maximum,
                cuts,
                *max_gap_ms,
            )))
        }
        BanisterTrimpFromReferences { max_gap_ms, male, female } => {
            note_recordings(context, &inputs.heart_rate);
            let weighting = match extra.profile.sex.as_deref() {
                Some("male") => ("male", male.0, male.1),
                Some("female") => ("female", female.0, female.1),
                _ => {
                    context
                        .missing
                        .push("athlete_profile.sex, which chooses Banister's weighting; it is not guessed".into());
                    return None;
                }
            };
            let (samples, from) = workout_ops::heart_rate_samples(&record.data, &inputs.heart_rate);
            match workout_ops::banister_trimp(
                &record.data,
                &samples,
                from,
                inputs.maximum.clone()?,
                inputs.resting.clone()?,
                weighting,
                *max_gap_ms,
            ) {
                Ok(result) => Some(OneRecordResult::ReferenceTrimp(result)),
                Err(problem) => {
                    context.missing.push(problem);
                    None
                }
            }
        }
        WorkCapacityBalance { max_gap_s } => {
            note_recordings(context, &inputs.power);
            let recording = main_recording(&inputs.power, *max_gap_s)?;
            Some(OneRecordResult::Balance(workout_ops::work_capacity_balance(
                &recording.grid(*max_gap_s),
                inputs.threshold.clone()?,
                inputs.capacity.clone()?,
                *max_gap_s,
            )))
        }
        PlannedBlocksAgainstLaps => {
            let workout = inputs.workout.as_ref()?;
            context.inputs.push(EvidenceReference { record_id: workout.record_id.clone(), revision: workout.revision });
            let steps = workout_ops::planned_steps(
                record.data.get("blocks").and_then(Value::as_array).map_or(&[], Vec::as_slice),
            );
            let laps = workout.data.get("segments").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut resolved = inputs.resolved_targets.iter().cloned();
            for reference in inputs.resolved_targets.iter().flatten() {
                context.inputs.push(EvidenceReference {
                    record_id: reference.3.record_id.clone(),
                    revision: reference.3.revision,
                });
            }
            let result = workout_ops::plan_against_laps(&workout.record_id, &steps, &laps, &mut |_, _| {
                resolved.next().flatten()
            });
            Some(OneRecordResult::Plan(result))
        }
        _ => None,
    }
}
