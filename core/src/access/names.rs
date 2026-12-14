//! Names that importers and mapping files create, with their categories
//! (D360).
//!
//! A provider summary is classified by `summary_type`, a provider score by
//! `metric`, a source-reported summary by its `summary_type`, and a supplied
//! field by its key. A name this table does not list is unclassified and
//! never shared. A name a file brings, such as an unknown column kept under
//! its own name, is not created by an importer, so it stays unclassified.
//!
//! The pages in `docs/reference/format/data-categories/` are generated from
//! these tables.

use crate::model::RecordType;

use super::category::{Category as C, DetailLevel};
use super::classify::Class;

/// Where a name puts its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameClass {
    /// With the record that holds it, in the record's own class.
    Record,
    /// In this category, at this level.
    In(C, DetailLevel),
}

use DetailLevel::{Detail as D, Summary as S};
use NameClass::{In, Record};

/// Daily values a provider reported, by `summary_type`.
pub const PROVIDER_SUMMARIES: &[(&str, NameClass)] = &[
    // Activity through the day.
    ("active_energy_burned", In(C::DailyActivity, S)),
    ("active_calories", In(C::DailyActivity, S)),
    ("active_minutes", In(C::DailyActivity, S)),
    ("active_seconds", In(C::DailyActivity, S)),
    ("apple_exercise_time", In(C::DailyActivity, S)),
    ("apple_move_time", In(C::DailyActivity, S)),
    ("apple_stand_hours", In(C::DailyActivity, S)),
    ("apple_stand_time", In(C::DailyActivity, S)),
    ("active_energy_goal", In(C::DailyActivity, S)),
    ("exercise_time", In(C::DailyActivity, S)),
    ("exercise_time_goal", In(C::DailyActivity, S)),
    ("stand_hours", In(C::DailyActivity, S)),
    ("stand_hours_goal", In(C::DailyActivity, S)),
    ("basal_energy_burned", In(C::DailyActivity, S)),
    ("distance", In(C::DailyActivity, S)),
    ("distance_m", In(C::DailyActivity, S)),
    ("energy_kcal", In(C::DailyActivity, S)),
    ("equivalent_walking_distance", In(C::DailyActivity, S)),
    ("floors_climbed", In(C::DailyActivity, S)),
    ("high_activity_met_minutes", In(C::DailyActivity, S)),
    ("low_activity_met_minutes", In(C::DailyActivity, S)),
    ("medium_activity_met_minutes", In(C::DailyActivity, S)),
    ("average_met_minutes", In(C::DailyActivity, S)),
    ("sedentary_met_minutes", In(C::DailyActivity, S)),
    ("met_minutes", In(C::DailyActivity, S)),
    ("moderate_intensity_seconds", In(C::DailyActivity, S)),
    ("vigorous_intensity_seconds", In(C::DailyActivity, S)),
    ("steps", In(C::DailyActivity, S)),
    ("target_calories", In(C::DailyActivity, S)),
    ("total_calories", In(C::DailyActivity, S)),
    ("total_distance", In(C::DailyActivity, S)),
    ("time_in_daylight", In(C::DailyActivity, S)),
    ("distance_from_steps", In(C::DailyActivity, S)),
    // Heart through the day.
    ("average_heart_rate", In(C::DailyHeart, S)),
    ("max_heart_rate", In(C::DailyHeart, S)),
    ("min_heart_rate", In(C::DailyHeart, S)),
    ("resting_heart_rate", In(C::DailyHeart, S)),
    ("last_night_hrv_average", In(C::DailyHeart, S)),
    ("hrv_weekly_average", In(C::DailyHeart, S)),
    ("lowest_heart_rate", In(C::DailyHeart, S)),
    ("hrv_last_night_5_minute_high", In(C::DailyHeart, S)),
    ("sleep_average_heart_rate", In(C::DailyHeart, S)),
    ("beat_to_beat_average", In(C::DailyHeart, S)),
    // Recovery and stress.
    ("average_stress_level", In(C::DailyRecovery, S)),
    ("max_stress_level", In(C::DailyRecovery, S)),
    ("body_battery_highest", In(C::DailyRecovery, S)),
    ("body_battery_lowest", In(C::DailyRecovery, S)),
    ("body_battery_charged", In(C::DailyRecovery, S)),
    ("body_battery_drained", In(C::DailyRecovery, S)),
    ("average_spo2", In(C::DailyRecovery, S)),
    ("average_respiration", In(C::DailyRecovery, S)),
    // Training.
    ("vo2_max", In(C::TrainingPerformance, S)),
    ("training_load", In(C::TrainingLoad, S)),
    ("cardio_load", In(C::TrainingLoad, S)),
    ("muscle_load", In(C::TrainingLoad, S)),
    ("cardio_load_strain", In(C::TrainingLoad, S)),
    ("cardio_load_tolerance", In(C::TrainingLoad, S)),
    ("cardio_load_ratio", In(C::TrainingLoad, S)),
    // Sleep.
    ("sleep_duration_seconds", In(C::DailySleep, S)),
    ("time_in_bed_seconds", In(C::DailySleep, S)),
];

/// Scores a provider calculated, by `metric`.
pub const PROVIDER_SCORES: &[(&str, NameClass)] = &[
    ("recovery", In(C::DailyRecovery, S)),
    ("recovery_score", In(C::DailyRecovery, S)),
    ("readiness", In(C::DailyRecovery, S)),
    ("readiness_score", In(C::DailyRecovery, S)),
    ("recovery_readiness_score", In(C::DailyRecovery, S)),
    ("strain", In(C::TrainingLoad, S)),
    ("day_strain", In(C::TrainingLoad, S)),
    ("activity_strain", In(C::TrainingLoad, S)),
    ("training_stress_score", In(C::TrainingLoad, S)),
    ("sleep_score", In(C::DailySleep, S)),
    ("sleep.score", In(C::DailySleep, S)),
    ("sleep_performance", In(C::DailySleep, S)),
    ("sleep_consistency", In(C::DailySleep, S)),
    ("sleep_efficiency", In(C::DailySleep, S)),
    ("activity_score", In(C::DailyActivity, S)),
    // Polar's Nightly Recharge and sleep charge, and Ultrahuman's indexes.
    ("nightly_recharge_status", In(C::DailyRecovery, S)),
    ("ans_charge", In(C::DailyRecovery, S)),
    ("sleep_charge", In(C::DailySleep, S)),
    ("movement_index", In(C::DailyActivity, S)),
    ("metabolic_score", In(C::GlucoseMetabolic, S)),
    ("garmin_stress_level", In(C::DailyRecovery, S)),
    ("garmin_body_battery", In(C::DailyRecovery, S)),
    ("stress_level", In(C::DailyRecovery, S)),
    ("body_battery", In(C::DailyRecovery, S)),
    // Oura's readiness, sleep, and activity contributors. The body temperature
    // contributor comes only from temperature (D340).
    ("readiness_contributor_activity_balance", In(C::DailyRecovery, S)),
    ("readiness_contributor_body_temperature", In(C::Temperature, S)),
    ("readiness_contributor_hrv_balance", In(C::DailyRecovery, S)),
    ("readiness_contributor_previous_day_activity", In(C::DailyRecovery, S)),
    ("readiness_contributor_previous_night", In(C::DailyRecovery, S)),
    ("readiness_contributor_recovery_index", In(C::DailyRecovery, S)),
    ("readiness_contributor_resting_heart_rate", In(C::DailyRecovery, S)),
    ("readiness_contributor_sleep_balance", In(C::DailyRecovery, S)),
    ("readiness_contributor_sleep_regularity", In(C::DailyRecovery, S)),
    // Oura's sleep score contributors, from the current membership export (D359).
    ("sleep_contributor_deep_sleep", In(C::DailySleep, S)),
    ("sleep_contributor_efficiency", In(C::DailySleep, S)),
    ("sleep_contributor_latency", In(C::DailySleep, S)),
    ("sleep_contributor_rem_sleep", In(C::DailySleep, S)),
    ("sleep_contributor_restfulness", In(C::DailySleep, S)),
    ("sleep_contributor_timing", In(C::DailySleep, S)),
    ("sleep_contributor_total_sleep", In(C::DailySleep, S)),
    ("activity_balance", In(C::DailyRecovery, S)),
    ("body_temperature", In(C::Temperature, S)),
    ("hrv_balance", In(C::DailyRecovery, S)),
    ("previous_day_activity", In(C::DailyRecovery, S)),
    ("previous_night", In(C::DailyRecovery, S)),
    ("recovery_index", In(C::DailyRecovery, S)),
    ("sleep_balance", In(C::DailyRecovery, S)),
];

/// Totals a source reported on a workout, a lap, or a sleep, by
/// `summary_type`. `Record` keeps the value with its record.
pub const SOURCE_SUMMARIES: &[(RecordType, &str, NameClass)] = &[
    (RecordType::WorkoutSession, "distance", Record),
    (RecordType::WorkoutSession, "distance_m", Record),
    (RecordType::WorkoutSession, "energy", Record),
    (RecordType::WorkoutSession, "energy_kcal", Record),
    (RecordType::WorkoutSession, "active_energy_burned", Record),
    (RecordType::WorkoutSession, "basal_energy_burned", Record),
    (RecordType::WorkoutSession, "total_calories", Record),
    (RecordType::WorkoutSession, "active_calories", Record),
    (RecordType::WorkoutSession, "duration", Record),
    (RecordType::WorkoutSession, "duration_s", Record),
    (RecordType::WorkoutSession, "moving_time", Record),
    (RecordType::WorkoutSession, "elapsed_time", Record),
    (RecordType::WorkoutSession, "steps", Record),
    (RecordType::WorkoutSession, "elevation_gain", Record),
    (RecordType::WorkoutSession, "elevation_gain_m", Record),
    (RecordType::WorkoutSession, "elevation_loss_m", Record),
    (RecordType::WorkoutSession, "average_heart_rate", Record),
    (RecordType::WorkoutSession, "avg_hr_bpm", Record),
    (RecordType::WorkoutSession, "max_heart_rate", Record),
    (RecordType::WorkoutSession, "max_hr_bpm", Record),
    (RecordType::WorkoutSession, "min_heart_rate", Record),
    (RecordType::WorkoutSession, "average_power", Record),
    (RecordType::WorkoutSession, "max_power", Record),
    (RecordType::WorkoutSession, "normalized_power", Record),
    (RecordType::WorkoutSession, "work", Record),
    (RecordType::WorkoutSession, "average_cadence", Record),
    (RecordType::WorkoutSession, "max_cadence", Record),
    (RecordType::WorkoutSession, "average_speed", Record),
    (RecordType::WorkoutSession, "max_speed", Record),
    (RecordType::WorkoutSession, "strain", Record),
    (RecordType::WorkoutSession, "training_load", Record),
    (RecordType::WorkoutSession, "training_stress_score", Record),
    (RecordType::WorkoutSession, "kilojoule", Record),
    // 2.1.0 named a workout's duration `sleep_duration`; the name stays.
    (RecordType::WorkoutSession, "sleep_duration", Record),
    (RecordType::WorkoutSession, "time_in_bed", Record),
    (RecordType::WorkoutSession, "elevation_loss", Record),
    (RecordType::WorkoutSession, "timer_time", Record),
    (RecordType::SleepSession, "asleep_seconds", Record),
    (RecordType::SleepSession, "sleep_duration", Record),
    (RecordType::SleepSession, "time_in_bed", Record),
    (RecordType::SleepSession, "deep_sleep", Record),
    (RecordType::SleepSession, "rem_sleep", Record),
    (RecordType::SleepSession, "light_sleep", Record),
    (RecordType::SleepSession, "awake", Record),
    (RecordType::SleepSession, "sleep_interruptions", Record),
    (RecordType::SleepSession, "energy", Record),
    (RecordType::SleepSession, "distance", Record),
    (RecordType::SleepSession, "max_heart_rate", In(C::DailyHeart, S)),
    (RecordType::SleepSession, "in_bed_seconds", Record),
    (RecordType::SleepSession, "sleep_efficiency", Record),
    (RecordType::SleepSession, "efficiency_pct", Record),
    (RecordType::SleepSession, "latency_seconds", Record),
    (RecordType::SleepSession, "awake_seconds", Record),
    (RecordType::SleepSession, "light_seconds", Record),
    (RecordType::SleepSession, "deep_seconds", Record),
    (RecordType::SleepSession, "rem_seconds", Record),
    (RecordType::SleepSession, "sleep_need_seconds", Record),
    (RecordType::SleepSession, "sleep_debt_seconds", Record),
    (RecordType::SleepSession, "sleep_performance", Record),
    (RecordType::SleepSession, "sleep_consistency", Record),
    (RecordType::SleepSession, "disturbances", Record),
    (RecordType::SleepSession, "cycles", Record),
    (RecordType::SleepSession, "respiratory_rate", In(C::DailyRecovery, S)),
    (RecordType::SleepSession, "average_heart_rate", In(C::DailyHeart, S)),
    (RecordType::SleepSession, "lowest_heart_rate", In(C::DailyHeart, S)),
    (RecordType::SleepSession, "average_hrv", In(C::DailyHeart, S)),
];

/// Supplied fields an importer writes under a fixed key, by record type.
pub const SUPPLIED_FIELDS: &[(RecordType, &str, NameClass)] = &[
    (RecordType::WorkoutSession, "resting_heart_rate_setting_bpm", In(C::TrainingPerformance, S)),
    (RecordType::WorkoutSession, "WorkoutRoute", In(C::Location, D)),
];

/// Extension keys this project publishes. Each is part of its record.
pub const PUBLISHED_EXTENSIONS: &[&str] = &["org.athleticstandard/crossfit-score", "org.athleticstandard/hyrox-race"];

fn class_of(name_class: NameClass, record: Class) -> Class {
    match name_class {
        NameClass::Record => record,
        NameClass::In(category, level) => Class::In(category, level),
    }
}

/// The class of a provider summary name. Unknown names are unclassified.
pub fn provider_summary_class(name: &str) -> Class {
    PROVIDER_SUMMARIES
        .iter()
        .find(|(known, _)| *known == name)
        .map_or(Class::Unclassified, |(_, class)| class_of(*class, Class::Unclassified))
}

/// The class of a provider score name. Unknown names are unclassified.
pub fn provider_score_class(name: &str) -> Class {
    PROVIDER_SCORES
        .iter()
        .find(|(known, _)| *known == name)
        .map_or(Class::Unclassified, |(_, class)| class_of(*class, Class::Unclassified))
}

/// The class of a source-reported summary on a record of `record_type`.
/// A lap's summaries use the workout's names.
pub fn source_summary_class(record_type: RecordType, name: &str, record: Class) -> Class {
    SOURCE_SUMMARIES
        .iter()
        .find(|(known_type, known, _)| *known_type == record_type && *known == name)
        .map_or(Class::Unclassified, |(_, _, class)| class_of(*class, record))
}

/// The class of a supplied field on a record of `record_type`.
pub fn supplied_field_class(record_type: RecordType, key: &str, record: Class) -> Class {
    SUPPLIED_FIELDS
        .iter()
        .find(|(known_type, known, _)| *known_type == record_type && *known == key)
        .map_or(Class::Unclassified, |(_, _, class)| class_of(*class, record))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(names: impl Iterator<Item = String>) {
        let mut seen = std::collections::BTreeSet::new();
        for name in names {
            assert!(seen.insert(name.clone()), "{name} is listed twice");
        }
    }

    #[test]
    fn each_name_is_listed_once() {
        unique(PROVIDER_SUMMARIES.iter().map(|(name, _)| name.to_string()));
        unique(PROVIDER_SCORES.iter().map(|(name, _)| name.to_string()));
        unique(SOURCE_SUMMARIES.iter().map(|(record_type, name, _)| format!("{record_type}.{name}")));
        unique(SUPPLIED_FIELDS.iter().map(|(record_type, name, _)| format!("{record_type}.{name}")));
    }

    #[test]
    fn no_name_is_account_identity_or_unclassified() {
        for (_, class) in PROVIDER_SUMMARIES.iter().chain(PROVIDER_SCORES) {
            assert!(!matches!(class, In(C::AccountIdentity, _)));
        }
    }
}
