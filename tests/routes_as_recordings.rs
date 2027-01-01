//! Routes stored inside workouts move into position recordings (D350).
//!
//! Migration step 10, a package import, and a write that carries `route` all
//! move a route the same way, with one function: the same points, instants,
//! and UTC offsets, the import keys the readers write, a new workout revision
//! without `route` written by the `ath` tool, and the earlier revisions kept
//! as history. A deleted workout keeps its route. Every value is invented.

mod import_support;

use std::path::{Path, PathBuf};

use athleticstandard::import::{self, ImportOptions};
use athleticstandard::json::{self, Value};
use athleticstandard::model::*;
use athleticstandard::package::{
    apply_package_import, export_package, preview_erasure, preview_package_import, ExportOptions, MANIFEST_DOCUMENT,
    PACKAGE_DOCUMENT,
};
use athleticstandard::store::migrate::{execute_confirmed_migration, MigrationOptions};
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::write::StaleStyle;
use athleticstandard::store::{
    Changes, CreateOptions, Deletion, ExtensionsUpdate, NewRecord, OpenOptions, Store, SQL_SCHEMA_VERSION,
};
use import_support::{direct, repository_root, TempDir};

const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-a00000000001";
const APPLE_RUN: &str = "01890f3e-e7d3-7cc0-88c8-a00000000002";
const GARMIN_RIDE: &str = "01890f3e-e7d3-7cc0-88c8-a00000000003";
const DELETED_WALK: &str = "01890f3e-e7d3-7cc0-88c8-a00000000004";
const RECEIVED: &str = "2026-11-02T12:00:00.000Z";

fn decode(record_type: RecordType, value: Value) -> RecordData {
    RecordData::decode(record_type, &json::parse(&value.to_string()).unwrap()).unwrap()
}

fn receipt(text: &str, offset: &str) -> Value {
    serde_json::json!({
        "timestamp_text": text,
        "utc_offset_text": offset,
        "utc_offset_meaning": "meaning_not_documented",
        "timestamp_basis": "source_offset_timestamp"
    })
}

/// A database at SQL schema step 9, as 3.1.0 left it, opened for writing. Step
/// 11's record type and table are taken out again, as 3.1.0 never had them.
/// Its writes keep `route` inside the workout, as 3.1.0 wrote it.
fn step_9_store(directory: &Path) -> Store {
    let path = directory.join("athlete.ath.sqlite");
    drop(Store::create(&path, CreateOptions { database_id: None, created_at: Some(RECEIVED.into()) }).unwrap());
    direct(&path)
        .execute_batch(
            "DROP TABLE nutrition_targets;
             DELETE FROM record_types WHERE record_type = 'nutrition_target';
             UPDATE database_metadata SET sql_schema_version = 9, athleticstandard_version = '3.1.0';
             PRAGMA user_version = 9;",
        )
        .unwrap();
    Store::open(&path, OpenOptions { read_only: false, allow_outdated_schema: true }).unwrap()
}

fn workout(start: &str, end: &str, route: Value) -> RecordData {
    let mut data = serde_json::json!({
        "source_id": SOURCE,
        "received_at": RECEIVED,
        "received_at_basis": "import_time",
        "field_basis": { "value": "provider" },
        "start_at": start,
        "end_at": end,
        "input_start_timestamp": receipt(start, "Z"),
        "input_end_timestamp": receipt(end, "Z"),
        "source_reported_summaries": []
    });
    if !route.is_null() {
        data["route"] = route;
    }
    decode(RecordType::WorkoutSession, data)
}

fn create(record_id: &str, data: RecordData) -> NewRecord {
    let mut record = NewRecord::new(data, RecordActor::Tool { tool: "ath".into(), tool_version: "3.1.0".into() });
    record.record_id = Some(record_id.into());
    record.created_at = Some(RECEIVED.into());
    record.became_known_at = Some(RECEIVED.into());
    record.became_known_at_basis = BecameKnownAtBasis::ProviderImport;
    record
}

fn key(record_id: &str, method: &str, key: &str) -> RecordImportKey {
    RecordImportKey {
        record_id: record_id.into(),
        match_key_method: method.into(),
        match_key: key.into(),
        imported_at: RECEIVED.into(),
    }
}

/// An Apple Health run whose offset changes inside the route, a Garmin ride
/// whose points have no time receipt, and a deleted walk, written as 3.1.0
/// wrote them.
fn write_3_1_0_routes(store: &mut Store) {
    let source = decode(
        RecordType::Source,
        serde_json::json!({ "source_type": "export_file", "data_writer": "Invented Watch", "data_route": "apple_health" }),
    );
    let point = |at: &str, lat: f64, text: &str, offset: &str, fields: Value| {
        serde_json::json!({
            "recorded_at": at, "latitude_deg": lat, "longitude_deg": -97.0,
            "input_timestamp": { "timestamp_text": text, "utc_offset_text": offset,
                "utc_offset_meaning": "meaning_not_documented", "timestamp_basis": "source_offset_timestamp" },
            "supplied_fields": fields
        })
    };
    let run_route = serde_json::json!([
        point(
            "2026-11-01T06:58:00.000Z",
            30.0,
            "2026-11-01 01:58:00 -0500",
            "-0500",
            serde_json::json!({ "altitude": "150", "course": "90", "speed": "3.5" })
        ),
        point(
            "2026-11-01T06:59:00.000Z",
            30.001,
            "2026-11-01 01:59:00 -0500",
            "-0500",
            serde_json::json!({ "altitude": "151", "course": "91", "speed": "-1" })
        ),
        point(
            "2026-11-01T07:00:00.000Z",
            30.002,
            "2026-11-01 01:00:00 -0600",
            "-0600",
            serde_json::json!({ "altitude": "152" })
        ),
    ]);
    let ride_route = serde_json::json!([
        { "recorded_at": "2026-11-03T15:00:00.000Z", "latitude_deg": 40.0, "longitude_deg": -105.0 },
        { "recorded_at": "2026-11-03T15:00:05.000Z", "latitude_deg": 40.0005, "longitude_deg": -105.0 }
    ]);
    let walk_route = serde_json::json!([
        { "recorded_at": "2026-11-04T09:00:00.000Z", "latitude_deg": 41.0, "longitude_deg": -100.0 }
    ]);
    store
        .apply(Changes {
            creates: vec![
                create(SOURCE, source),
                create(APPLE_RUN, workout("2026-11-01T06:50:00.000Z", "2026-11-01T07:10:00.000Z", run_route)),
                create(GARMIN_RIDE, workout("2026-11-03T15:00:00.000Z", "2026-11-03T15:30:00.000Z", ride_route)),
                create(DELETED_WALK, workout("2026-11-04T09:00:00.000Z", "2026-11-04T09:20:00.000Z", walk_route)),
            ],
            import_keys: vec![
                key(
                    APPLE_RUN,
                    "apple_health/v1",
                    &format!(r#"["workout_session","{SOURCE}","2026-11-01T06:50:00.000Z",0]"#),
                ),
                key(GARMIN_RIDE, "garmin_account/v1", "ride.gpx"),
            ],
            ..Changes::default()
        })
        .unwrap();
    store
        .apply(Changes {
            deletions: vec![Deletion {
                record_id: DELETED_WALK.into(),
                expected_revision: 1,
                deleted_by: RecordActor::Athlete,
                deleted_at: Some("2026-11-05T00:00:00.000Z".into()),
            }],
            ..Changes::default()
        })
        .unwrap();
}

/// A route recording: its data, readings, and import keys.
struct Recorded {
    record_id: String,
    data: DeviceRecordingData,
    readings: Vec<Reading>,
    keys: Vec<(String, String)>,
}

fn recordings_of(store: &Store, workout_id: &str) -> Vec<Recorded> {
    let mut out: Vec<Recorded> = store
        .list_records(&ListOptions {
            record_type: Some(RecordType::DeviceRecording),
            include_deleted: true,
            limit: 100,
        })
        .unwrap()
        .into_iter()
        .filter_map(|record| {
            let RecordData::DeviceRecording(data) = record.data else { return None };
            (data.workout_session_id.as_deref() == Some(workout_id)).then(|| {
                let keys = direct(store.path())
                    .prepare("SELECT match_key_method, match_key FROM record_import_keys WHERE record_id = ?1")
                    .unwrap()
                    .query_map([&record.record_id], |row| Ok((row.get(0)?, row.get(1)?)))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                Recorded {
                    readings: store.recording_readings(&record.record_id, None).unwrap(),
                    record_id: record.record_id,
                    data,
                    keys,
                }
            })
        })
        .collect();
    out.sort_by(|left, right| {
        (&left.data.start_at, left.data.quantity.as_str()).cmp(&(&right.data.start_at, right.data.quantity.as_str()))
    });
    out
}

fn current_workout(store: &Store, record_id: &str) -> (CurrentRecord, WorkoutSessionData) {
    let record = store.get_record(record_id).unwrap().unwrap();
    let RecordData::WorkoutSession(data) = record.data.clone() else { panic!("{record_id} is not a workout") };
    (record, data)
}

fn ath_tool() -> RecordActor {
    RecordActor::Tool { tool: "ath".into(), tool_version: SOFTWARE_VERSION.into() }
}

/// What a moved Apple run and Garmin ride hold, wherever the move ran.
fn assert_moved(store: &Store) {
    // The run: a new revision without `route`, written by the ath tool.
    let (run, data) = current_workout(store, APPLE_RUN);
    assert!(data.route.is_none());
    assert_eq!(run.current_revision, 2);
    let history = store.revisions(APPLE_RUN).unwrap();
    let RecordData::WorkoutSession(first) = &history[0].data else { panic!() };
    assert_eq!(first.route.as_ref().unwrap().len(), 3, "the first revision keeps its points");
    assert_eq!(history[1].changed_by, ath_tool());
    assert_eq!(history[1].became_known_at_basis, BecameKnownAtBasis::LocalWrite);

    // One position, altitude, and speed recording for each offset.
    let recorded = recordings_of(store, APPLE_RUN);
    let summary: Vec<(&str, &str, usize, Option<&str>)> = recorded
        .iter()
        .map(|item| {
            (
                item.data.quantity.as_str(),
                item.data.start_at.as_str(),
                item.readings.len(),
                item.data.input_start_timestamp.utc_offset_text.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("altitude", "2026-11-01T06:58:00.000Z", 2, Some("-0500")),
            ("position", "2026-11-01T06:58:00.000Z", 2, Some("-0500")),
            ("speed", "2026-11-01T06:58:00.000Z", 1, Some("-0500")),
            ("altitude", "2026-11-01T07:00:00.000Z", 1, Some("-0600")),
            ("position", "2026-11-01T07:00:00.000Z", 1, Some("-0600")),
        ]
    );
    let position = &recorded[1];
    assert_eq!(position.data.input_start_timestamp.timestamp_text.as_deref(), Some("2026-11-01 01:58:00 -0500"));
    assert_eq!(position.data.source_id, SOURCE);
    assert_eq!(position.data.received_at, RECEIVED);
    assert_eq!(position.data.end_at, "2026-11-01T06:59:00.000Z");
    assert_eq!(
        position.readings.iter().map(|reading| (reading.offset_ms, reading.value)).collect::<Vec<_>>(),
        [(0, ReadingValue::Position(30.0, -97.0)), (60_000, ReadingValue::Position(30.001, -97.0))]
    );
    assert_eq!(recorded[0].readings[1].value, ReadingValue::Number(151.0));
    assert_eq!(recorded[2].readings[0].value, ReadingValue::Number(3.5));
    assert_eq!(recorded[4].readings[0].value, ReadingValue::Position(30.002, -97.0));
    // The keys the Apple reader writes, numbered as the workout's key is.
    assert_eq!(
        position.keys,
        [(
            "apple_health/v1".to_string(),
            format!(r#"["device_recording","{SOURCE}","position","2026-11-01T06:50:00.000Z",0]"#)
        )]
    );
    assert_eq!(
        recorded[4].keys[0].1,
        format!(r#"["device_recording","{SOURCE}","position:2","2026-11-01T06:50:00.000Z",0]"#)
    );

    // The ride: its points kept no offset, and its key is the file's.
    let recorded = recordings_of(store, GARMIN_RIDE);
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].keys, [("garmin_account/v1".to_string(), "ride.gpx:recording:position".to_string())]);
    let receipt = &recorded[0].data.input_start_timestamp;
    assert_eq!(receipt.timestamp_text.as_deref(), Some("2026-11-03T15:00:00.000Z"));
    assert_eq!(receipt.utc_offset_missing_reason, Some(MissingReason::NotExposedByRoute));
    assert_eq!(recorded[0].readings[1].offset_ms, 5_000);

    // The deleted walk keeps its route in its history.
    let (walk, data) = current_workout(store, DELETED_WALK);
    assert!(walk.is_deleted);
    assert_eq!(walk.current_revision, 1);
    assert_eq!(data.route.as_ref().unwrap().len(), 1);
    assert!(recordings_of(store, DELETED_WALK).is_empty());
    assert!(athleticstandard::store::check::check_database(store).unwrap().valid);
}

#[test]
fn migration_step_10_moves_stored_routes_into_recordings() {
    let directory = TempDir::new();
    let mut store = step_9_store(directory.path());
    write_3_1_0_routes(&mut store);
    // A step-9 write keeps the route inside the workout.
    assert_eq!(current_workout(&store, APPLE_RUN).1.route.as_ref().unwrap().len(), 3);
    let before = store.database_revision().unwrap();
    let backup = directory.path().join("before-step-10.ath.sqlite");
    let result =
        execute_confirmed_migration(&mut store, &MigrationOptions { backup_path: Some(backup), now_millis: None })
            .unwrap();
    assert!(result.migrated);
    assert_eq!(store.metadata().sql_schema_version, SQL_SCHEMA_VERSION);
    assert_eq!(store.metadata().athleticstandard_version, ATHLETIC_STANDARD_VERSION);
    assert_eq!(store.database_revision().unwrap(), before + 1, "the move is one change");
    assert_moved(&store);

    // Erasing the run's position recording still lists the workout, whose
    // first revision holds the points (3.0.0 release gate 3).
    let position = &recordings_of(&store, APPLE_RUN)[1];
    let preview = preview_erasure(&store, &position.record_id, 1).unwrap();
    assert_eq!(preview.also_holding_locations.len(), 1);
    assert_eq!(preview.also_holding_locations[0].record_id, APPLE_RUN);
}

#[test]
fn a_package_from_before_3_2_0_moves_its_routes_after_the_restore() {
    let directory = TempDir::new();
    let mut older = step_9_store(&made(directory.path().join("older")));
    write_3_1_0_routes(&mut older);
    let revision = older.database_revision().unwrap();
    let path = older.path().to_path_buf();
    drop(older);
    // Export the records as 3.1.0 held them: only the metadata row changes,
    // so this program exports them, and the package then says 3.1.0.
    direct(&path)
        .execute_batch(&format!(
            "UPDATE database_metadata SET sql_schema_version = {SQL_SCHEMA_VERSION},
                    athleticstandard_version = '{ATHLETIC_STANDARD_VERSION}';
             PRAGMA user_version = {SQL_SCHEMA_VERSION};"
        ))
        .unwrap();
    let older = Store::open(&path, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    let package = directory.path().join("package");
    export_package(&older, &package, &ExportOptions::default()).unwrap();
    drop(older);
    let document = package.join(PACKAGE_DOCUMENT);
    let text = std::fs::read_to_string(&document).unwrap();
    let text = text.replacen(
        &format!("\"athleticstandard_version\": \"{ATHLETIC_STANDARD_VERSION}\""),
        "\"athleticstandard_version\": \"3.1.0\"",
        1,
    );
    assert!(text.contains("\"athleticstandard_version\": \"3.1.0\""));
    std::fs::write(&document, text).unwrap();
    // The manifest names the 3.2.0 document's hash; a package may leave it out.
    std::fs::remove_file(package.join(MANIFEST_DOCUMENT)).unwrap();

    let mut store = Store::create(directory.path().join("restored.ath.sqlite"), CreateOptions::default()).unwrap();
    let preview = preview_package_import(&store, &package).unwrap();
    assert!(preview.restore);
    let applied = apply_package_import(&mut store, &preview, &[]).unwrap();
    assert_eq!(applied.database_revision, revision + 1, "the move follows the restore as one more change");
    assert_moved(&store);
}

#[test]
fn a_write_that_carries_a_route_is_saved_then_moved_in_the_same_write() {
    let directory = TempDir::new();
    let mut store = Store::create(directory.path().join("athlete.ath.sqlite"), CreateOptions::default()).unwrap();
    let before = store.database_revision().unwrap();
    let source = decode(
        RecordType::Source,
        serde_json::json!({ "source_type": "export_file", "data_writer": "Invented Watch", "data_route": "apple_health" }),
    );
    let route = serde_json::json!([
        { "recorded_at": "2026-11-03T15:00:00.000Z", "latitude_deg": 40.0, "longitude_deg": -105.0,
          "input_timestamp": receipt("2026-11-03T10:00:00-05:00", "-05:00"), "supplied_fields": { "ele": "1600" } },
        { "recorded_at": "2026-11-03T15:00:05.000Z", "latitude_deg": 40.0005, "longitude_deg": -105.0,
          "input_timestamp": receipt("2026-11-03T10:00:05-05:00", "-05:00"), "supplied_fields": { "ele": "1601.5" } }
    ]);
    let applied = store
        .apply(Changes {
            creates: vec![
                create(SOURCE, source),
                create(GARMIN_RIDE, workout("2026-11-03T15:00:00.000Z", "2026-11-03T15:30:00.000Z", route.clone())),
            ],
            ..Changes::default()
        })
        .unwrap();
    assert_eq!(store.database_revision().unwrap(), before + 1, "one write");
    // The workout's entry is its moved revision, and the recordings follow.
    let types: Vec<(RecordType, u64)> =
        applied.records.iter().map(|record| (record.record_type(), record.current_revision)).collect();
    assert_eq!(
        types,
        [
            (RecordType::Source, 1),
            (RecordType::WorkoutSession, 2),
            (RecordType::DeviceRecording, 1),
            (RecordType::DeviceRecording, 1),
        ]
    );
    let history = store.revisions(GARMIN_RIDE).unwrap();
    let RecordData::WorkoutSession(sent) = &history[0].data else { panic!() };
    assert_eq!(sent.route.as_ref().unwrap().len(), 2, "saved as sent");
    assert_eq!(history[1].changed_by, ath_tool());
    assert!(current_workout(&store, GARMIN_RIDE).1.route.is_none());
    let recorded = recordings_of(&store, GARMIN_RIDE);
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[0].data.quantity, RecordingQuantity::Altitude);
    assert_eq!(recorded[0].readings[1].value, ReadingValue::Number(1601.5));
    assert_eq!(recorded[1].data.input_start_timestamp.utc_offset_text.as_deref(), Some("-05:00"));
    assert!(recorded.iter().all(|item| item.keys.is_empty()), "a direct write has no import key");

    // A correction that carries a route moves it the same way.
    let (record, mut data) = current_workout(&store, GARMIN_RIDE);
    data.route = Some(serde_json::from_value(route).unwrap());
    data.name = Some("Corrected ride".into());
    store
        .apply(Changes {
            corrections: vec![athleticstandard::store::Correction {
                record_id: GARMIN_RIDE.into(),
                expected_revision: record.current_revision,
                data: RecordData::WorkoutSession(data),
                extensions: ExtensionsUpdate::Keep,
                changed_by: RecordActor::Athlete,
                became_known_at: None,
                became_known_at_basis: BecameKnownAtBasis::LocalWrite,
                stale_style: StaleStyle::Revision,
            }],
            ..Changes::default()
        })
        .unwrap();
    let (record, data) = current_workout(&store, GARMIN_RIDE);
    assert_eq!((record.current_revision, data.route.is_none()), (4, true));
    assert_eq!(data.name.as_deref(), Some("Corrected ride"));
    assert_eq!(recordings_of(&store, GARMIN_RIDE).len(), 4);
}

#[test]
fn importing_the_same_apple_export_after_the_move_matches_every_record() {
    // The records an Apple Health import writes in 3.2.0.
    let export = repository_root().join("tests/fixtures/exports/apple-inline-route");
    let options = ImportOptions { received_at: Some(RECEIVED.into()) };
    let directory = TempDir::new();
    let mut current = Store::create(directory.path().join("current.ath.sqlite"), CreateOptions::default()).unwrap();
    import::preview(&current, &export, &options).unwrap().apply(&mut current).unwrap();
    let records = current.list_records(&ListOptions { record_type: None, include_deleted: false, limit: 100 }).unwrap();
    let keys: Vec<(String, String, String)> = direct(current.path())
        .prepare("SELECT record_id, match_key_method, match_key FROM record_import_keys")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();

    // The same records as 3.1.0 wrote them: no recordings, and the run's
    // points inside it, as the 2.1.0 golden file stores them.
    let mut older = step_9_store(&made(directory.path().join("older")));
    let point = |at: &str, lat: f64, lon: f64, text: &str, altitude: &str| {
        serde_json::json!({
            "recorded_at": at, "latitude_deg": lat, "longitude_deg": lon,
            "input_timestamp": { "timestamp_text": text, "utc_offset_text": "-0500",
                "utc_offset_meaning": "meaning_not_documented", "timestamp_basis": "source_offset_timestamp" },
            "supplied_fields": { "altitude": altitude }
        })
    };
    let route: Vec<RoutePoint> = serde_json::from_value(serde_json::json!([
        point("2026-06-14T13:01:00.000Z", 12.5, 56.5, "2026-06-14 08:01:00 -0500", "200"),
        point("2026-06-14T13:02:00.000Z", 12.75, 56.75, "2026-06-14 08:02:00 -0500", "201"),
    ]))
    .unwrap();
    let mut creates = Vec::new();
    let mut moved = Vec::new();
    for record in &records {
        let mut data = record.data.clone();
        match &mut data {
            RecordData::DeviceRecording(_) => {
                moved.push(record.record_id.clone());
                continue;
            }
            RecordData::WorkoutSession(workout) if workout.activity_type.as_deref() == Some("running") => {
                workout.route = Some(route.clone());
            }
            _ => {}
        }
        let mut new = create(&record.record_id, data);
        new.created_at = Some(record.created_at.clone());
        creates.push(new);
    }
    let import_keys = keys
        .iter()
        .filter(|(record_id, _, _)| !moved.contains(record_id))
        .map(|(record_id, method, text)| key(record_id, method, text))
        .collect();
    older.apply(Changes { creates, import_keys, ..Changes::default() }).unwrap();
    execute_confirmed_migration(
        &mut older,
        &MigrationOptions { backup_path: Some(directory.path().join("older-backup.ath.sqlite")), now_millis: None },
    )
    .unwrap();

    // Each moved recording has the key the reader wrote.
    let moved_keys: Vec<String> = direct(older.path())
        .prepare(
            "SELECT match_key FROM record_import_keys JOIN records USING (record_id)
              WHERE records.record_type = 'device_recording' ORDER BY match_key",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut wanted: Vec<String> =
        keys.iter().filter(|(record_id, _, _)| moved.contains(record_id)).map(|(_, _, text)| text.clone()).collect();
    wanted.sort();
    assert_eq!(moved_keys, wanted);

    // The same export again matches every record and writes nothing.
    let later = ImportOptions { received_at: Some("2026-11-03T12:00:00.000Z".into()) };
    let revision = older.database_revision().unwrap();
    let preview = import::preview(&older, &export, &later).unwrap();
    assert_eq!((preview.new_record_count(), preview.changed_record_count()), (0, 0));
    preview.apply(&mut older).unwrap();
    assert_eq!(older.database_revision().unwrap(), revision);
}

/// Make a folder and return it.
fn made(path: PathBuf) -> PathBuf {
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// The protocol's `records.write` goes through the same store write, so a
/// workout it sends with `route` ends up with a position recording (D350).
#[test]
fn the_protocol_write_of_a_route_ends_as_a_recording() {
    let directory = TempDir::new();
    let path = directory.path().join("athlete.ath.sqlite");
    let mut store = Some(Store::create(&path, CreateOptions::default()).unwrap());
    let athlete = serde_json::json!({ "author_type": "athlete" });
    let source = athleticstandard::protocol::run_in_process(
        "records.write",
        json::parse(
            &serde_json::json!({ "inputs": [{ "record_type": "source", "changed_by": athlete,
                "data": { "source_type": "wearable", "data_writer": "Invented Band", "data_route": "provider_export" } }] })
            .to_string(),
        )
        .unwrap(),
        &mut store,
    )
    .unwrap();
    let source_id = source.output["records"][0]["record_id"].as_str().unwrap().to_string();
    let RecordData::WorkoutSession(mut data) =
        workout("2026-11-03T15:00:00.000Z", "2026-11-03T15:30:00.000Z", Value::Null)
    else {
        panic!()
    };
    data.source_id = source_id;
    let mut data = RecordData::WorkoutSession(data).to_value();
    data["route"] = serde_json::json!([
        { "recorded_at": "2026-11-03T15:00:00.000Z", "latitude_deg": 40.0, "longitude_deg": -105.0 },
        { "recorded_at": "2026-11-03T15:00:05.000Z", "latitude_deg": 40.0005, "longitude_deg": -105.0 }
    ]);
    let written = athleticstandard::protocol::run_in_process(
        "records.write",
        json::parse(
            &serde_json::json!({ "inputs": [{ "record_type": "workout_session", "changed_by": athlete, "data": data }] })
                .to_string(),
        )
        .unwrap(),
        &mut store,
    )
    .unwrap();
    let store = store.unwrap();
    let records = written.output["records"].as_array().unwrap();
    assert_eq!(records[0]["record_type"], "workout_session");
    assert_eq!(records[0]["current_revision"], 2);
    let workout_id = records[0]["record_id"].as_str().unwrap();
    assert!(current_workout(&store, workout_id).1.route.is_none());
    let recorded = recordings_of(&store, workout_id);
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].readings.len(), 2);
}
