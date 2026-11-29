//! 3.0.0 changes to the Apple, WHOOP, and Strava imports (spec section 7;
//! D297, D303, D304, D305, D310, D323). Every input is invented.

mod fit_support;
mod import_support;

use std::io::Write;
use std::path::Path;

use athleticstandard::import::{self, ImportOptions, SharedImport};
use athleticstandard::json::{self, Value};
use athleticstandard::model::*;
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::{Changes, NewRecord, Store};
use fit_support::{fit_time, FitWriter, V};
use import_support::{direct, new_store, repository_root, TempDir};

fn options(received_at: &str) -> ImportOptions {
    ImportOptions { received_at: Some(received_at.to_string()) }
}

fn records(store: &Store, record_type: RecordType) -> Vec<RecordData> {
    store
        .list_records(&ListOptions { record_type: Some(record_type), include_deleted: false, limit: 1000 })
        .unwrap()
        .into_iter()
        .map(|record| record.data)
        .collect()
}

fn workouts(store: &Store) -> Vec<WorkoutSessionData> {
    records(store, RecordType::WorkoutSession)
        .into_iter()
        .map(|data| match data {
            RecordData::WorkoutSession(data) => data,
            _ => unreachable!(),
        })
        .collect()
}

fn recordings(store: &Store) -> Vec<(String, DeviceRecordingData)> {
    store
        .list_records(&ListOptions {
            record_type: Some(RecordType::DeviceRecording),
            include_deleted: false,
            limit: 1000,
        })
        .unwrap()
        .into_iter()
        .map(|record| match record.data {
            RecordData::DeviceRecording(data) => (record.record_id, data),
            _ => unreachable!(),
        })
        .collect()
}

fn references(store: &Store) -> Vec<IntensityReferenceData> {
    records(store, RecordType::IntensityReference)
        .into_iter()
        .map(|data| match data {
            RecordData::IntensityReference(data) => data,
            _ => unreachable!(),
        })
        .collect()
}

fn summary(workout: &WorkoutSessionData, name: &str) -> (f64, String) {
    let found = workout.source_reported_summaries.iter().find(|summary| summary.summary_type == name).unwrap();
    (found.standard_value, found.standard_unit.clone())
}

fn write(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn apple_export() -> String {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<HealthData>\n");
    // Apple's threshold estimate: the second is the same value, the third a new one.
    for (day, watts) in [("01", 231), ("08", 231), ("15", 236)] {
        xml.push_str(&format!(
            " <Record type=\"HKQuantityTypeIdentifierCyclingFunctionalThresholdPower\" sourceName=\"Demo Watch\" unit=\"W\" startDate=\"2026-06-{day} 06:00:00 -0700\" endDate=\"2026-06-{day} 06:00:00 -0700\" value=\"{watts}\"/>\n"
        ));
    }
    for second in 0..6 {
        xml.push_str(&format!(
            " <Record type=\"HKQuantityTypeIdentifierCyclingPower\" sourceName=\"Demo Watch\" unit=\"W\" startDate=\"2026-06-14 08:00:0{second} -0500\" endDate=\"2026-06-14 08:00:0{} -0500\" value=\"{}\"/>\n",
            second + 1,
            200 + second
        ));
    }
    for (second, rpm) in [(0, 86), (5, 90)] {
        xml.push_str(&format!(
            " <Record type=\"HKQuantityTypeIdentifierCyclingCadence\" sourceName=\"Demo Watch\" unit=\"count/min\" startDate=\"2026-06-14 08:00:0{second} -0500\" endDate=\"2026-06-14 08:00:0{second} -0500\" value=\"{rpm}\"/>\n"
        ));
    }
    xml.push_str(" <Record type=\"HKQuantityTypeIdentifierCyclingSpeed\" sourceName=\"Demo Watch\" unit=\"km/hr\" startDate=\"2026-06-14 08:00:02 -0500\" endDate=\"2026-06-14 08:00:02 -0500\" value=\"36\"/>\n");
    // A reading outside every workout.
    xml.push_str(" <Record type=\"HKQuantityTypeIdentifierCyclingPower\" sourceName=\"Demo Watch\" unit=\"W\" startDate=\"2026-06-14 10:00:00 -0500\" endDate=\"2026-06-14 10:00:01 -0500\" value=\"150\"/>\n");
    xml.push_str(concat!(
        " <Workout workoutActivityType=\"HKWorkoutActivityTypeCycling\" duration=\"40\" durationUnit=\"min\" sourceName=\"Demo Watch\" startDate=\"2026-06-14 08:00:00 -0500\" endDate=\"2026-06-14 08:40:00 -0500\">\n",
        "  <MetadataEntry key=\"HKIndoorWorkout\" value=\"1\"/>\n",
        "  <MetadataEntry key=\"HKWeatherTemperature\" value=\"66.2 degF\"/>\n",
        "  <MetadataEntry key=\"HKWeatherHumidity\" value=\"7600 %\"/>\n",
        "  <MetadataEntry key=\"HKElevationAscended\" value=\"1234 cm\"/>\n",
        "  <WorkoutEvent type=\"HKWorkoutEventTypePause\" date=\"2026-06-14 08:00:03 -0500\"/>\n",
        "  <WorkoutEvent type=\"HKWorkoutEventTypeResume\" date=\"2026-06-14 08:00:04 -0500\"/>\n",
        "  <WorkoutStatistics type=\"HKQuantityTypeIdentifierActiveEnergyBurned\" startDate=\"2026-06-14 08:00:00 -0500\" endDate=\"2026-06-14 08:40:00 -0500\" sum=\"321\" unit=\"kcal\"/>\n",
        "  <WorkoutStatistics type=\"HKQuantityTypeIdentifierCyclingPower\" startDate=\"2026-06-14 08:00:00 -0500\" endDate=\"2026-06-14 08:40:00 -0500\" average=\"202.5\" minimum=\"200\" maximum=\"205\" unit=\"W\"/>\n",
        "  <WorkoutStatistics type=\"HKQuantityTypeIdentifierCyclingCadence\" startDate=\"2026-06-14 08:00:00 -0500\" endDate=\"2026-06-14 08:40:00 -0500\" average=\"88\" maximum=\"95\" unit=\"count/min\"/>\n",
        " </Workout>\n",
        "</HealthData>\n"
    ));
    xml
}

#[test]
fn an_apple_ride_has_sport_environment_totals_recordings_and_a_threshold() {
    let directory = TempDir::new();
    let input = directory.path().join("input");
    write(&input.join("export.xml"), apple_export().as_bytes());
    let mut store = new_store(directory.path());
    let preview = import::preview(&store, &input, &options("2026-06-20T12:00:00.000Z")).unwrap();
    assert!(preview.conflicts.is_empty(), "{:?}", preview.conflicts);
    let outside = preview.skipped.iter().find(|(reason, _)| reason == "cycling readings outside any workout");
    assert_eq!(outside.map(|(_, skip)| skip.count), Some(1));
    preview.apply(&mut store).unwrap();

    let workout = &workouts(&store)[0];
    assert_eq!((workout.sport, workout.machine), (Some(Sport::Cycling), Some(Machine::StationaryBike)));
    assert_eq!(workout.field_basis.as_ref().unwrap().machine, Some(MachineBasis::Source));
    let environment = workout.environment.as_ref().unwrap();
    assert_eq!(
        (environment.temperature_c, environment.humidity_pct, environment.indoor),
        (Some(19.0), Some(76.0), Some(true))
    );
    assert_eq!(summary(workout, "energy"), (321.0, "kcal".into()));
    assert_eq!(summary(workout, "average_power"), (202.5, "W".into()));
    assert_eq!(summary(workout, "max_power"), (205.0, "W".into()));
    assert_eq!(summary(workout, "average_cadence"), (88.0, "rpm".into()));
    assert_eq!(summary(workout, "elevation_gain"), (12.34, "m".into()));

    let workout_id = store
        .list_records(&ListOptions { record_type: Some(RecordType::WorkoutSession), include_deleted: false, limit: 1 })
        .unwrap()[0]
        .record_id
        .clone();
    let all = recordings(&store);
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|(_, data)| data.workout_session_id.as_deref() == Some(workout_id.as_str())));
    let (power_id, power) = all.iter().find(|(_, data)| data.quantity == RecordingQuantity::Power).unwrap();
    assert_eq!((power.reading_kind, power.reading_count, power.unit.as_str()), (ReadingKind::IntervalHeld, 6, "W"));
    let pause = &power.pauses.as_ref().unwrap()[0];
    assert_eq!((pause.start_offset_ms, pause.end_offset_ms), (3000, 4000));
    let readings = store.recording_readings(power_id, None).unwrap();
    assert_eq!(readings[5], Reading { offset_ms: 5000, value: ReadingValue::Number(205.0), duration_ms: Some(1000) });
    let (_, speed) = all.iter().find(|(_, data)| data.quantity == RecordingQuantity::Speed).unwrap();
    let speed_id = &all.iter().find(|(_, data)| data.quantity == RecordingQuantity::Speed).unwrap().0;
    assert_eq!(speed.reading_kind, ReadingKind::Instant);
    assert_eq!(store.recording_readings(speed_id, None).unwrap()[0].value, ReadingValue::Number(10.0));

    // Two threshold estimates: the repeat of 231 W is not written again (D303).
    let mut thresholds: Vec<(String, f64)> =
        references(&store).into_iter().map(|reference| (reference.effective_date, reference.value)).collect();
    thresholds.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(thresholds, [("2026-06-01".to_string(), 231.0), ("2026-06-15".to_string(), 236.0)]);
    let threshold = &references(&store)[0];
    assert_eq!(
        (threshold.sport, threshold.machine, threshold.basis),
        (Some(Sport::Cycling), Some(Machine::Unknown), IntensityBasis::Device)
    );

    // The same export again writes nothing.
    let again = import::preview(&store, &input, &options("2026-06-21T12:00:00.000Z")).unwrap();
    assert_eq!((again.new_record_count(), again.changed_record_count()), (0, 0));
}

fn whoop_export(directory: &Path) -> std::path::PathBuf {
    let source = repository_root().join("tests/fixtures/exports/whoop");
    let target = directory.join("whoop");
    std::fs::create_dir_all(&target).unwrap();
    for name in ["physiological_cycles.csv", "sleeps.csv"] {
        std::fs::copy(source.join(name), target.join(name)).unwrap();
    }
    write(
        &target.join("journal_entries.csv"),
        concat!(
            "Cycle start time,Cycle end time,Cycle timezone,Question text,Answered yes,Notes\n",
            "2026-08-08 22:10:00,2026-08-09 06:20:00,UTC-07:00,Feeling sick or unwell?,true,\n",
            "2026-08-08 22:10:00,2026-08-09 06:20:00,UTC-07:00,Have any injuries or pain?,true,left knee\n",
            "2026-08-09 22:10:00,2026-08-10 06:20:00,UTC-07:00,Have any injuries or pain?,false,\n",
        )
        .as_bytes(),
    );
    write(
        &target.join("workouts.csv"),
        concat!(
            "Cycle start time,Cycle end time,Cycle timezone,Workout start time,Workout end time,Duration (min),Activity name,Activity Strain,Energy burned (cal),Max HR (bpm),Average HR (bpm)\n",
            "2026-08-08 22:10:00,2026-08-09 06:20:00,UTC-07:00,2026-08-09 18:00:00,2026-08-09 18:42:00,42,Running,11.4,412,178,142\n",
            "2026-08-08 22:10:00,2026-08-09 06:20:00,UTC-07:00,2026-08-09 19:00:00,2026-08-09 19:30:00,30,Spin,9.1,300,160,130\n",
        )
        .as_bytes(),
    );
    target
}

#[test]
fn a_whoop_yes_to_sick_or_injured_is_an_illness_or_injury_and_running_takes_the_saved_machine() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let profile = json!({ "preferences": { "machine_defaults": [{ "sport": "running", "machine": "treadmill" }] } });
    let profile = RecordData::decode(RecordType::AthleteProfile, &json::parse(&profile.to_string()).unwrap()).unwrap();
    store
        .apply(Changes { creates: vec![NewRecord::new(profile, RecordActor::Athlete)], ..Changes::default() })
        .unwrap();
    let input = whoop_export(directory.path());
    let preview = import::preview(&store, &input, &options("2026-08-11T12:00:00.000Z")).unwrap();
    preview.apply(&mut store).unwrap();

    let mut types: Vec<String> = records(&store, RecordType::AthleteReport)
        .into_iter()
        .map(|data| match data {
            RecordData::AthleteReport(report) => {
                format!("{}: {}", report.report_type.as_str(), report.note.unwrap_or_default())
            }
            _ => unreachable!(),
        })
        .collect();
    types.sort();
    assert_eq!(
        types,
        [
            "illness: Feeling sick or unwell?: yes",
            "injury: Have any injuries or pain?: yes — left knee",
            "soreness: Have any injuries or pain?: no",
        ]
    );
    // The import key keeps the 2.1.0 kind, so a report stored before 3.0.0 is corrected, not doubled.
    let keys: Vec<String> = direct(store.path())
        .prepare("SELECT match_key FROM record_import_keys JOIN records USING (record_id) WHERE record_type = 'athlete_report'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(keys.iter().all(|key| !key.contains("injury") && !key.contains("illness")), "{keys:?}");

    let mut labels: Vec<(Option<Sport>, Option<Machine>, Option<MachineBasis>)> = workouts(&store)
        .into_iter()
        .map(|workout| (workout.sport, workout.machine, workout.field_basis.and_then(|basis| basis.machine)))
        .collect();
    labels.sort_by_key(|label| label.0.map(Sport::as_str));
    assert_eq!(
        labels,
        [
            (Some(Sport::Cycling), Some(Machine::StationaryBike), Some(MachineBasis::Source)),
            (Some(Sport::Running), Some(Machine::Treadmill), Some(MachineBasis::PreferenceDefault)),
        ]
    );
}

/// A short indoor ride with power and heart rate.
fn indoor_ride() -> Vec<u8> {
    let t0 = fit_time("2026-01-03T16:00:00Z");
    let mut fit = FitWriter::new();
    fit.message(0, &[(0, V::Enum(4)), (1, V::U16(1)), (4, V::U32(t0))]);
    for second in 0..60 {
        fit.message(20, &[(253, V::U32(t0 + second)), (3, V::U8(130)), (7, V::U16(180 + second as u16))]);
    }
    fit.message(
        18,
        &[
            (253, V::U32(t0 + 59)),
            (2, V::U32(t0)),
            (5, V::Enum(2)),
            (6, V::Enum(6)),
            (7, V::U32(60_000)),
            (20, V::U16(209)),
            (21, V::U16(239)),
        ],
    );
    fit.finish()
}

#[test]
fn a_strava_original_fit_upload_gives_its_workout_recordings_and_device_totals() {
    let directory = TempDir::new();
    let export = directory.path().join("strava");
    write(
        &export.join("activities.csv"),
        b"Activity ID,Activity Date,Activity Name,Activity Type,Elapsed Time,Filename,Average Watts\n4001,2026-01-03T16:00:00.000Z,Trainer hour,Ride,60,activities/4001.fit.gz,250\n",
    );
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    packed.write_all(&indoor_ride()).unwrap();
    write(&export.join("activities/4001.fit.gz"), &packed.finish().unwrap());
    let mut store = new_store(directory.path());
    let preview =
        import::preview_shared(&store, &export, SharedImport::Strava, &options("2026-01-04T12:00:00.000Z")).unwrap();
    preview.apply(&mut store).unwrap();

    let workout = &workouts(&store)[0];
    assert_eq!(workout.name.as_deref(), Some("Trainer hour"));
    assert_eq!(
        (workout.sport, workout.machine),
        (Some(Sport::Cycling), Some(Machine::StationaryBike)),
        "the file's own label wins"
    );
    assert_eq!(summary(workout, "average_power"), (209.0, "W".into()), "power totals come from the file");
    assert_eq!(
        workout.supplied_fields.as_ref().unwrap().get("Average Watts").and_then(Value::as_str),
        Some("250"),
        "Strava's own power column stays under its name"
    );
    let file = workout.original_file.as_ref().unwrap();
    assert_eq!((file.file_name.as_deref(), file.byte_count), (Some("4001.fit"), indoor_ride().len() as u64));
    let quantities: Vec<RecordingQuantity> = recordings(&store).into_iter().map(|(_, data)| data.quantity).collect();
    assert_eq!(quantities.len(), 2);
    assert!(quantities.contains(&RecordingQuantity::Power) && quantities.contains(&RecordingQuantity::HeartRate));
}

use serde_json::json;

#[test]
fn the_same_fit_file_from_garmin_and_from_strava_is_two_records() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let garmin = directory.path().join("garmin");
    write(&garmin.join("ride.fit"), &indoor_ride());
    let preview =
        import::preview_shared(&store, &garmin, SharedImport::Garmin, &options("2026-01-04T12:00:00.000Z")).unwrap();
    preview.apply(&mut store).unwrap();
    let export = directory.path().join("strava");
    write(
        &export.join("activities.csv"),
        b"Activity ID,Activity Date,Activity Name,Activity Type,Elapsed Time,Filename\n4001,2026-01-03T16:00:00.000Z,Trainer hour,Ride,60,activities/4001.fit\n",
    );
    write(&export.join("activities/4001.fit"), &indoor_ride());
    let preview =
        import::preview_shared(&store, &export, SharedImport::Strava, &options("2026-01-05T12:00:00.000Z")).unwrap();
    assert!(preview.report_value(false).unwrap()["left_out"].as_array().unwrap().is_empty());
    preview.apply(&mut store).unwrap();
    assert_eq!(workouts(&store).len(), 2, "each source keeps its own record of the ride");
}
