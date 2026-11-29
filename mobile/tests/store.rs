//! The phone storage binding on real `.ath.sqlite` files (D327, D328).
//!
//! The Swift and Kotlin tests run the same steps through the packages.

use std::path::{Path, PathBuf};

use athleticstandard::store::{OpenOptions, Store, SQL_SCHEMA_VERSION};
use athleticstandard_core::json::{self, Value};
use athleticstandard_mobile::{
    AthleticStandardError, CreateDatabaseOptions, Database, ListRecordsOptions, OpenDatabaseOptions,
};

const SOURCE_ID: &str = "01890f3e-e7d3-7cc0-88c8-000000000003";
const WORKOUT_ID: &str = "01890f3e-e7d3-7cc0-88c8-000000000064";

fn create_options() -> CreateDatabaseOptions {
    CreateDatabaseOptions {
        database_id: Some("01890f3e-e7d3-7cc0-88c8-0000000000aa".into()),
        created_at: Some("2026-01-02T03:04:05.678Z".into()),
    }
}

fn open_options() -> OpenDatabaseOptions {
    OpenDatabaseOptions { read_only: false, allow_outdated_schema: false, expected_database_id: None }
}

fn workout_data(end_at: &str) -> String {
    format!(
        r#"{{"source_id":"{SOURCE_ID}","received_at":"2026-01-02T03:04:05.678Z","received_at_basis":"import_time","start_at":"2026-01-02T03:04:05.678Z","end_at":"{end_at}","input_start_timestamp":{{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"}},"input_end_timestamp":{{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"}},"source_reported_summaries":[]}}"#
    )
}

/// A source and one workout from it, written in one change.
fn write_workout(database: &Database) -> Value {
    let request = format!(
        r#"{{"inputs":[{{"record_id":"{SOURCE_ID}","record_type":"source","created_at":"2026-01-02T03:04:05.678Z","data":{{"source_type":"wearable","data_writer":"Example Band","data_route":"provider_export"}},"changed_by":{{"author_type":"athlete"}}}},{{"record_id":"{WORKOUT_ID}","record_type":"workout_session","created_at":"2026-01-02T03:04:05.678Z","data":{},"changed_by":{{"author_type":"athlete"}}}}]}}"#,
        workout_data("2026-01-02T04:04:05.678Z")
    );
    parse(database.write_records(request.into_bytes()).unwrap())
}

fn correct_workout(
    database: &Database,
    expected_revision: u64,
    end_at: &str,
) -> Result<Vec<u8>, AthleticStandardError> {
    let request = format!(
        r#"{{"record_id":"{WORKOUT_ID}","expected_revision":{expected_revision},"data":{},"changed_by":{{"author_type":"athlete"}},"became_known_at":"2026-01-03T00:00:00.000Z"}}"#,
        workout_data(end_at)
    );
    database.correct_record(request.into_bytes())
}

fn parse(bytes: Vec<u8>) -> Value {
    json::parse(std::str::from_utf8(&bytes).unwrap()).unwrap()
}

/// A path in the test's folder. The folder is resolved, as the desktop store
/// that checks the phone's files refuses a path through a symbolic link.
fn path_in(folder: &Path, name: &str) -> String {
    std::fs::canonicalize(folder).unwrap().join(name).display().to_string()
}

#[test]
fn create_edit_close_and_reopen() {
    let folder = tempfile::tempdir().unwrap();
    let path = path_in(folder.path(), "athlete.ath.sqlite");
    let database = Database::create(path.clone(), create_options()).unwrap();
    let info = database.info().unwrap();
    assert_eq!(info.database_id, "01890f3e-e7d3-7cc0-88c8-0000000000aa");
    assert_eq!(info.database_revision, 0);
    assert!(info.writable);

    let written = write_workout(&database);
    assert_eq!(written["database_revision"], Value::from(1));
    let corrected = parse(correct_workout(&database, 1, "2026-01-02T04:30:05.678Z").unwrap());
    assert_eq!(corrected["record"]["current_revision"], Value::from(2));
    assert_eq!(database.info().unwrap().database_revision, 2);
    database.close().unwrap();
    assert!(database.is_closed());
    assert!(matches!(database.info(), Err(AthleticStandardError::Closed { .. })));

    let reopened = Database::open(path.clone(), open_options()).unwrap();
    let record = parse(reopened.get_record(WORKOUT_ID.into()).unwrap().unwrap());
    assert_eq!(record["current_revision"], Value::from(2));
    assert_eq!(record["data"]["end_at"], Value::from("2026-01-02T04:30:05.678Z"));
    let revisions = parse(reopened.record_revisions(WORKOUT_ID.into()).unwrap());
    assert_eq!(revisions.as_array().unwrap().len(), 2);
    let listed = parse(
        reopened
            .list_records(ListRecordsOptions {
                record_type: Some("workout_session".into()),
                include_deleted: false,
                limit: None,
            })
            .unwrap(),
    );
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(reopened.get_record("01890f3e-e7d3-7cc0-88c8-0000000000ff".into()).unwrap(), None);
    reopened.close().unwrap();

    // The desktop store reads what the phone binding wrote.
    let store = Store::open(&path, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    assert_eq!(store.get_record(WORKOUT_ID).unwrap().unwrap().current_revision, 2);
    store.close().unwrap();
}

#[test]
fn a_stale_correction_is_refused_and_changes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::create(path_in(folder.path(), "athlete.ath.sqlite"), create_options()).unwrap();
    write_workout(&database);
    correct_workout(&database, 1, "2026-01-02T04:30:05.678Z").unwrap();
    let error = correct_workout(&database, 1, "2026-01-02T04:45:05.678Z").unwrap_err();
    assert_eq!(
        error,
        AthleticStandardError::Stale {
            detail: format!("Record {WORKOUT_ID} is at revision 2, not expected revision 1")
        }
    );
    assert_eq!(database.info().unwrap().database_revision, 2);
}

#[test]
fn an_invalid_edit_returns_the_desktop_issues() {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::create(path_in(folder.path(), "athlete.ath.sqlite"), create_options()).unwrap();
    write_workout(&database);
    let error = correct_workout(&database, 1, "2026-01-01T00:00:00.000Z").unwrap_err();
    let AthleticStandardError::Invalid { detail, issues } = error else { panic!("expected an invalid record") };
    assert_eq!(detail, "data.end_at: Workout session end cannot precede its start");
    assert_eq!(issues[0].path_text, "data.end_at");
}

#[test]
fn a_read_only_open_refuses_writes() {
    let folder = tempfile::tempdir().unwrap();
    let path = path_in(folder.path(), "athlete.ath.sqlite");
    let database = Database::create(path.clone(), create_options()).unwrap();
    write_workout(&database);
    database.close().unwrap();
    let read_only = Database::open(path, OpenDatabaseOptions { read_only: true, ..open_options() }).unwrap();
    assert!(!read_only.info().unwrap().writable);
    let error = correct_workout(&read_only, 1, "2026-01-02T04:30:05.678Z").unwrap_err();
    assert!(matches!(error, AthleticStandardError::Refused { .. }), "{error:?}");
    assert_eq!(read_only.info().unwrap().database_revision, 1);
}

#[test]
fn another_database_at_the_same_path_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = path_in(folder.path(), "athlete.ath.sqlite");
    Database::create(path.clone(), create_options()).unwrap().close().unwrap();
    let error = Database::open(
        path,
        OpenDatabaseOptions {
            expected_database_id: Some("01890f3e-e7d3-7cc0-88c8-0000000000bb".into()),
            ..open_options()
        },
    )
    .err()
    .unwrap();
    assert!(matches!(error, AthleticStandardError::Refused { .. }), "{error:?}");
}

fn outdated_copy(folder: &Path) -> String {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/version-2-1-0/athlete.ath.sqlite");
    let path = folder.join("outdated.ath.sqlite");
    std::fs::copy(source, &path).unwrap();
    path.display().to_string()
}

#[test]
fn an_outdated_file_needs_a_migration_with_a_verified_backup() {
    let folder = tempfile::tempdir().unwrap();
    let path = outdated_copy(folder.path());
    let error = Database::open(path.clone(), open_options()).err().unwrap();
    let AthleticStandardError::MigrationRequired { preview, .. } = error else { panic!("expected a migration") };
    let preview = parse(preview);
    assert_eq!(preview["target_sql_schema_version"], Value::from(SQL_SCHEMA_VERSION));

    let outdated =
        Database::open(path.clone(), OpenDatabaseOptions { allow_outdated_schema: true, ..open_options() }).unwrap();
    let preview = parse(outdated.migration_preview().unwrap());
    assert!(preview["source_sql_schema_version"].as_u64().unwrap() < u64::from(SQL_SCHEMA_VERSION));
    let backup = path_in(folder.path(), "before-migration.ath.sqlite");
    let result = parse(outdated.migrate(backup.clone()).unwrap());
    assert_eq!(result["migrated"], Value::Bool(true), "{result:?}");
    // Compare the file name, so the check holds with either path separator.
    let backup_path = Path::new(result["backup_path"].as_str().unwrap());
    assert_eq!(backup_path.file_name(), Some(std::ffi::OsStr::new("before-migration.ath.sqlite")), "{result:?}");
    outdated.close().unwrap();
    assert!(Path::new(&backup).exists());

    let migrated = Database::open(path, open_options()).unwrap();
    assert_eq!(migrated.info().unwrap().sql_schema_version, SQL_SCHEMA_VERSION);
}

#[test]
fn a_saved_copy_holds_edits_still_in_the_companion_log() {
    let folder = tempfile::tempdir().unwrap();
    let path = path_in(folder.path(), "athlete.ath.sqlite");
    let database = Database::create(path.clone(), create_options()).unwrap();
    write_workout(&database);
    correct_workout(&database, 1, "2026-01-02T04:30:05.678Z").unwrap();
    assert!(Path::new(&format!("{path}-wal")).exists(), "the edit is still in the companion log");

    // Copying only the main file of an open database can miss the edit.
    let raw = path_in(folder.path(), "raw-copy.ath.sqlite");
    std::fs::copy(&path, &raw).unwrap();
    let raw_revision = Store::open(&raw, OpenOptions { read_only: true, allow_outdated_schema: false })
        .map(|store| store.database_revision().unwrap_or(0))
        .unwrap_or(0);
    assert!(raw_revision < 2, "the main file alone lags the edit");

    let saved = database.save_copy(path_in(folder.path(), "saved.ath.sqlite")).unwrap();
    assert_eq!(saved.database_revision, 2);
    assert_eq!(saved.database_id, "01890f3e-e7d3-7cc0-88c8-0000000000aa");
    assert_eq!(saved.sha256, athleticstandard_mobile::file_sha256(saved.path.clone()).unwrap());
    assert!(!Path::new(&format!("{}-wal", saved.path)).exists(), "the copy is one self-contained file");
    let copy = Store::open(&saved.path, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    assert_eq!(copy.get_record(WORKOUT_ID).unwrap().unwrap().current_revision, 2);

    // A copy is never written over an existing file.
    let error = database.save_copy(saved.path.clone()).unwrap_err();
    assert!(matches!(error, AthleticStandardError::Refused { .. }), "{error:?}");
}

#[test]
fn only_listed_operations_run_on_a_phone() {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::create(path_in(folder.path(), "athlete.ath.sqlite"), create_options()).unwrap();
    let stats = database.run_operation("database.stats".into(), b"{}".to_vec()).unwrap();
    assert!(!stats.output.is_empty());
    let error = database.run_operation("backtest.run".into(), b"{}".to_vec()).unwrap_err();
    assert!(matches!(error, AthleticStandardError::Refused { .. }), "{error:?}");
    let error = database.run_operation("records.read".into(), b"{".to_vec()).unwrap_err();
    assert!(matches!(error, AthleticStandardError::MalformedJson { .. }), "{error:?}");
}
