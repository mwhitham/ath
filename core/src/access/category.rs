//! The data categories, their groups, and their default sharing levels
//! (3.2.0 spec section 4.3, D339).

use crate::model_enum;

model_enum! {
    /// What a part of the record is about. A permission names one category
    /// (D339). The published list, with what each covers, is
    /// `docs/reference/format/data-categories/index.mdx`.
    pub enum Category {
        /// Workouts without route or free text: laps, sets, sport, machine,
        /// device totals, and benchmark definitions and results.
        /// Stored as `completed_workouts`.
        CompletedWorkouts = "completed_workouts",
        /// Every reading during a workout.
        /// Stored as `workout_streams`.
        WorkoutStreams = "workout_streams",
        /// Training plans, planned sessions, and approvals.
        /// Stored as `planned_workouts`.
        PlannedWorkouts = "planned_workouts",
        /// Goals and events.
        /// Stored as `goals_and_events`.
        GoalsAndEvents = "goals_and_events",
        /// Thresholds, maximum heart rate, one-rep maxes, VO2max, best efforts,
        /// and predictions.
        /// Stored as `training_performance`.
        TrainingPerformance = "training_performance",
        /// Load and strain scores, and saved training reviews.
        /// Stored as `training_load`.
        TrainingLoad = "training_load",
        /// Effort, soreness, energy, and sleep-quality ratings.
        /// Stored as `session_feedback`.
        SessionFeedback = "session_feedback",
        /// Recovery, readiness, stress, and Body Battery scores; nightly SpO2 and
        /// breathing averages.
        /// Stored as `daily_recovery`.
        DailyRecovery = "daily_recovery",
        /// Sleep sessions, their stages and totals, and sleep scores.
        /// Stored as `daily_sleep`.
        DailySleep = "daily_sleep",
        /// Sleep stage by stage, minute by minute.
        /// Stored as `sleep_timeline`.
        SleepTimeline = "sleep_timeline",
        /// Resting heart rate, daily HRV, heart-rate recovery, and walking heart rate.
        /// Stored as `daily_heart`.
        DailyHeart = "daily_heart",
        /// All-day heart rate and beat intervals outside workouts.
        /// Stored as `continuous_heart`.
        ContinuousHeart = "continuous_heart",
        /// Steps, active minutes, energy, floors, distance, and daylight.
        /// Stored as `daily_activity`.
        DailyActivity = "daily_activity",
        /// Skin, wrist, and body temperature and their deviations.
        /// Stored as `temperature`.
        Temperature = "temperature",
        /// Height and body weight.
        /// Stored as `body_size`.
        BodySize = "body_size",
        /// Body fat, lean mass, and similar.
        /// Stored as `body_composition`.
        BodyComposition = "body_composition",
        /// What the athlete ate or drank, and readings of it; the athlete's diets
        /// and foods avoided; and daily nutrition targets.
        /// Stored as `nutrition`.
        Nutrition = "nutrition",
        /// Injury and illness reports.
        /// Stored as `injury_illness`.
        InjuryIllness = "injury_illness",
        /// Mood and stress the athlete reported.
        /// Stored as `mood_and_stress_reports`.
        MoodAndStressReports = "mood_and_stress_reports",
        /// Blood pressure.
        /// Stored as `blood_pressure`.
        BloodPressure = "blood_pressure",
        /// Blood glucose and similar.
        /// Stored as `glucose_metabolic`.
        GlucoseMetabolic = "glucose_metabolic",
        /// ECG (heart rhythm tracings), AFib (atrial fibrillation) and other rhythm alerts, blood-pressure alerts, and vascular age.
        /// Stored as `cardiac_medical`.
        CardiacMedical = "cardiac_medical",
        /// Lung function, sleep apnea index, and snoring.
        /// Stored as `respiratory_medical`.
        RespiratoryMedical = "respiratory_medical",
        /// Symptoms.
        /// Stored as `symptoms`.
        Symptoms = "symptoms",
        /// State of mind, PHQ-9 and GAD-7 questionnaire scores for depression and anxiety, and mindfulness.
        /// Stored as `mental_health`.
        MentalHealth = "mental_health",
        /// Medications, immunizations, inhalers, and insulin.
        /// Stored as `medications`.
        Medications = "medications",
        /// Conditions, allergies (including food allergies and intolerances),
        /// procedures, lab and urine tests, blood type, and vision and hearing
        /// tests.
        /// Stored as `clinical_records`.
        ClinicalRecords = "clinical_records",
        /// Walking steadiness, speed, step length and asymmetry, and falls.
        /// Stored as `mobility_and_falls`.
        MobilityAndFalls = "mobility_and_falls",
        /// Sound exposure.
        /// Stored as `hearing_exposure`.
        HearingExposure = "hearing_exposure",
        /// Menstrual cycle.
        /// Stored as `menstrual_cycle`.
        MenstrualCycle = "menstrual_cycle",
        /// Pregnancy and menopause.
        /// Stored as `pregnancy_and_menopause`.
        PregnancyAndMenopause = "pregnancy_and_menopause",
        /// Sexual activity.
        /// Stored as `sexual_activity`.
        SexualActivity = "sexual_activity",
        /// Alcohol, tobacco, and other substances.
        /// Stored as `substance_use`.
        SubstanceUse = "substance_use",
        /// Routes, position recordings, and time zone names.
        /// Stored as `location`.
        Location = "location",
        /// Altitude and temperature readings that belong to no workout.
        /// Stored as `environment_exposure`.
        EnvironmentExposure = "environment_exposure",
        /// Name, birth year, sex, units, sport preferences, equipment, and training
        /// schedule.
        /// Stored as `profile_basics`.
        ProfileBasics = "profile_basics",
        /// All free text: workout names and descriptions, notes, tags, comments,
        /// and journal answers.
        /// Stored as `personal_notes`.
        PersonalNotes = "personal_notes",
        /// Attachments and original file fingerprints.
        /// Stored as `attachments_and_files`.
        AttachmentsAndFiles = "attachments_and_files",
        /// Sources and devices.
        /// Stored as `devices_and_connections`.
        DevicesAndConnections = "devices_and_connections",
        /// When each category last arrived and whether a connection needs
        /// attention, with no device names.
        /// Stored as `data_freshness`.
        DataFreshness = "data_freshness",
        /// Emails, provider account IDs, serial numbers, and other people's names.
        /// Never shared.
        /// Stored as `account_identity`.
        AccountIdentity = "account_identity",
        /// Raw sensor readings beyond the recorded quantities.
        /// Stored as `raw_sensor_data`.
        RawSensorData = "raw_sensor_data",
        /// Coaching notes. A coach always sees their own.
        /// Stored as `coaching_notes`.
        CoachingNotes = "coaching_notes",
    }
}

model_enum! {
    /// The group a category is listed under.
    pub enum CategoryGroup {
        /// Stored as `training`.
        Training = "training",
        /// Stored as `recovery_and_daily_life`.
        RecoveryAndDailyLife = "recovery_and_daily_life",
        /// Stored as `body_and_nutrition`.
        BodyAndNutrition = "body_and_nutrition",
        /// Stored as `health`.
        Health = "health",
        /// Reproductive and sexual health, and substances.
        /// Stored as `reproductive_sexual_and_substances`.
        ReproductiveSexualAndSubstances = "reproductive_sexual_and_substances",
        /// Location, personal, and system.
        /// Stored as `location_personal_and_system`.
        LocationPersonalAndSystem = "location_personal_and_system",
    }
}

model_enum! {
    /// How a category is offered to a coach by default (D339).
    pub enum SharingLevel {
        /// On by default when sharing with a coach. The athlete can switch it off.
        /// Stored as `allowed`.
        Allowed = "allowed",
        /// Off by default, shown in the main list.
        /// Stored as `optional`.
        Optional = "optional",
        /// Off by default, listed separately with what it reveals, and confirmed.
        /// Stored as `restricted`.
        Restricted = "restricted",
        /// Off. Shared only with one named person, one category at a time, with an
        /// end date. Never offered to apps or services.
        /// Stored as `private`.
        Private = "private",
        /// No permission can include it.
        /// Stored as `never_shared`.
        NeverShared = "never_shared",
    }
}

model_enum! {
    /// How much of a category a permission shows. Each level includes the
    /// ones before it.
    pub enum DetailLevel {
        /// Only whether data exists and when it last arrived.
        /// Stored as `status`.
        Status = "status",
        /// One value per day or per session.
        /// Stored as `summary`.
        Summary = "summary",
        /// Every reading.
        /// Stored as `detail`.
        Detail = "detail",
    }
}

/// What the published list says about one category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CategoryInfo {
    /// The category.
    pub category: Category,
    /// The group it is listed under.
    pub group: CategoryGroup,
    /// What it covers, in one sentence.
    pub covers: &'static str,
    /// What it reveals about the athlete, for a restricted or private category:
    /// the line shown before the athlete confirms it.
    pub reveals: Option<&'static str>,
    /// The default level of its summary, or `None` when it has no summary level.
    pub summary: Option<SharingLevel>,
    /// The default level of its detail, or `None` when it has no detail level.
    pub detail: Option<SharingLevel>,
}

impl CategoryInfo {
    /// The most open level the category is offered at: the default of its
    /// lowest level that exists. Status follows it.
    pub fn level(&self) -> SharingLevel {
        self.summary.or(self.detail).unwrap_or(SharingLevel::Allowed)
    }

    /// The default level for `detail`, or `None` when the category has no such
    /// level. Status takes the level of the lowest level that exists.
    pub fn level_for(&self, detail: DetailLevel) -> Option<SharingLevel> {
        match detail {
            DetailLevel::Status => Some(self.level()),
            DetailLevel::Summary => self.summary,
            DetailLevel::Detail => self.detail,
        }
    }

    /// The highest level the category has.
    pub fn top_level(&self) -> DetailLevel {
        if self.detail.is_some() {
            DetailLevel::Detail
        } else if self.summary.is_some() {
            DetailLevel::Summary
        } else {
            DetailLevel::Status
        }
    }
}

use CategoryGroup as G;
use SharingLevel::{Allowed as A, NeverShared as N, Optional as O, Private as P, Restricted as R};

const fn info(
    category: Category,
    group: CategoryGroup,
    covers: &'static str,
    reveals: Option<&'static str>,
    summary: Option<SharingLevel>,
    detail: Option<SharingLevel>,
) -> CategoryInfo {
    CategoryInfo { category, group, covers, reveals, summary, detail }
}

/// Every category with its group, what it covers, and its default levels, in
/// published order.
pub const CATEGORIES: &[CategoryInfo] = &[
    info(Category::CompletedWorkouts, G::Training, "Workouts without route or free text: laps, sets, sport, machine, device totals, and benchmark definitions and results.", None, Some(A), None),
    info(Category::WorkoutStreams, G::Training, "Every reading during a workout: its device recordings other than position, and its heart-rate samples.", None, None, Some(A)),
    info(Category::PlannedWorkouts, G::Training, "Training plans, planned sessions, and approvals.", None, Some(A), Some(A)),
    info(Category::GoalsAndEvents, G::Training, "Goals and events.", None, Some(A), Some(A)),
    info(Category::TrainingPerformance, G::Training, "Intensity references such as thresholds, maximum heart rate, and one-rep maxes; VO2max; best efforts; and predictions with their grades.", None, Some(A), Some(A)),
    info(Category::TrainingLoad, G::Training, "Load and strain scores, and saved training reviews.", None, Some(A), Some(A)),
    info(Category::SessionFeedback, G::Training, "Effort, soreness, energy, and sleep-quality ratings.", None, Some(A), None),
    info(Category::DailyRecovery, G::RecoveryAndDailyLife, "Recovery, readiness, stress, and Body Battery scores; nightly SpO2 and breathing averages.", Some("Readings through the day and night can show illness and how the athlete slept."), Some(A), Some(R)),
    info(Category::DailySleep, G::RecoveryAndDailyLife, "Sleep sessions, their stages and totals, and sleep scores.", None, Some(A), None),
    info(Category::SleepTimeline, G::RecoveryAndDailyLife, "Sleep stage by stage, minute by minute.", Some("The exact times the athlete was asleep and awake."), None, Some(R)),
    info(Category::DailyHeart, G::RecoveryAndDailyLife, "Resting heart rate, daily HRV with RMSSD and SDNN kept apart, heart-rate recovery, and walking heart rate.", None, Some(A), None),
    info(Category::ContinuousHeart, G::RecoveryAndDailyLife, "All-day heart rate and beat intervals outside workouts.", Some("Heart rate through the whole day shows sleep, stress, and activity outside training."), None, Some(R)),
    info(Category::DailyActivity, G::RecoveryAndDailyLife, "Steps, active minutes, energy, floors, distance, and daylight.", Some("Minute-by-minute activity shows the athlete's daily routine."), Some(A), Some(R)),
    info(Category::Temperature, G::RecoveryAndDailyLife, "Skin, wrist, and body temperature and their deviations, and score parts that come only from temperature.", Some("Temperature can reveal cycle phase, pregnancy, and illness."), Some(R), Some(R)),
    info(Category::BodySize, G::BodyAndNutrition, "Height and body weight.", None, Some(O), None),
    info(Category::BodyComposition, G::BodyAndNutrition, "Body fat, lean mass, and similar.", None, Some(O), None),
    info(Category::Nutrition, G::BodyAndNutrition, "What the athlete ate or drank, and readings of it; the athlete's diets and foods avoided; and daily nutrition targets.", None, Some(O), Some(O)),
    info(Category::InjuryIllness, G::Health, "Injury and illness reports.", None, Some(O), Some(O)),
    info(Category::MoodAndStressReports, G::Health, "Mood and stress the athlete reported.", None, Some(O), None),
    info(Category::BloodPressure, G::Health, "Blood pressure.", Some("Blood pressure is medical data."), Some(R), Some(R)),
    info(Category::GlucoseMetabolic, G::Health, "Blood glucose and similar.", Some("Glucose readings can reveal diabetes and diet."), Some(R), Some(R)),
    info(Category::CardiacMedical, G::Health, "ECG (heart rhythm tracings), AFib (atrial fibrillation) and other rhythm alerts, blood-pressure alerts, and vascular age.", Some("Heart conditions."), Some(P), Some(P)),
    info(Category::RespiratoryMedical, G::Health, "Lung function, sleep apnea index, and snoring.", Some("Breathing conditions."), Some(P), Some(P)),
    info(Category::Symptoms, G::Health, "Symptoms.", Some("What the athlete felt when unwell."), Some(P), Some(P)),
    info(Category::MentalHealth, G::Health, "State of mind, PHQ-9 and GAD-7 questionnaire scores for depression and anxiety, and mindfulness.", Some("Mental health."), Some(P), Some(P)),
    info(Category::Medications, G::Health, "Medications, immunizations, inhalers, and insulin.", Some("What medicines the athlete takes."), Some(P), Some(P)),
    info(Category::ClinicalRecords, G::Health, "Conditions, allergies (including food allergies and intolerances), procedures, lab and urine tests, blood type, and vision and hearing tests.", Some("Medical history."), Some(P), Some(P)),
    info(Category::MobilityAndFalls, G::Health, "Walking steadiness, speed, step length and asymmetry, and falls.", Some("Changes in how the athlete walks, and falls."), Some(P), Some(P)),
    info(Category::HearingExposure, G::Health, "Sound exposure.", Some("Where and how long the athlete was in loud places."), Some(P), Some(P)),
    info(Category::MenstrualCycle, G::ReproductiveSexualAndSubstances, "Menstrual cycle.", Some("Cycle days and symptoms."), Some(P), Some(P)),
    info(Category::PregnancyAndMenopause, G::ReproductiveSexualAndSubstances, "Pregnancy and menopause.", Some("Pregnancy and menopause."), Some(P), Some(P)),
    info(Category::SexualActivity, G::ReproductiveSexualAndSubstances, "Sexual activity.", Some("Sexual activity."), Some(P), Some(P)),
    info(Category::SubstanceUse, G::ReproductiveSexualAndSubstances, "Alcohol, tobacco, and other substances.", Some("Alcohol and other substances."), Some(P), Some(P)),
    info(Category::Location, G::LocationPersonalAndSystem, "Routes, position recordings, and time zone names.", Some("Where the athlete lives, trains, and travels."), Some(R), Some(R)),
    info(Category::EnvironmentExposure, G::LocationPersonalAndSystem, "Altitude and temperature readings that belong to no workout.", Some("Readings through a session can hint at where it took place."), Some(O), Some(R)),
    info(Category::ProfileBasics, G::LocationPersonalAndSystem, "Name, birth year, sex, units, sport preferences, equipment, and training schedule.", None, Some(O), None),
    info(Category::PersonalNotes, G::LocationPersonalAndSystem, "All free text: workout names and descriptions, notes, tags, comments, and journal answers.", Some("Anything the athlete wrote, which can be about anything."), Some(P), Some(P)),
    info(Category::AttachmentsAndFiles, G::LocationPersonalAndSystem, "Attachments and original file fingerprints.", Some("Photos and files can show places and people."), Some(R), Some(R)),
    info(Category::DevicesAndConnections, G::LocationPersonalAndSystem, "Sources and devices.", None, Some(O), None),
    info(Category::DataFreshness, G::LocationPersonalAndSystem, "When each category last arrived and whether a connection needs attention, with no device names.", None, None, None),
    info(Category::AccountIdentity, G::LocationPersonalAndSystem, "Emails, provider account IDs, serial numbers, and other people's names.", None, Some(N), None),
    info(Category::RawSensorData, G::LocationPersonalAndSystem, "Raw sensor readings beyond the recorded quantities.", Some("Raw sensor signals."), None, Some(P)),
    info(Category::CoachingNotes, G::LocationPersonalAndSystem, "Coaching notes. A coach always sees their own; other coaches' notes need this category.", None, Some(O), None),
];

/// What the published list says about `category`.
pub fn category_info(category: Category) -> &'static CategoryInfo {
    CATEGORIES.iter().find(|info| info.category == category).expect("every category is listed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_is_listed_once_in_published_order() {
        let listed: Vec<Category> = CATEGORIES.iter().map(|info| info.category).collect();
        assert_eq!(listed, Category::ALL);
    }

    #[test]
    fn a_restricted_or_private_category_says_what_it_reveals() {
        for info in CATEGORIES {
            let guarded = [info.summary, info.detail]
                .into_iter()
                .flatten()
                .any(|level| matches!(level, SharingLevel::Restricted | SharingLevel::Private));
            assert_eq!(guarded, info.reveals.is_some(), "{}", info.category);
        }
    }
}
