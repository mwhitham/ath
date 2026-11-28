//! The 3.0.0 additions. This file starts with migration step 8 (D292): the
//! records table is rebuilt once so record types are rows in `record_types`,
//! and every row and every revision stays as it was (release gate 4, locally).

// The maintenance helpers own this program's temporary folders.
mod maintenance_support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use athleticstandard::model::RecordType;
use athleticstandard::store::check::check_database;
use athleticstandard::store::contract;
use athleticstandard::store::migrate::{execute_confirmed_migration, MigrationOptions};
use athleticstandard::store::{OpenOptions, Store, SQL_SCHEMA_VERSION};
use maintenance_support::{copy_fixture, demo_fixture, direct, inspect, repository, version_200_fixture};

/// Run the published steps after `from` up to step 7 on a copy, as the program
/// of each version would have, so the copy is a 2.1.3 database.
fn at_step_7(fixture: &Path, prefix: &str) -> PathBuf {
    let path = copy_fixture(fixture, prefix, true);
    let from: u32 = inspect(&path).query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
    // The confirmed migration of this program would go on to step 8, so the
    // steps up to 7 run here one by one. Step 2 also needs its runner's
    // repair, so a fixture must start at step 2 or later.
    assert!(from >= 2, "{} starts at step {from}", fixture.display());
    let migrations = repository().join("spec/sql/migrations");
    let connection = direct(&path);
    connection.execute_batch("PRAGMA journal_mode = DELETE; BEGIN IMMEDIATE; PRAGMA defer_foreign_keys = ON;").unwrap();
    let files = [
        (2, "002-provider-encoding-repair.sql"),
        (3, "003-version-2.sql"),
        (4, "004-version-2-1.sql"),
        (5, "005-version-2-1-1.sql"),
        (6, "006-version-2-1-2.sql"),
        (7, "007-version-2-1-3.sql"),
    ];
    for (step, file) in files {
        if step > from {
            connection.execute_batch(&fs::read_to_string(migrations.join(file)).unwrap()).unwrap();
        }
    }
    connection.execute_batch("PRAGMA user_version = 7; COMMIT;").unwrap();
    path
}

/// Every row of every table, except the new lookup table and the version row,
/// which the step changes on purpose. Table definitions are not compared.
fn every_row(path: &Path) -> BTreeMap<String, Vec<String>> {
    let connection = inspect(path);
    let mut statement = connection
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap();
    let tables: Vec<String> = statement.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
    tables
        .into_iter()
        .filter(|table| table != "record_types" && table != "database_metadata")
        .map(|table| {
            let rows = maintenance_support::dump_table(&connection, &table);
            (table, rows)
        })
        .collect()
}

fn records_definition(path: &Path) -> String {
    inspect(path)
        .query_row("SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = 'records'", [], |row| row.get(0))
        .unwrap()
}

fn migrate(path: &Path) {
    let mut store = Store::open(path, OpenOptions { read_only: false, allow_outdated_schema: true }).unwrap();
    let result = execute_confirmed_migration(&mut store, &MigrationOptions::default()).unwrap();
    assert!(result.migrated);
    assert_eq!(store.metadata().sql_schema_version, SQL_SCHEMA_VERSION);
    let report = check_database(&store).unwrap();
    assert!(report.valid && report.issues.is_empty(), "{:?}", report.issues);
    let published = contract::published_contract().unwrap();
    assert_eq!(contract::verify_live_schema(&store, &published).unwrap(), Vec::<String>::new());
    store.close().unwrap();
}

#[test]
fn every_2_x_fixture_moves_to_step_8_with_every_row_unchanged() {
    // The npm 1.0.0 fixture starts at step 1 and goes through the program's
    // full chain in tests/migration.rs.
    for (name, fixture) in [("2.0.0", version_200_fixture()), ("2.1.0 demo", demo_fixture())] {
        let path = at_step_7(&fixture, "ath-step-8-rows-");
        assert!(records_definition(&path).contains("CHECK (record_type IN ("), "{name}");
        let before = every_row(&path);
        assert!(before["record_revisions"].len() > 1, "{name} has history to keep");

        migrate(&path);
        assert_eq!(maintenance_support::stored_versions(&path), ("3.0.0".to_string(), SQL_SCHEMA_VERSION));

        assert_eq!(every_row(&path), before, "{name}: a row changed");
        let definition = records_definition(&path);
        assert!(definition.contains("REFERENCES record_types (record_type)"), "{name}: {definition}");
        assert!(!definition.contains("CHECK (record_type IN"), "{name}: {definition}");
        let types: Vec<String> = {
            let connection = inspect(&path);
            let mut statement =
                connection.prepare("SELECT record_type FROM record_types ORDER BY record_type").unwrap();
            statement.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
        };
        let mut expected: Vec<String> = RecordType::ALL.iter().map(|record_type| record_type.as_str().into()).collect();
        expected.sort();
        assert_eq!(types, expected, "{name}");
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

/// Without the CHECK constraint, the foreign key to record_types still refuses
/// a record type the version does not list.
#[test]
fn an_unlisted_record_type_is_refused_by_the_lookup_table() {
    let path = at_step_7(&demo_fixture(), "ath-step-8-unlisted-");
    migrate(&path);
    let connection = direct(&path);
    let error = connection
        .execute_batch(
            "BEGIN IMMEDIATE;
             INSERT INTO records (record_id, record_type, current_revision, created_at, is_deleted)
             VALUES ('01890f3e-e7d3-7cc0-88c8-0000000000f1', 'not_a_type', 1, '2026-11-27T00:00:00.000Z', 0);
             COMMIT;",
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("FOREIGN KEY constraint failed"), "{error}");
    connection.execute_batch("ROLLBACK;").ok();
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// `ath check` compares the rows of record_types with the version's list.
#[test]
fn check_reports_a_missing_or_extra_record_type_row() {
    let path = at_step_7(&demo_fixture(), "ath-step-8-check-");
    migrate(&path);
    direct(&path)
        .execute_batch(
            "PRAGMA foreign_keys = OFF;
             DELETE FROM record_types WHERE record_type = 'nutrition_model_interpretation';
             INSERT INTO record_types (record_type) VALUES ('not_a_type');",
        )
        .unwrap();
    let store = Store::open(&path, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    let report = check_database(&store).unwrap();
    assert!(!report.valid);
    let messages: Vec<&str> = report.issues.iter().map(|issue| issue.message.as_str()).collect();
    assert!(
        messages.contains(&"record_types is missing the record type nutrition_model_interpretation"),
        "{messages:?}"
    );
    assert!(messages.contains(&"record_types lists not_a_type, which this version does not define"), "{messages:?}");
    drop(store);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// A direct-SQL runner that leaves foreign keys on would delete every row
/// that refers to the old records table. The step's first statement stops it.
#[test]
fn step_8_stops_when_foreign_keys_are_on_and_records_exist() {
    let path = at_step_7(&demo_fixture(), "ath-step-8-guard-");
    let before = every_row(&path);
    let sql = fs::read_to_string(repository().join("spec/sql/migrations/008-version-3-0-0.sql")).unwrap();
    let connection = direct(&path);
    connection.execute_batch("BEGIN IMMEDIATE; PRAGMA defer_foreign_keys = ON;").unwrap();
    let error = connection.execute_batch(&sql).unwrap_err().to_string();
    assert!(error.contains("step_8_needs_foreign_keys_off_while_records_exist"), "{error}");
    connection.execute_batch("ROLLBACK;").unwrap();
    drop(connection);
    assert_eq!(every_row(&path), before);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// The published recipe for direct-SQL runners: foreign keys off before the
/// transaction, the file, an empty foreign-key check, and commit.
#[test]
fn step_8_runs_from_the_published_file_with_foreign_keys_off() {
    let path = at_step_7(&demo_fixture(), "ath-step-8-direct-");
    let before = every_row(&path);
    let sql = fs::read_to_string(repository().join("spec/sql/migrations/008-version-3-0-0.sql")).unwrap();
    let connection = direct(&path);
    connection.execute_batch("PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE;").unwrap();
    connection.execute_batch(&sql).unwrap();
    let broken: i64 =
        connection.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| row.get(0)).unwrap();
    assert_eq!(broken, 0);
    connection.execute_batch("PRAGMA user_version = 8; COMMIT; PRAGMA foreign_keys = ON;").unwrap();
    drop(connection);
    assert_eq!(every_row(&path), before);
    let store = Store::open(&path, OpenOptions { read_only: true, allow_outdated_schema: false }).unwrap();
    let report = check_database(&store).unwrap();
    assert!(report.valid, "{:?}", report.issues);
    drop(store);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

// ---- Shared shapes (spec section 4.1) ------------------------------------

fn shape_issues(name: &str, data: serde_json::Value) -> Vec<String> {
    let value = athleticstandard::json::parse(&data.to_string()).unwrap();
    athleticstandard::model::registry::shape(name)
        .unwrap_or_else(|| panic!("no shape {name}"))
        .issues(&value)
        .iter()
        .map(|issue| issue.message.clone())
        .collect()
}

#[test]
fn the_shared_shapes_accept_their_values_and_refuse_empty_or_wrong_ones() {
    use serde_json::json;
    for sport in [
        "running",
        "walking",
        "cycling",
        "swimming",
        "rowing",
        "cross_country_skiing",
        "strength",
        "functional_fitness",
        "other",
    ] {
        assert_eq!(shape_issues("Sport", json!(sport)), Vec::<String>::new(), "{sport}");
    }
    for machine in ["none", "treadmill", "stationary_bike", "air_bike", "rowing_machine", "ski_erg", "other", "unknown"]
    {
        assert_eq!(shape_issues("Machine", json!(machine)), Vec::<String>::new(), "{machine}");
    }
    assert!(!shape_issues("Sport", json!("indoor_cycling")).is_empty(), "a machine is not a sport");
    assert!(!shape_issues("Machine", json!("smart_trainer")).is_empty());

    assert_eq!(shape_issues("MachineDetails", json!({ "manufacturer": "Example Works" })), Vec::<String>::new());
    assert_eq!(shape_issues("MachineDetails", json!({})), ["machine_details needs a manufacturer, a model, or both"]);

    assert_eq!(
        shape_issues(
            "Environment",
            json!({ "altitude_m": 1600, "temperature_c": -4.5, "humidity_pct": 35, "indoor": false })
        ),
        Vec::<String>::new()
    );
    assert!(!shape_issues("Environment", json!({ "humidity_pct": 101 })).is_empty());
    assert_eq!(
        shape_issues("Environment", json!({})),
        ["environment needs at least one of altitude_m, temperature_c, humidity_pct, or indoor"]
    );
    assert!(!shape_issues("Environment", json!({ "heart_rate_bpm": 150 })).is_empty(), "only the surroundings");

    let threshold = json!({ "record_id": "01890f3e-e7d3-7cc0-88c8-0000000000f2", "revision": 1 });
    assert_eq!(shape_issues("After", json!({ "time_s": 5400, "distance_m": 160000 })), Vec::<String>::new());
    assert_eq!(
        shape_issues("After", json!({ "work_above_threshold_kj": 12.5, "threshold_reference": threshold })),
        Vec::<String>::new()
    );
    assert_eq!(
        shape_issues("After", json!({ "work_above_threshold_kj": 12.5 })),
        ["work_above_threshold_kj needs threshold_reference, the threshold the work is counted above"]
    );
    assert_eq!(
        shape_issues("After", json!({ "time_s": 60, "threshold_reference": threshold })),
        ["threshold_reference is used only with work_above_threshold_kj"]
    );
    assert_eq!(
        shape_issues("After", json!({})),
        ["after needs at least one of time_s, distance_m, work_kj, or work_above_threshold_kj"]
    );
    assert!(!shape_issues("After", json!({ "time_s": -1 })).is_empty());
}

// ---- Retired workout fields (D301) ---------------------------------------

#[test]
fn a_new_workout_or_correction_cannot_set_a_retired_field() {
    use athleticstandard::model::{RecordActor, RecordData};
    use athleticstandard::store::{Changes, Correction, ExtensionsUpdate, NewRecord};
    let path = at_step_7(&demo_fixture(), "ath-retired-fields-");
    migrate(&path);
    let mut store = Store::open(&path, OpenOptions { read_only: false, allow_outdated_schema: false }).unwrap();
    let workout = store.get_record("01890f3e-e7d3-7cc0-88c8-00000000000a").unwrap().unwrap();
    let RecordData::WorkoutSession(data) = workout.data.clone() else { panic!("the demo workout") };
    for (field, message) in [
        ("maximum_heart_rate_bpm", "intensity_reference with quantity maximum_heart_rate"),
        ("resting_heart_rate_bpm", "measured resting heart-rate readings"),
    ] {
        let mut changed = data.clone();
        if field == "maximum_heart_rate_bpm" {
            changed.maximum_heart_rate_bpm = Some(190.0);
        } else {
            changed.resting_heart_rate_bpm = Some(50.0);
        }
        let mut new_workout = NewRecord::new(RecordData::WorkoutSession(changed.clone()), RecordActor::Athlete);
        new_workout.record_id = None;
        let error = store.apply(Changes { creates: vec![new_workout], ..Changes::default() }).unwrap_err().to_string();
        assert!(error.contains(field) && error.contains(message) && error.contains("D301"), "{error}");
        let correction = Correction {
            record_id: workout.record_id.clone(),
            expected_revision: workout.current_revision,
            data: RecordData::WorkoutSession(changed),
            extensions: ExtensionsUpdate::Keep,
            changed_by: RecordActor::Athlete,
            became_known_at: None,
            became_known_at_basis: athleticstandard::model::BecameKnownAtBasis::LocalWrite,
            stale_style: athleticstandard::store::write::StaleStyle::Revision,
        };
        let error =
            store.apply(Changes { corrections: vec![correction], ..Changes::default() }).unwrap_err().to_string();
        assert!(error.contains(field), "{error}");
    }
    // The model still reads a workout that holds them, so saved history stays valid.
    let mut old = data.clone();
    old.maximum_heart_rate_bpm = Some(190.0);
    let value = RecordData::WorkoutSession(old.clone()).to_value();
    assert!(RecordData::decode(athleticstandard::model::RecordType::WorkoutSession, &value).is_ok());
    assert_eq!(old.retired_fields(), ["maximum_heart_rate_bpm"]);
    assert!(old.without_retired_fields().retired_fields().is_empty());
    store.close().unwrap();
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
