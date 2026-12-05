//! One writer for every GPS route a reader finds (D348–D350).
//!
//! A GPS route is a `position` device recording linked to its workout. When
//! the points carry altitude, speed, or distance, each becomes its own
//! recording. A reader keeps the points D175's rules keep, turns each into a
//! [`RoutePoint`], and uses this module in three steps:
//!
//! 1. [`PlannedRoute::new`] plans the recordings. A recording keeps each
//!    point's instant, and its `input_start_timestamp` keeps the UTC offset the
//!    source wrote. Where the offset changes inside the route, each offset gets
//!    recordings of its own.
//! 2. [`PlannedRoute::summary`] gives the kilometre splits and elevation gain
//!    from those readings, with the core's arithmetic, and [`add_summary`] puts
//!    them on the workout before the reader adds it.
//! 3. [`PlannedRoute::add`] adds the recordings to the sink, linked to the
//!    workout by its planned record ID, and reports per-point values that no
//!    recording holds, such as course and accuracy, as left out.
//!
//! Keys follow the FIT reader's: a keyed route's recording is
//! `{workout key}:recording:{name}`. A provider route such as Apple Health
//! keys its workout by source and start, so its recording is
//! `["device_recording", source, name, workout start]`, numbered as the
//! workout's key is. The name is the quantity, such as `position`, with `:2`,
//! `:3`, and so on for each later UTC offset. Migration step 10 writes the same
//! keys for a route it moves, with `athleticstandard_core::route::recording_import_key`.

use std::collections::BTreeMap;

use athleticstandard_core::route::{self, RouteRecording, RouteRecordingBase};

use crate::error::{Error, Result};
use crate::json::{Map, Value};
use crate::model::{
    FieldBasis, ReceivedAtBasis, RecordData, RecordType, RecordingQuantity, RouteSummariesBasis, ValueBasis,
    WorkoutSessionData, WorkoutSessionSegment,
};

use super::candidate::{source_reported_summaries, Aggregate, Candidate, KeyPart, MatchKey, Section};
use super::provider::{CandidateSink, ReportKind};
use super::shared::keyed_candidate;

pub use athleticstandard_core::route::{RoutePoint, RouteSplit, RouteSummary};

/// The skip reason a provider route counts per-point values under.
pub const LEFT_OUT_REASON: &str = "route point values that no recording holds";

/// How the recordings of one route are found again on a later import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteKey<'a> {
    /// A keyed route's workout key, such as a Garmin file name or a Strava
    /// activity ID. Each recording's key is `{workout key}:recording:{name}`.
    Keyed(&'a str),
    /// A provider route that keys its workout by source and start, such as
    /// Apple Health. Each recording's key is `["device_recording", source,
    /// name, workout start]`, numbered as the workout's key is.
    Session {
        /// The workout's `start_at`.
        workout_start: &'a str,
    },
}

impl RouteKey<'_> {
    fn match_key(&self, name: &str) -> MatchKey {
        match self {
            RouteKey::Keyed(workout_key) => MatchKey::literal(format!("{workout_key}:recording:{name}")),
            RouteKey::Session { workout_start } => MatchKey::numbered(vec![
                KeyPart::text("device_recording"),
                KeyPart::Source,
                KeyPart::text(name),
                KeyPart::text(*workout_start),
            ]),
        }
    }
}

/// The planned recordings of one route.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedRoute {
    recordings: Vec<RouteRecording>,
    /// Per-point values no recording holds: name and count, in the order the
    /// names first appear.
    left_out: Vec<(String, u64)>,
}

impl PlannedRoute {
    /// Plan the recordings of a route's points for a workout from
    /// `source_id`. `value_basis` is the workout's value basis. The
    /// recordings name their workout when they are added.
    pub fn new(points: Vec<RoutePoint>, source_id: &str, received_at: &str, value_basis: ValueBasis) -> PlannedRoute {
        let base = RouteRecordingBase {
            source_id: source_id.to_string(),
            received_at: received_at.to_string(),
            received_at_basis: ReceivedAtBasis::ImportTime,
            value_basis: Some(value_basis),
            // Filled in by `add`, once the workout has its planned ID.
            workout_session_id: String::new(),
        };
        let mut counts: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
        for point in &points {
            for name in &point.left_out {
                let next = counts.len();
                counts.entry(name.as_str()).or_insert((next, 0)).1 += 1;
            }
        }
        let mut left_out: Vec<(usize, String, u64)> =
            counts.into_iter().map(|(name, (order, count))| (order, name.to_string(), count)).collect();
        left_out.sort_by_key(|(order, _, _)| *order);
        PlannedRoute {
            recordings: route::plan_recordings(&points, &base),
            left_out: left_out.into_iter().map(|(_, name, count)| (name, count)).collect(),
        }
    }

    /// True when the route has no point.
    pub fn is_empty(&self) -> bool {
        self.recordings.is_empty()
    }

    /// The number of position readings: the route points stored.
    pub fn position_count(&self) -> usize {
        self.recordings
            .iter()
            .filter(|recording| recording.quantity == RecordingQuantity::Position)
            .map(|recording| recording.readings.len())
            .sum()
    }

    /// The quantities the route has recordings of, each once.
    pub fn quantities(&self) -> Vec<RecordingQuantity> {
        let mut out = Vec::new();
        for recording in &self.recordings {
            if !out.contains(&recording.quantity) {
                out.push(recording.quantity);
            }
        }
        out
    }

    /// The splits and elevation gain of the route, read from its position
    /// and altitude readings by the core (D350).
    pub fn summary(&self) -> Option<RouteSummary> {
        route::summarize_recordings(&self.recordings)
    }

    /// The recordings as candidates, linked to the workout with the planned
    /// record ID `workout_id` and keyed by `key`.
    pub fn candidates(&self, workout_id: &str, key: RouteKey<'_>) -> Vec<Candidate> {
        self.recordings
            .iter()
            .map(|recording| {
                let mut data = recording.data.clone();
                data.workout_session_id = Some(workout_id.to_string());
                Candidate::new(RecordData::DeviceRecording(data), key.match_key(&recording.key_name()), Section::Sample)
                    .with_readings(recording.readings.clone())
            })
            .collect()
    }

    /// Report the per-point values no recording holds. A provider route,
    /// such as Apple Health, counts each under [`LEFT_OUT_REASON`]. A keyed
    /// route adds one left-out line that starts with `label`.
    pub fn report_left_out(&self, sink: &mut CandidateSink<'_>, label: &str) {
        if self.left_out.is_empty() {
            return;
        }
        if sink.route().report == ReportKind::Provider {
            for (name, count) in &self.left_out {
                sink.skip(LEFT_OUT_REASON, name);
                if *count > 1 {
                    sink.skip_count(LEFT_OUT_REASON, count - 1);
                }
            }
            return;
        }
        let total: u64 = self.left_out.iter().map(|(_, count)| count).sum();
        let names: Vec<&str> = self.left_out.iter().map(|(name, _)| name.as_str()).collect();
        let values = if total == 1 { "value" } else { "values" };
        sink.leave_out(format!(
            "{label}: left out {total} route point {values} that no recording holds: {}",
            names.join(", ")
        ));
    }

    /// Add the recordings to the sink, linked to the workout with the planned
    /// record ID `workout_id`, and report what was left out. `label` starts a
    /// keyed route's left-out line, such as the file name.
    pub fn add(&self, sink: &mut CandidateSink<'_>, workout_id: &str, key: RouteKey<'_>, label: &str) -> Result<()> {
        self.report_left_out(sink, label);
        for candidate in self.candidates(workout_id, key) {
            sink.add(candidate)?;
        }
        Ok(())
    }
}

/// Put a route's splits and elevation gain on a workout, as Apple Health
/// workouts get them (D38, D350). The splits become the workout's segments
/// when it has none, such as laps the athlete pressed. The climb becomes an
/// `elevation_gain` summary when it is more than 0 and the workout states no
/// climb of its own. Either marks `field_basis.route_summaries` as
/// `calculated_on_import`. Returns true when the workout changed.
pub fn add_summary(workout: &mut WorkoutSessionData, summary: &RouteSummary) -> bool {
    let mut changed = false;
    let has_laps = workout.segments.as_ref().is_some_and(|segments| !segments.is_empty());
    if !has_laps && !summary.splits.is_empty() {
        workout.segments = Some(
            summary
                .splits
                .iter()
                .map(|split| WorkoutSessionSegment {
                    label: split.label.clone(),
                    start_offset_ms: None,
                    end_offset_ms: None,
                    source_reported_summaries: source_reported_summaries(&[
                        Aggregate { name: "duration_s".into(), value: split.duration_s, input: None },
                        Aggregate { name: "distance_m".into(), value: split.distance_m, input: None },
                    ]),
                })
                .collect(),
        );
        changed = true;
    }
    let states_climb = workout.source_reported_summaries.iter().any(|summary| summary.summary_type == "elevation_gain");
    if summary.elevation_gain_m > 0.0 && !states_climb {
        workout.source_reported_summaries.extend(source_reported_summaries(&[Aggregate {
            name: "elevation_gain_m".into(),
            value: summary.elevation_gain_m,
            input: None,
        }]));
        changed = true;
    }
    if changed {
        let basis = workout.field_basis.get_or_insert(FieldBasis {
            activity_type: None,
            value: None,
            route_summaries: None,
            machine: None,
        });
        basis.route_summaries = Some(RouteSummariesBasis::CalculatedOnImport);
    }
    changed
}

/// [`add_summary`] for a workout's data as JSON, such as a FIT reader builds
/// it. Data that is not yet a valid workout is left as it is, so the
/// workout's own checks report what is wrong with it.
pub fn add_summary_to_data(data: &mut Map<String, Value>, summary: &RouteSummary) {
    let Ok(RecordData::WorkoutSession(mut workout)) =
        RecordData::decode(RecordType::WorkoutSession, &Value::Object(data.clone()))
    else {
        return;
    };
    if add_summary(&mut workout, summary) {
        if let Value::Object(map) = RecordData::WorkoutSession(workout).to_value() {
            *data = map;
        }
    }
}

/// The quantity names a keyed route reports as understood for a route's
/// recordings, beside `route`: `altitude`, `speed`, and `distance`, as the
/// FIT reader names them.
fn understood_names(route: &PlannedRoute) -> Vec<&'static str> {
    route
        .quantities()
        .into_iter()
        .filter(|quantity| *quantity != RecordingQuantity::Position)
        .map(RecordingQuantity::as_str)
        .collect()
}

/// Add a keyed route's workout, whose data may carry `route` as older
/// readers stored it, and return its planned record ID.
///
/// The 2.1.0 checks and the record model run on the workout with its route,
/// so a route point that cannot be stored refuses the import with the same
/// words as before. Then the route leaves the workout: its points become
/// recordings linked to it, keyed from `key`, and their splits and elevation
/// gain join the workout (D348–D350). `label` starts a left-out line, such as
/// the file name.
pub fn add_keyed_workout(
    sink: &mut CandidateSink<'_>,
    data: Map<String, Value>,
    key: &str,
    label: &str,
) -> Result<String> {
    let mut candidate = keyed_candidate(RecordType::WorkoutSession, data, key)?;
    let RecordData::WorkoutSession(workout) = &mut candidate.data else {
        return Err(Error::other("A keyed workout decoded as another record type"));
    };
    let points: Vec<RoutePoint> =
        workout.route.take().unwrap_or_default().iter().filter_map(RoutePoint::from_stored).collect();
    let value_basis = workout.field_basis.as_ref().and_then(|basis| basis.value).unwrap_or(ValueBasis::Provider);
    let planned = PlannedRoute::new(points, &workout.source_id, sink.received_at(), value_basis);
    if let Some(summary) = planned.summary() {
        add_summary(workout, &summary);
    }
    let workout_id = sink.add_with_id(candidate)?;
    for name in understood_names(&planned) {
        sink.understood(name);
    }
    planned.add(sink, &workout_id, RouteKey::Keyed(key), label)?;
    Ok(workout_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::time;

    fn point(at: &str, latitude: f64) -> RoutePoint {
        RoutePoint::new(time::parse_utc_timestamp(at).unwrap(), latitude, -105.0)
    }

    #[test]
    fn values_no_recording_holds_are_counted_by_name() {
        let mut first = point("2026-08-09T15:00:00.000Z", 40.0);
        first.left_out = vec!["course".into(), "hdop".into()];
        let mut second = point("2026-08-09T15:00:05.000Z", 40.001);
        second.left_out = vec!["course".into()];
        let planned =
            PlannedRoute::new(vec![first, second], "source", "2026-08-09T16:00:00.000Z", ValueBasis::Provider);
        assert_eq!(planned.left_out, [("course".to_string(), 2), ("hdop".to_string(), 1)]);
        assert_eq!(planned.position_count(), 2);
        assert_eq!(planned.quantities(), [RecordingQuantity::Position]);
    }

    #[test]
    fn keys_follow_the_fit_reader_and_the_workout_key() {
        let planned = PlannedRoute::new(
            vec![point("2026-08-09T15:00:00.000Z", 40.0)],
            "source",
            "2026-08-09T16:00:00.000Z",
            ValueBasis::Provider,
        );
        let keyed = planned.candidates("workout", RouteKey::Keyed("ride.gpx"));
        assert_eq!(keyed[0].key, MatchKey::literal("ride.gpx:recording:position"));
        let RecordData::DeviceRecording(data) = &keyed[0].data else { panic!() };
        assert_eq!(data.workout_session_id.as_deref(), Some("workout"));
        let session = planned.candidates("workout", RouteKey::Session { workout_start: "2026-08-09T15:00:00.000Z" });
        assert_eq!(
            session[0].key,
            MatchKey::numbered(vec![
                KeyPart::text("device_recording"),
                KeyPart::Source,
                KeyPart::text("position"),
                KeyPart::text("2026-08-09T15:00:00.000Z"),
            ])
        );
        assert_eq!(session[0].route_points(), 1);
    }
}
