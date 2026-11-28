//! Device recordings (3.0.0 spec section 4.7, D305): blocks, corrections that
//! write only the changed block, history, export and restore, merge, erasure,
//! and the one-minute range query. Release gates 1 and 3 run here. Every
//! reading is invented.

mod maintenance_support;

use std::fs;
use std::path::{Path, PathBuf};

use athleticstandard::json;
use athleticstandard::model::*;
use athleticstandard::package::{
    apply_package_import, erase_record, export_package, preview_erasure, preview_package_import, ExportOptions,
};
use athleticstandard::store::check::check_database;
use athleticstandard::store::recording::{RecordingReadings, RANGE_BLOCKS_SQL};
use athleticstandard::store::{Changes, Correction, CreateOptions, ExtensionsUpdate, NewRecord, OpenOptions, Store};
use serde_json::json;

const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-000000000a01";
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-000000000a02";
const POWER: &str = "01890f3e-e7d3-7cc0-88c8-000000000a03";
const ROUTE: &str = "01890f3e-e7d3-7cc0-88c8-000000000a04";
const RESULT: &str = "01890f3e-e7d3-7cc0-88c8-000000000a05";
const START: &str = "2026-06-01T07:00:00.000Z";

fn decode(record_type: RecordType, value: serde_json::Value) -> RecordData {
    RecordData::decode(record_type, &json::parse(&value.to_string()).unwrap())
        .unwrap_or_else(|error| panic!("{record_type}: {error:?}"))
}

fn receipt(at: &str) -> serde_json::Value {
    json!({ "timestamp_text": at, "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" })
}

fn source() -> NewRecord {
    let mut record = NewRecord::new(
        decode(
            RecordType::Source,
            json!({ "source_type": "wearable", "data_writer": "Example bike computer", "data_route": "fit_file" }),
        ),
        RecordActor::Athlete,
    );
    record.record_id = Some(SOURCE.into());
    record
}

fn workout(with_route: bool) -> NewRecord {
    let mut data = json!({ "source_id": SOURCE, "received_at": "2026-06-01T11:00:00.000Z", "received_at_basis": "import_time",
        "start_at": START, "end_at": "2026-06-01T10:00:00.000Z", "input_start_timestamp": receipt(START),
        "input_end_timestamp": receipt("2026-06-01T10:00:00.000Z"), "source_reported_summaries": [],
        "sport": "cycling", "machine": "none" });
    if with_route {
        data["route"] = json!([{ "recorded_at": START, "latitude_deg": 47.0, "longitude_deg": 8.0 }]);
    }
    let mut record = NewRecord::new(decode(RecordType::WorkoutSession, data), RecordActor::Athlete);
    record.record_id = Some(WORKOUT.into());
    record
}

fn recording(id: &str, quantity: &str, unit: &str) -> NewRecord {
    let data = json!({ "source_id": SOURCE, "received_at": "2026-06-01T11:00:00.000Z", "received_at_basis": "import_time",
        "quantity": quantity, "unit": unit, "reading_kind": "instant", "start_at": START, "end_at": START,
        "input_start_timestamp": receipt(START), "window_ms": 1, "reading_count": 0,
        "workout_session_id": WORKOUT, "blocks": [] });
    let mut record = NewRecord::new(decode(RecordType::DeviceRecording, data), RecordActor::Athlete);
    record.record_id = Some(id.into());
    record
}

/// Three hours of power at 1 Hz, with a measured zero, a gap, and invented values.
fn power_readings() -> Vec<Reading> {
    (0..10_800u64)
        .filter(|second| !(3_600..3_630).contains(second))
        .map(|second| {
            let value = if second == 100 { 0.0 } else { 180.0 + ((second * 37) % 90) as f64 };
            Reading { offset_ms: second * 1000, value: ReadingValue::Number(value), duration_ms: None }
        })
        .collect()
}

fn route_readings() -> Vec<Reading> {
    (0..10_800u64)
        .map(|second| Reading {
            offset_ms: second * 1000,
            value: ReadingValue::Position(47.0 + second as f64 * 1e-5, 8.0 + second as f64 * 2e-5),
            duration_ms: None,
        })
        .collect()
}

fn new_store(directory: &Path) -> Store {
    Store::create(directory.join("athlete.ath.sqlite"), CreateOptions::default()).unwrap()
}

fn write_ride(store: &mut Store, with_route_inside_workout: bool) {
    store
        .apply(Changes {
            creates: vec![
                source(),
                workout(with_route_inside_workout),
                recording(POWER, "power", "W"),
                recording(ROUTE, "position", "deg"),
            ],
            recording_readings: vec![
                RecordingReadings { record_id: POWER.into(), readings: power_readings() },
                RecordingReadings { record_id: ROUTE.into(), readings: route_readings() },
            ],
            ..Changes::default()
        })
        .unwrap();
}

fn recording_data(store: &Store, id: &str) -> DeviceRecordingData {
    match store.get_record(id).unwrap().unwrap().data {
        RecordData::DeviceRecording(data) => data,
        other => panic!("{other:?}"),
    }
}

fn correct_reading(store: &mut Store, at_second: u64, value: f64) {
    let record = store.get_record(POWER).unwrap().unwrap();
    let mut readings = store.recording_readings(POWER, None).unwrap();
    let reading = readings.iter_mut().find(|reading| reading.offset_ms == at_second * 1000).unwrap();
    reading.value = ReadingValue::Number(value);
    store
        .apply(Changes {
            corrections: vec![Correction {
                record_id: POWER.into(),
                expected_revision: record.current_revision,
                data: record.data,
                extensions: ExtensionsUpdate::Keep,
                changed_by: RecordActor::Athlete,
                became_known_at: None,
                became_known_at_basis: BecameKnownAtBasis::LocalWrite,
                stale_style: athleticstandard::store::write::StaleStyle::Revision,
            }],
            recording_readings: vec![RecordingReadings { record_id: POWER.into(), readings }],
            ..Changes::default()
        })
        .unwrap();
}

fn block_rows(path: &Path) -> Vec<(i64, i64, i64, Option<i64>)> {
    let connection = maintenance_support::inspect(path);
    let mut statement = connection
        .prepare(
            "SELECT window_index, part, valid_from_revision, valid_to_revision FROM device_recording_blocks
             WHERE recording_id = ?1 ORDER BY window_index, part, valid_from_revision",
        )
        .unwrap();
    statement
        .query_map([POWER], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn restored(package: &Path, directory: &Path, name: &str) -> PathBuf {
    let target = directory.join(name);
    fs::create_dir_all(&target).unwrap();
    let path = target.join("athlete.ath.sqlite");
    let mut store = Store::create(&path, CreateOptions::default()).unwrap();
    let preview = preview_package_import(&store, package).unwrap();
    apply_package_import(&mut store, &preview, &[]).unwrap();
    store.close().unwrap();
    path
}

#[test]
fn a_recording_keeps_every_reading_in_blocks_and_a_correction_writes_one_block() {
    let directory = maintenance_support::temporary_dir("ath-recordings-blocks-");
    let mut store = new_store(&directory);
    write_ride(&mut store, false);
    let data = recording_data(&store, POWER);
    assert_eq!(data.window_ms, 300_000, "about 300 readings a window at 1 Hz");
    assert_eq!(data.reading_count, 10_770, "every reading, less the 30-second gap");
    assert_eq!(data.blocks.len(), 36);
    assert_eq!(data.end_at, "2026-06-01T09:59:59.000Z");
    let readings = store.recording_readings(POWER, None).unwrap();
    assert_eq!(readings, power_readings(), "readings come back exactly, in order");
    assert_eq!(readings[100].value, ReadingValue::Number(0.0), "a measured zero stays a zero");
    assert!(!readings.iter().any(|reading| (3_600_000..3_630_000).contains(&reading.offset_ms)), "a gap stays a gap");
    let size: i64 = maintenance_support::inspect(store.path())
        .query_row("SELECT length(record_json) FROM record_revisions WHERE record_id = ?1", [POWER], |row| row.get(0))
        .unwrap();
    assert!(size < 16_000, "the record lists its blocks and holds no readings: {size} bytes");
    assert!(check_database(&store).unwrap().valid);

    correct_reading(&mut store, 4_000, 999.0);
    let rows = block_rows(store.path());
    assert_eq!(rows.len(), 37, "one new block version, the rest kept");
    let changed: Vec<_> = rows.iter().filter(|row| row.2 == 2 || row.3.is_some()).collect();
    assert_eq!(changed, [&(13, 0, 1, Some(2)), &(13, 0, 2, None)], "only window 13, which holds second 4,000");
    assert_eq!(store.recording_readings(POWER, Some(1)).unwrap(), power_readings(), "revision 1 keeps its readings");
    let now = store.recording_readings(POWER, None).unwrap();
    assert_eq!(now.iter().find(|reading| reading.offset_ms == 4_000_000).unwrap().value, ReadingValue::Number(999.0));
    let revisions = store.revisions(POWER).unwrap();
    let RecordData::DeviceRecording(first) = &revisions[0].data else { panic!() };
    let RecordData::DeviceRecording(second) = &revisions[1].data else { panic!() };
    assert_eq!(first.blocks.iter().filter(|block| block.version == 1).count(), 36);
    assert_eq!(second.blocks.iter().filter(|block| block.version == 2).count(), 1);
    assert!(check_database(&store).unwrap().valid);
    store.close().unwrap();
    fs::remove_dir_all(directory).unwrap();
}

/// Release gate 3: correct one reading, export, restore into an empty
/// database, and match every reading and both versions. Erase the route: its
/// coordinates and the result that used it go, power stays, and the workout
/// that holds a route of its own appears in the preview.
#[test]
fn gate_3_a_corrected_recording_round_trips_and_a_route_erases_alone() {
    let directory = maintenance_support::temporary_dir("ath-recordings-gate-3-");
    let mut store = new_store(&directory);
    write_ride(&mut store, true);
    correct_reading(&mut store, 4_000, 999.0);
    // A saved result that read the route.
    let result = json!({ "authorship": { "author": { "author_type": "tool", "tool": "ath", "tool_version": "3.0.0", "calculation_version": "1" },
        "authored_at": "2026-06-02T08:00:00.000Z", "evidence": [{ "record_id": ROUTE, "revision": 1 }], "content_version": 1, "status": "active" },
        "calculation": "route-distance", "method": "great_circle_sum", "parameters": [], "results": [{ "name": "distance", "value": 1234.5, "unit": "m" }] });
    let mut saved = NewRecord::new(decode(RecordType::CalculationResult, result), RecordActor::Athlete);
    saved.record_id = Some(RESULT.into());
    store.apply(Changes { creates: vec![saved], ..Changes::default() }).unwrap();

    let package = directory.join("package");
    export_package(&store, &package, &ExportOptions::default()).unwrap();
    assert!(package.join(format!("recordings/{POWER}.ath-recording.json")).is_file());
    let path = restored(&package, &directory, "restored");
    let copy = Store::open(&path, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    for id in [POWER, ROUTE] {
        assert_eq!(copy.revisions(id).unwrap(), store.revisions(id).unwrap(), "{id}: both versions");
        for revision in [None, Some(1)] {
            assert_eq!(
                copy.recording_readings(id, revision).unwrap(),
                store.recording_readings(id, revision).unwrap(),
                "{id} {revision:?}"
            );
        }
    }
    assert_eq!(
        copy.recording_readings(POWER, Some(2)).unwrap().iter().find(|r| r.offset_ms == 4_000_000).unwrap().value,
        ReadingValue::Number(999.0)
    );
    assert_eq!(block_rows(&path), block_rows(store.path()), "every block version, with its revisions");
    assert!(check_database(&copy).unwrap().valid, "{:?}", check_database(&copy).unwrap().issues);
    drop(copy);

    // A tampered block is refused before anything is written.
    let tampered = directory.join("tampered");
    copy_dir(&package, &tampered);
    let file = tampered.join(format!("recordings/{POWER}.ath-recording.json"));
    let text = fs::read_to_string(&file).unwrap().replacen("999", "998", 1);
    fs::write(&file, text).unwrap();
    let empty = directory.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let target = Store::create(empty.join("athlete.ath.sqlite"), CreateOptions::default()).unwrap();
    assert!(preview_package_import(&target, &tampered).is_err(), "a changed recording file is refused");
    drop(target);

    // Erase the route: the coordinates and the result go; power stays.
    let preview = preview_erasure(&store, ROUTE, 1).unwrap();
    let ids: Vec<&str> = preview.records.iter().map(|record| record.record_id.as_str()).collect();
    assert!(ids.contains(&ROUTE) && ids.contains(&RESULT), "{ids:?}");
    assert!(!ids.contains(&POWER) && !ids.contains(&WORKOUT), "{ids:?}");
    assert_eq!(preview.also_holding_locations.len(), 1, "the workout's own route is named");
    assert_eq!(preview.also_holding_locations[0].record_id, WORKOUT);
    erase_record(&mut store, &preview, ErasureReasonCode::AthleteRequest, None).unwrap();
    let connection = maintenance_support::inspect(store.path());
    let route_blocks: i64 = connection
        .query_row("SELECT count(*) FROM device_recording_blocks WHERE recording_id = ?1", [ROUTE], |row| row.get(0))
        .unwrap();
    assert_eq!(route_blocks, 0, "every version of every route block is gone");
    assert_eq!(store.recording_readings(POWER, None).unwrap().len(), 10_770, "power stays");
    assert!(store.get_record(RESULT).unwrap().is_none());
    drop(connection);
    assert!(check_database(&store).unwrap().valid);
    store.close().unwrap();
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_package_with_revision_one_merges_the_correction() {
    let directory = maintenance_support::temporary_dir("ath-recordings-merge-");
    let mut store = new_store(&directory);
    write_ride(&mut store, false);
    let first = directory.join("first");
    export_package(&store, &first, &ExportOptions::default()).unwrap();
    correct_reading(&mut store, 9_000, 0.0);
    let second = directory.join("second");
    export_package(&store, &second, &ExportOptions::default()).unwrap();
    let path = restored(&first, &directory, "merged");
    let mut copy = Store::open(&path, OpenOptions { read_only: false, allow_outdated_schema: false }).unwrap();
    let preview = preview_package_import(&copy, &second).unwrap();
    apply_package_import(&mut copy, &preview, &[]).unwrap();
    assert_eq!(copy.recording_readings(POWER, None).unwrap(), store.recording_readings(POWER, None).unwrap());
    assert_eq!(block_rows(&path), block_rows(store.path()));
    assert!(check_database(&copy).unwrap().valid, "{:?}", check_database(&copy).unwrap().issues);
    copy.close().unwrap();
    store.close().unwrap();
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn readings_that_break_the_rules_are_refused() {
    let directory = maintenance_support::temporary_dir("ath-recordings-refused-");
    let mut store = new_store(&directory);
    store.apply(Changes { creates: vec![source(), workout(false)], ..Changes::default() }).unwrap();
    let attempt = |store: &mut Store, readings: Vec<Reading>| {
        store
            .apply(Changes {
                creates: vec![recording(POWER, "power", "W")],
                recording_readings: vec![RecordingReadings { record_id: POWER.into(), readings }],
                ..Changes::default()
            })
            .unwrap_err()
            .to_string()
    };
    let backwards = vec![
        Reading { offset_ms: 2000, value: ReadingValue::Number(1.0), duration_ms: None },
        Reading { offset_ms: 1000, value: ReadingValue::Number(1.0), duration_ms: None },
    ];
    assert!(attempt(&mut store, backwards).contains("readings are in time order"));
    let position = vec![Reading { offset_ms: 0, value: ReadingValue::Position(1.0, 1.0), duration_ms: None }];
    assert!(attempt(&mut store, position).contains("is a position"));
    let infinite = vec![Reading { offset_ms: 0, value: ReadingValue::Number(f64::INFINITY), duration_ms: None }];
    assert!(attempt(&mut store, infinite).contains("not a finite number"));
    let missing = store
        .apply(Changes { creates: vec![recording(POWER, "power", "W")], ..Changes::default() })
        .unwrap_err()
        .to_string();
    assert!(missing.contains("needs its readings"), "{missing}");
    let unit = std::panic::catch_unwind(|| recording(POWER, "power", "kW"));
    assert!(unit.is_err(), "power is written in W");
    // Equal times keep their order.
    let equal = vec![
        Reading { offset_ms: 0, value: ReadingValue::Number(3.0), duration_ms: None },
        Reading { offset_ms: 0, value: ReadingValue::Number(1.0), duration_ms: None },
        Reading { offset_ms: 0, value: ReadingValue::Number(2.0), duration_ms: None },
    ];
    store
        .apply(Changes {
            creates: vec![recording(POWER, "power", "W")],
            recording_readings: vec![RecordingReadings { record_id: POWER.into(), readings: equal.clone() }],
            ..Changes::default()
        })
        .unwrap();
    assert_eq!(store.recording_readings(POWER, None).unwrap(), equal);
    store.close().unwrap();
    fs::remove_dir_all(directory).unwrap();
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

// ---- Release gate 1: one minute among years of recordings --------------------

/// Write `days` of one-hour rides at 1 Hz, one a day, and return the database.
fn years_of_rides(directory: &Path, days: u64) -> Store {
    let mut store = new_store(directory);
    store.apply(Changes { creates: vec![source()], ..Changes::default() }).unwrap();
    let base = time::parse_utc_timestamp("2021-01-01T06:00:00.000Z").unwrap();
    for day in 0..days {
        let start = time::format_utc_millis(base + day as i64 * 86_400_000);
        let id = athleticstandard::ids::new_record_id();
        let data = json!({ "source_id": SOURCE, "received_at": start, "received_at_basis": "import_time",
            "quantity": "power", "unit": "W", "reading_kind": "instant", "start_at": start, "end_at": start,
            "input_start_timestamp": receipt(&start), "window_ms": 1, "reading_count": 0, "blocks": [] });
        let mut record = NewRecord::new(decode(RecordType::DeviceRecording, data), RecordActor::Athlete);
        record.record_id = Some(id.clone());
        let readings = (0..3_600u64)
            .map(|second| Reading {
                offset_ms: second * 1000,
                value: ReadingValue::Number(((day + second) % 400) as f64),
                duration_ms: None,
            })
            .collect();
        store
            .apply(Changes {
                creates: vec![record],
                recording_readings: vec![RecordingReadings { record_id: id, readings }],
                ..Changes::default()
            })
            .unwrap();
    }
    store
}

/// The documented query, run by a client that knows only the published SQL.
fn one_minute_with_stock_sqlite(path: &Path, from_ms: i64, to_ms: i64) -> (Vec<String>, usize, f64) {
    let connection = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let plan: Vec<String> = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {RANGE_BLOCKS_SQL}"))
        .unwrap()
        .query_map(rusqlite::params!["power", from_ms, to_ms], |row| row.get::<_, String>(3))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut statement = connection.prepare(RANGE_BLOCKS_SQL).unwrap();
    let mut rows = statement.query(rusqlite::params!["power", from_ms, to_ms]).unwrap();
    let mut blocks = 0;
    let mut sum = 0.0;
    while let Some(row) = rows.next().unwrap() {
        blocks += 1;
        let start: i64 = row.get(1).unwrap();
        let text: String = row.get(2).unwrap();
        let block: serde_json::Value = serde_json::from_str(&text).unwrap();
        for (offset, value) in block["offsets_ms"].as_array().unwrap().iter().zip(block["values"].as_array().unwrap()) {
            let at = start + offset.as_i64().unwrap();
            if at >= from_ms && at <= to_ms {
                sum += value.as_f64().unwrap();
            }
        }
    }
    (plan, blocks, sum)
}

fn assert_gate_1(days: u64) {
    let directory = maintenance_support::temporary_dir("ath-recordings-gate-1-");
    let store = years_of_rides(&directory, days);
    let path = store.path().to_path_buf();
    store.close().unwrap();
    // One minute in the middle of a ride in the last month.
    let day = days - 20;
    let from = time::parse_utc_timestamp("2021-01-01T06:00:00.000Z").unwrap() + day as i64 * 86_400_000 + 1_800_000;
    let to = from + 59_000;
    let started = std::time::Instant::now();
    let (plan, blocks, sum) = one_minute_with_stock_sqlite(&path, from, to);
    let elapsed = started.elapsed();
    assert!(
        plan.iter().any(|line| line
            .contains("USING INDEX device_recording_blocks_current_idx (quantity=? AND first_ms>? AND first_ms<?)")),
        "{plan:?}"
    );
    assert!(blocks <= 2, "the query reads only the blocks that hold the minute, not {blocks}");
    let expected: f64 = (1_800..1_860u64).map(|second| ((day + second) % 400) as f64).sum();
    assert_eq!(sum, expected, "the minute's 60 readings");
    eprintln!("gate 1: {days} days, {blocks} blocks read, {elapsed:?}");
    // For the release evidence: keep the database, so a separate client can
    // run the documented query on it.
    if let Ok(keep) = std::env::var("ATH_GATE_1_KEEP") {
        fs::copy(&path, &keep).unwrap();
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn gate_1_one_minute_is_found_among_months_of_recordings() {
    assert_gate_1(90);
}

/// Release gate 1 at full size: five years of daily one-hour rides. Run with
/// `cargo test --release --test recordings -- --ignored --nocapture`.
#[test]
#[ignore = "writes five years of recordings; run in release for the release evidence"]
fn gate_1_one_minute_is_found_among_five_years_of_recordings() {
    assert_gate_1(5 * 365);
}

fn ath(arguments: &[&str]) -> (bool, serde_json::Value, String) {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath")).args(arguments).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let value = serde_json::from_str(&stdout).unwrap_or(serde_json::Value::Null);
    (output.status.success(), value, String::from_utf8(output.stderr).unwrap() + &stdout)
}

#[test]
fn ath_recordings_reads_one_minute_a_revision_and_a_quantity_across_recordings() {
    let directory = maintenance_support::temporary_dir("ath-recordings-command-");
    let mut store = new_store(&directory);
    write_ride(&mut store, true);
    correct_reading(&mut store, 1_000, 999.0);
    let path = store.path().display().to_string();
    store.close().unwrap();
    let file = ["--file", path.as_str()];

    // One minute of the current revision, across the corrected reading.
    let (ok, view, _) = ath(&[
        &["recordings", POWER, "--from", "2026-06-01T07:16:00.000Z", "--to", "2026-06-01T07:16:59.999Z", "--json"][..],
        &file,
    ]
    .concat());
    assert!(ok);
    let readings = view["recordings"][0]["readings"].as_array().unwrap();
    assert_eq!(readings.len(), 60);
    assert_eq!(view["recordings"][0]["revision"], 2);
    let corrected = readings.iter().find(|reading| reading["offset_ms"] == 1_000_000).unwrap();
    assert_eq!(
        (corrected["at"].as_str().unwrap(), corrected["value"].as_f64()),
        ("2026-06-01T07:16:40.000Z", Some(999.0))
    );

    // Revision 1 still has the reading as it was first recorded.
    let (ok, view, _) = ath(&[
        &[
            "recordings",
            POWER,
            "--revision",
            "1",
            "--from",
            "2026-06-01T07:16:40.000Z",
            "--to",
            "2026-06-01T07:16:40.000Z",
            "--json",
        ][..],
        &file,
    ]
    .concat());
    assert!(ok);
    assert_eq!(view["recordings"][0]["readings"][0]["value"].as_f64(), Some(180.0 + ((1_000 * 37) % 90) as f64));

    // A quantity across recordings uses the range query; the limit stops it.
    let (ok, view, _) = ath(&[
        &[
            "recordings",
            "--quantity",
            "position",
            "--from",
            "2026-06-01T07:00:00.000Z",
            "--to",
            "2026-06-01T07:59:59.999Z",
            "--limit",
            "5",
            "--json",
        ][..],
        &file,
    ]
    .concat());
    assert!(ok);
    assert_eq!(view["recordings"][0]["recording_id"], ROUTE);
    assert_eq!(view["recordings"][0]["readings"].as_array().unwrap().len(), 5);
    assert_eq!(view["truncated"], true);
    assert_eq!(view["recordings"][0]["readings"][1]["value"], json!([47.00001, 8.00002]));

    // The text output, and the refusals.
    let (ok, _, text) = ath(&[&["recordings", POWER, "--limit", "2"][..], &file].concat());
    assert!(ok, "{text}");
    assert!(
        text.contains("power in W")
            && text.contains("2026-06-01T07:00:00.000Z  ")
            && text.contains("Stopped at 2 readings")
    );
    for (arguments, message) in [
        (vec!["recordings"], "name a recording ID"),
        (vec!["recordings", "--quantity", "power"], "needs --from and --to"),
        (vec!["recordings", "--quantity", "watts"], "unknown quantity 'watts'"),
        (vec!["recordings", "--revision", "1"], "--revision needs a recording ID"),
        (vec!["recordings", WORKOUT], "is not a device_recording"),
        (vec!["recordings", POWER, "--quantity", "cadence"], "records power, not cadence"),
        (vec!["recordings", POWER, "--revision", "9"], "has no revision 9"),
    ] {
        let (ok, _, text) = ath(&[&arguments[..], &file].concat());
        assert!(!ok && text.contains(message), "{arguments:?}: {text}");
    }
    fs::remove_dir_all(&directory).unwrap();
}
