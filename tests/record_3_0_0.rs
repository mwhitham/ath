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
