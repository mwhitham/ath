//! FIT activity imports in 3.0.0 (spec sections 4.6, 4.7, and 7; D295, D303,
//! D304, D305, D307, D321, D323). Every file is written by
//! `fit_support::FitWriter` from invented values.

mod fit_support;
mod import_support;

use std::path::{Path, PathBuf};

use athleticstandard::import::{self, ImportOptions, SharedImport};
use athleticstandard::json::Value;
use athleticstandard::model::*;
use athleticstandard::store::intensity::InEffectQuery;
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::{Changes, Deletion, NewRecord, Store};
use fit_support::{fit_time, semicircles, Dev, FitWriter, V};
use import_support::{new_store, TempDir};

const START: &str = "2026-06-01T07:00:00Z";

fn options(received_at: &str) -> ImportOptions {
    ImportOptions { received_at: Some(received_at.to_string()) }
}

fn import_garmin(store: &mut Store, path: &Path, received_at: &str) -> Value {
    let preview = import::preview_shared(store, path, SharedImport::Garmin, &options(received_at)).unwrap();
    preview.apply(store).unwrap();
    preview.report_value(true).unwrap()
}

fn records(store: &Store, record_type: RecordType) -> Vec<CurrentRecord> {
    store.list_records(&ListOptions { record_type: Some(record_type), include_deleted: false, limit: 1000 }).unwrap()
}

fn recordings(store: &Store) -> Vec<(CurrentRecord, DeviceRecordingData)> {
    records(store, RecordType::DeviceRecording)
        .into_iter()
        .map(|record| {
            let RecordData::DeviceRecording(data) = record.data.clone() else { unreachable!() };
            (record, data)
        })
        .collect()
}

fn recording(store: &Store, quantity: RecordingQuantity) -> (CurrentRecord, DeviceRecordingData, Vec<Reading>) {
    let (record, data) = recordings(store).into_iter().find(|(_, data)| data.quantity == quantity).unwrap();
    let readings = store.recording_readings(&record.record_id, None).unwrap();
    (record, data, readings)
}

fn references(store: &Store) -> Vec<IntensityReferenceData> {
    records(store, RecordType::IntensityReference)
        .into_iter()
        .map(|record| match record.data {
            RecordData::IntensityReference(data) => data,
            _ => unreachable!(),
        })
        .collect()
}

fn workout(store: &Store) -> (CurrentRecord, WorkoutSessionData) {
    let record = records(store, RecordType::WorkoutSession).into_iter().next().unwrap();
    let RecordData::WorkoutSession(data) = record.data.clone() else { unreachable!() };
    (record, data)
}

fn left_out(report: &Value) -> Vec<String> {
    report["left_out"].as_array().unwrap().iter().map(|line| line.as_str().unwrap().to_string()).collect()
}

fn write(directory: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// What a synthetic ride holds.
struct Ride {
    manufacturer: u16,
    sport: u8,
    sub_sport: u8,
    seconds: u32,
    zones_power: Option<u16>,
    session_zone_power: Option<u16>,
    zones_max_hr: Option<u8>,
    profile_max_hr: Option<u8>,
    start: &'static str,
}

impl Default for Ride {
    fn default() -> Ride {
        Ride {
            manufacturer: 1,
            sport: 2,
            sub_sport: 7,
            seconds: 600,
            zones_power: Some(250),
            session_zone_power: None,
            zones_max_hr: Some(188),
            profile_max_hr: Some(190),
            start: START,
        }
    }
}

/// A ride: 1 s records with every quantity, a measured zero at 30 s, a power
/// gap from 40 s to 44 s, a timer stop from 300 s to 330 s, two laps, the
/// session's totals, the weather, and the zone settings.
fn ride(spec: &Ride) -> Vec<u8> {
    let t0 = fit_time(spec.start);
    let mut fit = FitWriter::new();
    fit.message(0, &[(0, V::Enum(4)), (1, V::U16(spec.manufacturer)), (2, V::U16(3121)), (4, V::U32(t0))]);
    if let Some(max) = spec.profile_max_hr {
        fit.message(3, &[(11, V::U8(max)), (8, V::U8(48)), (10, V::U8(186))]);
    }
    if spec.zones_power.is_some() || spec.zones_max_hr.is_some() {
        fit.message(
            7,
            &[
                (3, spec.zones_power.map_or(V::Reserved(0x84), V::U16)),
                (2, V::U8(168)),
                (1, spec.zones_max_hr.map_or(V::Reserved(0x02), V::U8)),
                (5, V::Enum(3)),
                (7, V::Enum(1)),
            ],
        );
    }
    fit.message(21, &[(253, V::U32(t0)), (0, V::Enum(0)), (1, V::Enum(0)), (3, V::U32(0))]);
    let mut lap_starts = vec![t0];
    for second in 0..spec.seconds + 30 {
        if (300..330).contains(&second) {
            if second == 300 {
                fit.message(21, &[(253, V::U32(t0 + 300)), (0, V::Enum(0)), (1, V::Enum(1)), (3, V::U32(0))]);
            }
            continue;
        }
        if second == 330 {
            fit.message(21, &[(253, V::U32(t0 + 330)), (0, V::Enum(0)), (1, V::Enum(0)), (3, V::U32(0))]);
            lap_starts.push(t0 + 330);
        }
        let power = if second == 30 {
            V::U16(0)
        } else if (40..45).contains(&second) {
            V::Reserved(0x84)
        } else {
            V::U16(200 + (second % 20) as u16)
        };
        let moving = second.min(300) + second.saturating_sub(330);
        fit.message(
            20,
            &[
                (253, V::U32(t0 + second)),
                (0, V::S32(semicircles(47.0 + f64::from(second) * 1e-5))),
                (1, V::S32(semicircles(8.0 + f64::from(second) * 2e-5))),
                (3, V::U8(140 + (second % 10) as u8)),
                (7, power),
                (4, V::U8(90)),
                (53, V::U8(64)),
                (6, V::U16(1)),
                (73, V::U32(8_250)),
                (5, V::U32(moving * 825)),
                (78, V::U32((300 + 500) * 5)),
                (13, V::S8(24)),
            ],
        );
    }
    let t_end = t0 + spec.seconds + 30;
    for (index, start) in lap_starts.iter().enumerate() {
        let end = if index == 0 { t0 + 299 } else { t_end - 1 };
        fit.message(
            19,
            &[
                (253, V::U32(end)),
                (2, V::U32(*start)),
                (7, V::U32((end - start + 1) * 1000)),
                (19, V::U16(200)),
                (41, V::U32(60_000)),
                (23, V::Enum(if index == 0 { 2 } else { 5 })),
                (24, V::Enum(0)),
            ],
        );
    }
    if let Some(power) = spec.session_zone_power {
        fit.message(216, &[(253, V::U32(t_end)), (0, V::U16(18)), (1, V::U16(0)), (15, V::U16(power))]);
    }
    fit.message(128, &[(253, V::U32(t0)), (1, V::S8(21)), (7, V::U8(40))]);
    fit.message(
        18,
        &[
            (253, V::U32(t_end - 1)),
            (2, V::U32(t0)),
            (5, V::Enum(spec.sport)),
            (6, V::Enum(spec.sub_sport)),
            (7, V::U32((spec.seconds + 30) * 1000)),
            (8, V::U32(spec.seconds * 1000)),
            (9, V::U32(spec.seconds * 825)),
            (11, V::U16(250)),
            (16, V::U8(145)),
            (17, V::U8(171)),
            (18, V::U8(90)),
            (92, V::U8(64)),
            (20, V::U16(200)),
            (21, V::U16(400)),
            (48, V::U32(120_000)),
            (124, V::U32(8_250)),
            (45, V::U16(245)),
        ],
    );
    fit.finish()
}

#[test]
fn a_ride_becomes_a_workout_with_recordings_totals_laps_and_settings() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let bytes = ride(&Ride::default());
    let path = write(directory.path(), "ride.fit", &bytes);
    let report = import_garmin(&mut store, &path, "2026-06-02T12:00:00.000Z");
    assert_eq!(left_out(&report), Vec::<String>::new());

    let (workout_record, workout) = workout(&store);
    assert_eq!((workout.sport, workout.machine), (Some(Sport::Cycling), Some(Machine::None)));
    assert_eq!(workout.activity_type.as_deref(), Some("cycling/road"));
    assert_eq!(workout.field_basis.as_ref().unwrap().machine, Some(MachineBasis::Source));
    assert!(workout.heart_rate_samples.is_none() && workout.route.is_none());
    assert_eq!(
        (workout.start_at.as_str(), workout.end_at.as_str()),
        ("2026-06-01T07:00:00.000Z", "2026-06-01T07:10:29.000Z")
    );
    let summary =
        |name: &str| workout.source_reported_summaries.iter().find(|summary| summary.summary_type == name).unwrap();
    let work = summary("work");
    assert_eq!((work.standard_value, work.standard_unit.as_str()), (120.0, "kJ"));
    assert_eq!((work.input_value, work.input_unit.as_deref()), (Some(120_000.0), Some("J")));
    assert_eq!(
        (summary("average_cadence").standard_value, summary("average_cadence").standard_unit.as_str()),
        (90.5, "rpm")
    );
    assert_eq!(summary("average_speed").standard_value, 8.25);
    assert_eq!(summary("max_power").standard_value, 400.0);
    assert_eq!(summary("distance").standard_value, 4950.0);
    let environment = workout.environment.as_ref().unwrap();
    assert_eq!(
        (environment.temperature_c, environment.humidity_pct, environment.indoor),
        (Some(21.0), Some(40.0), None)
    );
    let segments = workout.segments.as_ref().unwrap();
    let labels: Vec<&str> = segments.iter().map(|segment| segment.label.as_str()).collect();
    assert_eq!(labels, ["lap 1 (warmup)", "lap 2 (interval)"]);
    assert_eq!((segments[1].start_offset_ms, segments[1].end_offset_ms), (Some(330_000), Some(629_000)));
    assert_eq!(
        segments[0]
            .source_reported_summaries
            .iter()
            .find(|summary| summary.summary_type == "work")
            .unwrap()
            .standard_value,
        60.0
    );
    let file = workout.original_file.as_ref().unwrap();
    assert_eq!(
        (file.file_name.as_deref(), file.byte_count, file.entry.as_deref()),
        (Some("ride.fit"), bytes.len() as u64, None)
    );
    assert_eq!(file.sha256.len(), 64);
    assert_eq!(
        workout.supplied_fields.as_ref().unwrap().get("resting_heart_rate_setting_bpm").and_then(Value::as_f64),
        Some(48.0)
    );

    // Eight recordings, each linked to the workout.
    let all = recordings(&store);
    let mut quantities: Vec<&str> = all.iter().map(|(_, data)| data.quantity.as_str()).collect();
    quantities.sort_unstable();
    assert_eq!(
        quantities,
        ["altitude", "cadence", "distance", "heart_rate", "position", "power", "speed", "temperature"]
    );
    assert!(all.iter().all(|(_, data)| data.workout_session_id.as_deref() == Some(workout_record.record_id.as_str())));
    let (_, power, readings) = recording(&store, RecordingQuantity::Power);
    assert_eq!(readings.len(), 600 - 5, "the five reserved values are a gap, not readings");
    let at =
        |seconds: u64| readings.iter().find(|reading| reading.offset_ms == seconds * 1000).map(|reading| reading.value);
    assert_eq!(at(30), Some(ReadingValue::Number(0.0)), "a stored zero stays a zero");
    assert_eq!(at(42), None);
    assert_eq!(at(330), Some(ReadingValue::Number(210.0)));
    assert_eq!(power.pauses.as_ref().unwrap().len(), 1);
    let pause = &power.pauses.as_ref().unwrap()[0];
    assert_eq!((pause.start_offset_ms, pause.end_offset_ms), (300_000, 330_000));
    assert_eq!(power.end_at, "2026-06-01T07:10:29.000Z");
    let (_, cadence, readings) = recording(&store, RecordingQuantity::Cadence);
    assert_eq!((cadence.unit.as_str(), readings[0].value), ("rpm", ReadingValue::Number(90.5)));
    let (_, _, readings) = recording(&store, RecordingQuantity::Speed);
    assert_eq!(readings[0].value, ReadingValue::Number(8.25), "the enhanced speed wins over the short one");
    let (_, _, readings) = recording(&store, RecordingQuantity::Altitude);
    assert_eq!(readings[0].value, ReadingValue::Number(300.0));
    let (_, distance, readings) = recording(&store, RecordingQuantity::Distance);
    assert_eq!(
        (distance.reading_kind, readings.last().unwrap().value),
        (ReadingKind::Counter, ReadingValue::Number(4941.75))
    );
    let (_, _, readings) = recording(&store, RecordingQuantity::Position);
    let ReadingValue::Position(lat, lon) = readings[100].value else { panic!() };
    assert!((lat - 47.001).abs() < 1e-6 && (lon - 8.002).abs() < 1e-6);

    // The zone settings win over the session's threshold power (D323, rule 1).
    let references = references(&store);
    let find = |quantity: IntensityQuantity, sport: Option<Sport>| {
        references.iter().find(|reference| reference.quantity == quantity && reference.sport == sport).unwrap()
    };
    let power = find(IntensityQuantity::ThresholdPower, Some(Sport::Cycling));
    assert_eq!((power.value, power.basis, power.method.as_str()), (250.0, IntensityBasis::Device, "fit_zones_target"));
    assert_eq!((power.machine, power.effective_date.as_str()), (Some(Machine::None), "2026-06-01"));
    assert!(power.note.as_deref().unwrap().contains("percent_ftp"), "{:?}", power.note);
    assert!(matches!(power.authorship.author, AuthoredRecordAuthor::Tool { .. }));
    assert_eq!(find(IntensityQuantity::ThresholdHeartRate, Some(Sport::Cycling)).value, 168.0);
    assert_eq!(find(IntensityQuantity::MaximumHeartRate, Some(Sport::Cycling)).value, 188.0);
    assert_eq!(find(IntensityQuantity::MaximumHeartRate, None).value, 190.0);
    assert_eq!(references.len(), 4, "the cycling maximum in the profile gives way to the zone settings");
}

#[test]
fn running_cadence_is_doubled_to_steps_per_minute() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let bytes = ride(&Ride { sport: 1, sub_sport: 1, ..Ride::default() });
    import_garmin(&mut store, &write(directory.path(), "run.fit", &bytes), "2026-06-02T12:00:00.000Z");
    let (_, workout) = workout(&store);
    assert_eq!((workout.sport, workout.machine), (Some(Sport::Running), Some(Machine::Treadmill)));
    let cadence =
        workout.source_reported_summaries.iter().find(|summary| summary.summary_type == "average_cadence").unwrap();
    assert_eq!((cadence.standard_value, cadence.standard_unit.as_str()), (181.0, "steps/min"));
    assert_eq!((cadence.input_value, cadence.input_unit.as_deref()), (Some(90.5), Some("strides/min")));
    let (_, data, readings) = recording(&store, RecordingQuantity::Cadence);
    assert_eq!((data.unit.as_str(), readings[0].value), ("steps/min", ReadingValue::Number(181.0)));
}

#[test]
fn a_repeated_file_matches_and_a_renamed_copy_is_left_out() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let bytes = ride(&Ride::default());
    let first = directory.path().join("first");
    std::fs::create_dir(&first).unwrap();
    write(&first, "ride.fit", &bytes);
    import_garmin(&mut store, &first, "2026-06-02T12:00:00.000Z");
    let count = |store: &Store| {
        store.list_records(&ListOptions { record_type: None, include_deleted: true, limit: 1000 }).unwrap().len()
    };
    let before = count(&store);

    let preview =
        import::preview_shared(&store, &first, SharedImport::Garmin, &options("2026-06-03T12:00:00.000Z")).unwrap();
    assert_eq!((preview.new_record_count(), preview.changed_record_count()), (0, 0), "a repeated file matches");

    let renamed = directory.path().join("renamed");
    std::fs::create_dir(&renamed).unwrap();
    write(&renamed, "Morning ride.fit", &bytes);
    let report = import_garmin(&mut store, &renamed, "2026-06-03T12:00:00.000Z");
    let (workout_record, _) = workout(&store);
    assert_eq!(
        left_out(&report),
        [format!("Morning ride.fit: the same file as ride.fit, already imported as {}", workout_record.record_id)]
    );
    assert_eq!(count(&store), before, "nothing from the renamed copy is written");
}

#[test]
fn a_device_setting_is_written_only_when_the_device_value_changes() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let folder = directory.path().join("rides");
    std::fs::create_dir(&folder).unwrap();
    write(&folder, "a.fit", &ride(&Ride { start: "2026-06-01T07:00:00Z", ..Ride::default() }));
    write(&folder, "b.fit", &ride(&Ride { start: "2026-06-08T07:00:00Z", ..Ride::default() }));
    import_garmin(&mut store, &folder, "2026-06-09T12:00:00.000Z");
    let power = |store: &Store| {
        references(store)
            .into_iter()
            .filter(|reference| reference.quantity == IntensityQuantity::ThresholdPower)
            .collect::<Vec<_>>()
    };
    assert_eq!(power(&store).len(), 1, "the same threshold in two files is written once");

    let later = directory.path().join("later");
    std::fs::create_dir(&later).unwrap();
    write(&later, "c.fit", &ride(&Ride { start: "2026-06-15T07:00:00Z", zones_power: Some(262), ..Ride::default() }));
    import_garmin(&mut store, &later, "2026-06-16T12:00:00.000Z");
    let values: Vec<(f64, String)> =
        power(&store).into_iter().map(|reference| (reference.value, reference.effective_date)).collect();
    assert_eq!(values.len(), 2);
    assert!(values.contains(&(262.0, "2026-06-15".into())));
    let now = store
        .intensity_in_effect(&InEffectQuery {
            quantity: IntensityQuantity::ThresholdPower,
            sport: Some(Sport::Cycling),
            machine: Some(Machine::None),
            movement: None,
            on_date: "2026-06-20".into(),
            known_at: None,
        })
        .unwrap()
        .unwrap();
    assert_eq!(now.data.value, 262.0);
}

#[test]
fn the_session_zone_record_wins_over_the_zone_settings() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let bytes = ride(&Ride { session_zone_power: Some(255), ..Ride::default() });
    import_garmin(&mut store, &write(directory.path(), "ride.fit", &bytes), "2026-06-02T12:00:00.000Z");
    let power = references(&store)
        .into_iter()
        .find(|reference| reference.quantity == IntensityQuantity::ThresholdPower)
        .unwrap();
    assert_eq!((power.value, power.method.as_str()), (255.0, "fit_time_in_zone"));
}

#[test]
fn a_device_maximum_does_not_replace_one_the_athlete_set() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let set = serde_json::json!({
        "authorship": { "author": { "author_type": "athlete" }, "authored_at": "2026-05-01T08:00:00.000Z",
                        "evidence": [], "content_version": 1, "status": "active" },
        "quantity": "maximum_heart_rate", "value": 185, "unit": "bpm", "sport": "cycling", "machine": "none",
        "effective_date": "2026-05-01", "basis": "set", "method": "athlete_statement"
    });
    let data =
        RecordData::decode(RecordType::IntensityReference, &athleticstandard::json::parse(&set.to_string()).unwrap())
            .unwrap();
    store.apply(Changes { creates: vec![NewRecord::new(data, RecordActor::Athlete)], ..Changes::default() }).unwrap();
    let report = import_garmin(
        &mut store,
        &write(directory.path(), "ride.fit", &ride(&Ride::default())),
        "2026-06-02T12:00:00.000Z",
    );
    assert_eq!(
        left_out(&report),
        ["ride.fit: the device's maximum heart rate setting is 188 bpm; the maximum in effect is 185 bpm (set), so the setting was not saved"]
    );
    let cycling_maximums = references(&store)
        .into_iter()
        .filter(|reference| {
            reference.quantity == IntensityQuantity::MaximumHeartRate && reference.sport == Some(Sport::Cycling)
        })
        .count();
    assert_eq!(cycling_maximums, 1);
}

#[test]
fn a_deleted_workout_leaves_out_its_recordings_on_a_later_import() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let path = write(directory.path(), "ride.fit", &ride(&Ride::default()));
    import_garmin(&mut store, &path, "2026-06-02T12:00:00.000Z");
    let (record, _) = workout(&store);
    store
        .apply(Changes {
            deletions: vec![Deletion {
                record_id: record.record_id.clone(),
                expected_revision: record.current_revision,
                deleted_by: RecordActor::Athlete,
                deleted_at: None,
            }],
            ..Changes::default()
        })
        .unwrap();
    let preview =
        import::preview_shared(&store, &path, SharedImport::Garmin, &options("2026-06-03T12:00:00.000Z")).unwrap();
    assert_eq!((preview.new_record_count(), preview.changed_record_count()), (0, 0));
    let report = preview.report_value(false).unwrap();
    assert_eq!(left_out(&report), [format!("ride.fit: the stored record {} is deleted", record.record_id)]);
}

#[test]
fn developer_fields_float32_and_compressed_timestamps_are_read() {
    let t0 = fit_time(START);
    let mut fit = FitWriter::new();
    fit.message(0, &[(0, V::Enum(4)), (1, V::U16(1)), (4, V::U32(t0))]);
    // A record with no time is left out. It also defines the layout the
    // compressed records below use, at local type 1.
    fit.message(20, &[(3, V::U8(151))]);
    // Developer field 0 stands for record power (7); field 1 is core body
    // temperature as a float32 standing for nothing standard.
    fit.message(207, &[(3, V::U8(0))]);
    fit.message(
        206,
        &[(0, V::U8(0)), (1, V::U8(0)), (2, V::U8(0x84)), (3, V::Text("Power", 16)), (14, V::U16(20)), (15, V::U8(7))],
    );
    fit.message(206, &[(0, V::U8(0)), (1, V::U8(1)), (2, V::U8(0x88)), (3, V::Text("core_temperature", 24))]);
    let dev = |watts: u16, core: f32| {
        vec![
            Dev { number: 0, developer_index: 0, bytes: watts.to_le_bytes().to_vec() },
            Dev { number: 1, developer_index: 0, bytes: core.to_le_bytes().to_vec() },
        ]
    };
    fit.message_with_developer(20, &[(253, V::U32(t0)), (3, V::U8(150))], &dev(300, 37.5));
    // The next records use compressed timestamps: only the low five bits.
    for second in 1..40u32 {
        fit.compressed(20, &[(3, V::U8(150 + (second % 5) as u8))], ((t0 + second) & 0x1f) as u8);
    }
    fit.message(18, &[(253, V::U32(t0 + 39)), (2, V::U32(t0)), (5, V::Enum(1)), (6, V::Enum(0)), (7, V::U32(39_000))]);
    let bytes = fit.finish();
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let report = import_garmin(&mut store, &write(directory.path(), "dev.fit", &bytes), "2026-06-02T12:00:00.000Z");
    let (_, _, power) = recording(&store, RecordingQuantity::Power);
    assert_eq!(power, [Reading { offset_ms: 0, value: ReadingValue::Number(300.0), duration_ms: None }]);
    let (_, _, heart_rate) = recording(&store, RecordingQuantity::HeartRate);
    assert_eq!(heart_rate.len(), 40, "every compressed timestamp is read");
    assert_eq!(heart_rate.last().unwrap().offset_ms, 39_000);
    assert!(left_out(&report).contains(
        &"dev.fit: developer field 'core_temperature': it does not say which standard field it is".to_string()
    ));
}

#[test]
fn a_virtual_ride_marks_speed_as_computed_and_leaves_out_its_positions() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let bytes = ride(&Ride { manufacturer: 260, sub_sport: 58, ..Ride::default() });
    let report = import_garmin(&mut store, &write(directory.path(), "virtual.fit", &bytes), "2026-06-02T12:00:00.000Z");
    assert!(left_out(&report).contains(
        &"virtual.fit: positions from a virtual-riding app are not places, so they were left out".to_string()
    ));
    let (_, workout) = workout(&store);
    assert_eq!(workout.machine, Some(Machine::StationaryBike));
    assert!(recordings(&store).iter().all(|(_, data)| data.quantity != RecordingQuantity::Position));
    let (_, speed, _) = recording(&store, RecordingQuantity::Speed);
    assert_eq!(speed.computed_by_source, Some(true));
    let (_, power, _) = recording(&store, RecordingQuantity::Power);
    assert_eq!(power.computed_by_source, None);
}

#[test]
fn a_rowing_machine_marks_its_power_as_computed() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let bytes = ride(&Ride { manufacturer: 40, sport: 15, sub_sport: 14, ..Ride::default() });
    import_garmin(&mut store, &write(directory.path(), "row.fit", &bytes), "2026-06-02T12:00:00.000Z");
    let (_, workout) = workout(&store);
    assert_eq!((workout.sport, workout.machine), (Some(Sport::Rowing), Some(Machine::RowingMachine)));
    let (_, power, _) = recording(&store, RecordingQuantity::Power);
    assert_eq!(power.computed_by_source, Some(true));
    let (_, cadence, _) = recording(&store, RecordingQuantity::Cadence);
    assert_eq!(cadence.unit, "strokes/min");
}

/// A file without laps gets its route's kilometre splits, and a file that
/// states no climb gets the climb its altitudes give, both read from the
/// recordings' readings by the core (D351). The ride that has laps keeps them.
#[test]
fn a_route_without_laps_gives_kilometre_splits_and_a_climb() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let t0 = fit_time(START);
    let mut fit = FitWriter::new();
    fit.message(0, &[(0, V::Enum(4)), (1, V::U16(1)), (2, V::U16(3121)), (4, V::U32(t0))]);
    // North at 5 m a second for 450 seconds, climbing 2 m every 10 seconds.
    for second in 0..=450u32 {
        fit.message(
            20,
            &[
                (253, V::U32(t0 + second)),
                (0, V::S32(semicircles(47.0 + f64::from(second) * 5.0 / 111_195.0))),
                (1, V::S32(semicircles(8.0))),
                (78, V::U32((300 + second / 10 * 2 + 500) * 5)),
            ],
        );
    }
    import_garmin(&mut store, &write(directory.path(), "hill.fit", &fit.finish()), "2026-06-02T12:00:00.000Z");
    let (_, workout) = workout(&store);
    let labels: Vec<&str> = workout.segments.as_ref().unwrap().iter().map(|segment| segment.label.as_str()).collect();
    assert_eq!(labels, ["km 1", "km 2", "km 3 (partial)"]);
    let climb = workout.source_reported_summaries.iter().find(|summary| summary.summary_type == "elevation_gain");
    assert_eq!(climb.map(|summary| summary.standard_value), Some(90.0));
    assert_eq!(
        workout.field_basis.as_ref().and_then(|basis| basis.route_summaries),
        Some(RouteSummariesBasis::CalculatedOnImport)
    );
    let (_, position, readings) = recording(&store, RecordingQuantity::Position);
    assert_eq!(readings.len(), 451);
    assert_eq!(position.start_at, "2026-06-01T07:00:00.000Z");

    // The ride's own laps stay its segments.
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    import_garmin(
        &mut store,
        &write(directory.path(), "ride.fit", &ride(&Ride::default())),
        "2026-06-02T12:00:00.000Z",
    );
    let (_, laps) = self::workout(&store);
    assert!(laps.segments.as_ref().unwrap().iter().all(|segment| segment.label.starts_with("lap ")));
}
