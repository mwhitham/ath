//! A source's activity label as `sport` and `machine` (D295, D297, D323).
//!
//! Each importer fills a workout's `sport` and `machine` from the source's own
//! label first; matching then fills an unknown machine from the athlete's
//! saved default (`rules::fill_machine_default`). The tables follow the device
//! settings study (`build-history/v3.0.0/appendix/device-settings-study.md`):
//!
//! - A sport with no machine variant, such as swimming or strength, has
//!   machine `none`.
//! - A label that says the machine gives it, such as a treadmill run or a
//!   virtual ride. A smart trainer is `stationary_bike` (D323, rule 3).
//! - A label that does not say where the athlete was gives `unknown`, which
//!   never matches a threshold automatically (D295).
//! - HIIT, cross training, and similar labels are `functional_fitness`
//!   (D323, rule 5). Elliptical and stair machines are `other` with machine
//!   `other`. Any other label is `other` with machine `unknown`; the label
//!   itself stays in `activity_type`.

use crate::json::Value;
use crate::model::{Machine, Sport};

use Machine as M;

/// An Apple `HKWorkoutActivityType`, lowercased without its prefix, with the
/// workout's `HKIndoorWorkout` flag (study section 2.4).
pub fn apple(activity: &str, indoor: Option<bool>) -> Option<(Sport, Machine)> {
    if activity.is_empty() {
        return None;
    }
    let place = |outdoor: Machine, inside: Machine| match indoor {
        Some(true) => inside,
        Some(false) => outdoor,
        None => M::Unknown,
    };
    Some(match activity {
        "running" => (Sport::Running, place(M::None, M::Unknown)),
        "walking" | "hiking" => (Sport::Walking, place(M::None, M::Unknown)),
        "cycling" => (Sport::Cycling, place(M::None, M::StationaryBike)),
        "rowing" => (Sport::Rowing, place(M::None, M::RowingMachine)),
        "crosscountryskiing" => (Sport::CrossCountrySkiing, place(M::None, M::Unknown)),
        "swimming" => (Sport::Swimming, M::None),
        "traditionalstrengthtraining" | "functionalstrengthtraining" => (Sport::Strength, M::None),
        "crosstraining" | "highintensityintervaltraining" => (Sport::FunctionalFitness, M::None),
        "elliptical" | "stairclimbing" => (Sport::Other, M::Other),
        _ => (Sport::Other, M::Unknown),
    })
}

/// A WHOOP `Activity name`, lowercased (study section 4). WHOOP names the
/// machine only for spin.
pub fn whoop(activity: &str) -> Option<(Sport, Machine)> {
    let activity = activity.trim();
    if activity.is_empty() {
        return None;
    }
    Some(match activity {
        "running" | "track & field" => (Sport::Running, M::Unknown),
        "cycling" | "mountain biking" => (Sport::Cycling, M::Unknown),
        "spin" => (Sport::Cycling, M::StationaryBike),
        "rowing" => (Sport::Rowing, M::Unknown),
        "walking" | "hiking/rucking" | "hiking" => (Sport::Walking, M::Unknown),
        "swimming" => (Sport::Swimming, M::None),
        "weightlifting" | "powerlifting" | "strength trainer" => (Sport::Strength, M::None),
        "functional fitness" | "crossfit" | "hiit" => (Sport::FunctionalFitness, M::None),
        "cross country skiing" => (Sport::CrossCountrySkiing, M::Unknown),
        "elliptical" | "stairmaster" => (Sport::Other, M::Other),
        _ => (Sport::Other, M::Unknown),
    })
}

/// A Garmin Connect `activityType.typeKey` (study section 3, with the FIT
/// rules of section 1.3).
pub fn garmin(type_key: &str) -> Option<(Sport, Machine)> {
    if type_key.is_empty() {
        return None;
    }
    Some(match type_key {
        "running" | "street_running" | "trail_running" | "track_running" => (Sport::Running, M::None),
        "treadmill_running" | "virtual_run" => (Sport::Running, M::Treadmill),
        "indoor_running" => (Sport::Running, M::Unknown),
        "cycling" | "road_biking" | "mountain_biking" | "gravel_cycling" | "cyclocross" => (Sport::Cycling, M::None),
        "indoor_cycling" | "virtual_ride" => (Sport::Cycling, M::StationaryBike),
        "swimming" | "lap_swimming" | "open_water_swimming" => (Sport::Swimming, M::None),
        "walking" | "casual_walking" | "speed_walking" | "hiking" => (Sport::Walking, M::None),
        "indoor_walking" => (Sport::Walking, M::Unknown),
        "rowing" => (Sport::Rowing, M::None),
        "indoor_rowing" => (Sport::Rowing, M::RowingMachine),
        "cross_country_skiing" | "cross_country_skiing_ws" | "skate_skiing_ws" => (Sport::CrossCountrySkiing, M::None),
        "strength_training" => (Sport::Strength, M::None),
        "hiit" => (Sport::FunctionalFitness, M::None),
        "elliptical" | "stair_climbing" => (Sport::Other, M::Other),
        _ => (Sport::Other, M::Unknown),
    })
}

/// A Strava `Activity Type` (study section 6). A ride or run does not say
/// whether it was on a trainer or treadmill, so its machine is unknown.
pub fn strava(activity_type: &str) -> Option<(Sport, Machine)> {
    let label = activity_type.trim();
    if label.is_empty() {
        return None;
    }
    Some(match label {
        "Run" | "Trail Run" => (Sport::Running, M::Unknown),
        "Virtual Run" => (Sport::Running, M::Treadmill),
        "Ride" | "Mountain Bike Ride" | "Gravel Ride" => (Sport::Cycling, M::Unknown),
        "Virtual Ride" => (Sport::Cycling, M::StationaryBike),
        "Walk" => (Sport::Walking, M::Unknown),
        "Hike" => (Sport::Walking, M::None),
        "Swim" => (Sport::Swimming, M::None),
        "Rowing" => (Sport::Rowing, M::Unknown),
        "Nordic Ski" => (Sport::CrossCountrySkiing, M::None),
        "Weight Training" => (Sport::Strength, M::None),
        "Crossfit" | "HIIT" | "High Intensity Interval Training" => (Sport::FunctionalFitness, M::None),
        "Elliptical" | "StairStepper" | "Stair-Stepper" => (Sport::Other, M::Other),
        _ => (Sport::Other, M::Unknown),
    })
}

/// Put a label's sport and machine into a workout's data, with
/// `field_basis.machine: source`.
pub fn fill(data: &mut crate::json::Map<String, Value>, labels: Option<(Sport, Machine)>) {
    let Some((sport, machine)) = labels else { return };
    data.insert("sport".into(), Value::String(sport.as_str().into()));
    data.insert("machine".into(), Value::String(machine.as_str().into()));
    let basis = data.entry("field_basis").or_insert_with(|| Value::Object(Default::default()));
    if let Value::Object(basis) = basis {
        basis.insert("machine".into(), Value::String("source".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_that_does_not_say_where_gives_an_unknown_machine() {
        assert_eq!(apple("running", None), Some((Sport::Running, M::Unknown)));
        assert_eq!(apple("running", Some(false)), Some((Sport::Running, M::None)));
        assert_eq!(apple("cycling", Some(true)), Some((Sport::Cycling, M::StationaryBike)));
        assert_eq!(apple("rowing", Some(true)), Some((Sport::Rowing, M::RowingMachine)));
        assert_eq!(apple("highintensityintervaltraining", None), Some((Sport::FunctionalFitness, M::None)));
        assert_eq!(apple("yoga", Some(true)), Some((Sport::Other, M::Unknown)));
        assert_eq!(whoop("spin"), Some((Sport::Cycling, M::StationaryBike)));
        assert_eq!(whoop("running"), Some((Sport::Running, M::Unknown)));
        assert_eq!(garmin("virtual_ride"), Some((Sport::Cycling, M::StationaryBike)));
        assert_eq!(garmin("indoor_rowing"), Some((Sport::Rowing, M::RowingMachine)));
        assert_eq!(strava("Virtual Ride"), Some((Sport::Cycling, M::StationaryBike)));
        assert_eq!(strava("Rowing"), Some((Sport::Rowing, M::Unknown)));
        assert_eq!(strava(""), None);
    }
}
