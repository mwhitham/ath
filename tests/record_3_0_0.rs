//! The 3.0.0 additions. This file starts with migration step 8 (D292): the
//! records table is rebuilt once so record types are rows in `record_types`,
//! and every row and every revision stays as it was (release gate 4, locally).

// The maintenance helpers own this program's temporary folders.
mod maintenance_support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use athleticstandard::model::{RecordType, ATHLETIC_STANDARD_VERSION};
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

const STEP_8_TABLES: [&str; 9] = [
    "device_recordings",
    "device_recording_blocks",
    "intensity_references",
    "events",
    "event_segments",
    "approvals",
    "calculation_results",
    "calculation_result_values",
    "record_links",
];

/// The table step 11 adds (D370). It starts empty, like the step 8 tables.
const STEP_11_TABLES: [&str; 1] = ["nutrition_targets"];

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
        // A table step 8 or step 11 adds is compared only for being empty.
        .filter(|table| {
            let empty = maintenance_support::dump_table(&connection, table).is_empty();
            let added = STEP_8_TABLES.contains(&table.as_str()) || STEP_11_TABLES.contains(&table.as_str());
            !added || {
                assert!(empty, "{table} is new in step 8 or step 11 and must start empty");
                false
            }
        })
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
        assert_eq!(
            maintenance_support::stored_versions(&path),
            (ATHLETIC_STANDARD_VERSION.to_string(), SQL_SCHEMA_VERSION)
        );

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
    // Windows cannot remove a file that a connection still has open.
    drop(connection);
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
/// transaction, the file, an empty foreign-key check, and commit. The later
/// published steps then run as files too, so the database reaches the
/// program's step.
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
    // Step 9 records the version and changes no table (D334).
    let step_9 = fs::read_to_string(repository().join("spec/sql/migrations/009-version-3-1-0.sql")).unwrap();
    connection.execute_batch(&format!("BEGIN IMMEDIATE; {step_9} PRAGMA user_version = 9; COMMIT;")).unwrap();
    // Step 10 records the version (D337).
    let step_10 = fs::read_to_string(repository().join("spec/sql/migrations/010-version-3-2-0.sql")).unwrap();
    connection.execute_batch(&format!("BEGIN IMMEDIATE; {step_10} PRAGMA user_version = 10; COMMIT;")).unwrap();
    // Step 11 records the version (D370).
    let step_11 = fs::read_to_string(repository().join("spec/sql/migrations/011-version-3-3-0.sql")).unwrap();
    connection.execute_batch(&format!("BEGIN IMMEDIATE; {step_11} PRAGMA user_version = 11; COMMIT;")).unwrap();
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

// ---- The four 3.0.0 record types (spec sections 4.2 to 4.4 and 4.8) -------

pub mod new_types {
    use super::*;
    use athleticstandard::json;
    use athleticstandard::model::{
        registry, ErasureReasonCode, IntensityQuantity, Machine, RecordActor, RecordData, Sport,
    };
    use athleticstandard::package::{erase_record, export_package, preview_erasure, ExportOptions, PACKAGE_DOCUMENT};
    use athleticstandard::store::intensity::InEffectQuery;
    use athleticstandard::store::{Changes, NewRecord};
    use serde_json::{json, Value};

    pub const COACH_ID: &str = "6f1c2e4a-3b5d-4c7e-9f80-1a2b3c4d5e6f";
    const PLAN: &str = "01890f3e-e7d3-7cc0-88c8-000000000014";
    const PLANNED: &str = "01890f3e-e7d3-7cc0-88c8-000000000015";
    const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";
    const APPROVAL: &str = "01890f3e-e7d3-7cc0-88c8-000000000022";

    fn coach() -> Value {
        json!({ "author_type": "coach", "coach": "Example Coach", "coach_id": COACH_ID })
    }

    fn authorship(author: Value, evidence: Value) -> Value {
        json!({ "author": author, "authored_at": "2026-08-12T09:00:00.000Z", "evidence": evidence,
                "content_version": 1, "status": "active" })
    }

    fn issues(shape: &str, data: Value) -> Vec<String> {
        let value = json::parse(&data.to_string()).unwrap();
        registry::shape(shape).unwrap().issues(&value).iter().map(|issue| issue.message.clone()).collect()
    }

    fn threshold(value: f64, date: &str) -> Value {
        json!({ "authorship": authorship(coach(), json!([])), "quantity": "threshold_power", "value": value,
                "unit": "W", "sport": "cycling", "machine": "stationary_bike", "effective_date": date,
                "basis": "set", "method": "coach_set" })
    }

    pub fn demo_store(prefix: &str) -> (PathBuf, Store) {
        let directory = maintenance_support::temporary_dir(prefix);
        let path = demo_support_path(&directory);
        let store = Store::open(&path, OpenOptions { read_only: false, allow_outdated_schema: false }).unwrap();
        (directory, store)
    }

    /// A copy of the committed current demo, with its attachment.
    fn demo_support_path(directory: &std::path::Path) -> PathBuf {
        let demo = repository().join("examples/demo-athlete");
        let path = directory.join("athlete.ath.sqlite");
        fs::copy(demo.join("athlete.ath.sqlite"), &path).unwrap();
        let attachments = directory.join("attachments");
        fs::create_dir_all(&attachments).unwrap();
        for entry in fs::read_dir(demo.join("attachments")).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), attachments.join(entry.file_name())).unwrap();
        }
        path
    }

    fn create(
        store: &mut Store,
        record_type: RecordType,
        data: Value,
        actor: RecordActor,
    ) -> athleticstandard::Result<String> {
        let value = json::parse(&data.to_string()).unwrap();
        let data = RecordData::decode(record_type, &value)?;
        let applied = store.apply(Changes { creates: vec![NewRecord::new(data, actor)], ..Changes::default() })?;
        Ok(applied.records[0].record_id.clone())
    }

    fn coach_actor() -> RecordActor {
        serde_json::from_value(coach()).unwrap()
    }

    #[test]
    fn an_intensity_reference_has_one_unit_per_quantity_and_needs_its_context() {
        assert_eq!(issues("IntensityReferenceData", threshold(250.0, "2026-08-01")), Vec::<String>::new());
        let mut wrong_unit = threshold(250.0, "2026-08-01");
        wrong_unit["unit"] = json!("kW");
        assert_eq!(issues("IntensityReferenceData", wrong_unit), ["threshold_power is written in W"]);
        let mut no_sport = threshold(250.0, "2026-08-01");
        no_sport.as_object_mut().unwrap().remove("sport");
        assert!(issues("IntensityReferenceData", no_sport).contains(&"threshold_power needs sport and machine".into()));
        let mut no_machine = threshold(250.0, "2026-08-01");
        no_machine.as_object_mut().unwrap().remove("machine");
        assert!(issues("IntensityReferenceData", no_machine)[0]
            .starts_with("machine is required wherever sport is present"));
        let mut tested = threshold(250.0, "2026-08-01");
        tested["basis"] = json!("test");
        assert_eq!(
            issues("IntensityReferenceData", tested),
            ["basis test needs evidence: the records the value came from"]
        );
        let mut recorded = threshold(188.0, "2026-08-01");
        recorded["quantity"] = json!("maximum_heart_rate");
        recorded["unit"] = json!("bpm");
        recorded["basis"] = json!("recorded");
        recorded["method"] = json!("highest_heart_rate_held_5_s");
        recorded.as_object_mut().unwrap().remove("sport");
        recorded.as_object_mut().unwrap().remove("machine");
        assert_eq!(
            issues("IntensityReferenceData", recorded.clone()),
            ["basis recorded needs evidence: the records the value came from"]
        );
        recorded["authorship"]["evidence"] = json!([{ "record_id": WORKOUT, "revision": 1 }]);
        assert_eq!(issues("IntensityReferenceData", recorded), Vec::<String>::new(), "a maximum needs no sport");
        let lift = json!({ "authorship": authorship(json!({ "author_type": "athlete" }), json!([])),
            "quantity": "one_rep_max", "value": 183.7, "unit": "kg", "effective_date": "2026-08-01",
            "basis": "test", "method": "one_rep_max_single", "movement": "back squat" });
        assert_eq!(
            issues("IntensityReferenceData", lift.clone()),
            ["basis test needs evidence: the records the value came from"]
        );
        let mut no_movement = lift;
        no_movement["basis"] = json!("set");
        no_movement.as_object_mut().unwrap().remove("movement");
        assert_eq!(
            issues("IntensityReferenceData", no_movement),
            ["one_rep_max needs the movement, in the same words as strength sets"]
        );
        for (quantity, unit) in [
            ("aerobic_threshold_heart_rate", "bpm"),
            ("aerobic_threshold_power", "W"),
            ("aerobic_threshold_speed", "m/s"),
            ("distance_capacity_above_threshold", "m"),
            ("work_capacity_above_threshold", "kJ"),
            ("time_to_exhaustion", "s"),
            ("threshold_speed", "m/s"),
        ] {
            let mut value = threshold(1.0, "2026-08-01");
            value["quantity"] = json!(quantity);
            value["unit"] = json!(unit);
            assert_eq!(issues("IntensityReferenceData", value), Vec::<String>::new(), "{quantity}");
        }
    }

    #[test]
    fn an_event_needs_a_segment_and_an_approval_names_exact_versions() {
        let event = json!({ "authorship": authorship(coach(), json!([])), "title": "Race", "completion_status": "planned",
            "start_date": "2026-09-20", "segments": [] });
        assert_eq!(issues("EventData", event.clone()), ["An event needs at least one segment"]);
        let mut backwards = event.clone();
        backwards["segments"] = json!([{ "label": "run", "sport": "running", "machine": "none" }]);
        backwards["end_date"] = json!("2026-09-19");
        assert_eq!(issues("EventData", backwards), ["An event cannot end before it starts"]);
        let mut no_machine = event;
        no_machine["segments"] = json!([{ "label": "run", "sport": "running" }]);
        assert!(!issues("EventData", no_machine).is_empty(), "a segment needs its machine");

        let approval = |author: Value, status: &str, subjects: Value| {
            let mut data = json!({ "authorship": authorship(author, json!([])), "subjects": subjects });
            data["authorship"]["status"] = json!(status);
            issues("ApprovalData", data)
        };
        let subject = json!([{ "record_id": PLANNED, "revision": 1 }]);
        assert_eq!(approval(coach(), "active", subject.clone()), Vec::<String>::new());
        assert_eq!(approval(json!({ "author_type": "athlete" }), "cancelled", subject.clone()), Vec::<String>::new());
        let agent = json!({ "author_type": "agent", "agent": "planner", "model": "example-model" });
        assert_eq!(
            approval(agent, "active", subject.clone()),
            ["An approval is authored by a coach or the athlete, not by an agent"]
        );
        assert!(approval(coach(), "draft", subject.clone())[0].starts_with("An approval is active or cancelled"));
        assert_eq!(approval(coach(), "active", json!([])), ["An approval names at least one record version"]);
        assert_eq!(
            approval(
                coach(),
                "active",
                json!([{ "record_id": PLANNED, "revision": 1 }, { "record_id": PLANNED, "revision": 1 }])
            ),
            ["An approval names each record version once"]
        );

        let result = json!({ "authorship": authorship(json!({ "author_type": "athlete" }), json!([])),
            "calculation": "best-efforts", "method": "best_average_power", "parameters": [],
            "results": [{ "name": "best_5_min", "value": 280, "unit": "W" }] });
        assert_eq!(
            issues("CalculationResultData", result),
            ["A calculation result lists every record and revision it read"]
        );
    }

    #[test]
    fn a_coach_writes_approvals_thresholds_and_events_but_not_calculation_results() {
        let (directory, mut store) = demo_store("ath-new-types-coach-");
        create(&mut store, RecordType::IntensityReference, threshold(260.0, "2026-08-20"), coach_actor()).unwrap();
        let approval = json!({ "authorship": authorship(coach(), json!([])),
            "subjects": [{ "record_id": PLAN, "revision": 1 }, { "record_id": PLANNED, "revision": 1 }] });
        create(&mut store, RecordType::Approval, approval, coach_actor()).unwrap();
        let result = json!({ "authorship": authorship(coach(), json!([{ "record_id": WORKOUT, "revision": 1 }])),
            "calculation": "best-efforts", "method": "best_average_power", "parameters": [],
            "results": [{ "name": "best_5_min", "value": 280, "unit": "W" }] });
        let error = create(&mut store, RecordType::CalculationResult, result, coach_actor()).unwrap_err().to_string();
        assert!(error.contains("not calculation_result"), "{error}");
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn links_point_only_at_records_of_the_right_kind() {
        let (directory, mut store) = demo_store("ath-new-types-links-");
        let athlete = RecordActor::Athlete;
        let approve = |subject: &str| {
            json!({ "authorship": authorship(json!({ "author_type": "athlete" }), json!([])),
                    "subjects": [{ "record_id": subject, "revision": 1 }] })
        };
        let error =
            create(&mut store, RecordType::Approval, approve(WORKOUT), athlete.clone()).unwrap_err().to_string();
        assert!(error.contains("approval_subject must name an authored record other than an approval"), "{error}");
        let error =
            create(&mut store, RecordType::Approval, approve(APPROVAL), athlete.clone()).unwrap_err().to_string();
        assert!(error.contains("approval_subject must name an authored record"), "{error}");
        let mut missing = approve(PLANNED);
        missing["subjects"][0]["revision"] = json!(9);
        let error = create(&mut store, RecordType::Approval, missing, athlete.clone()).unwrap_err().to_string();
        assert!(error.contains("names revision 9"), "{error}");
        let event = json!({ "authorship": authorship(json!({ "author_type": "athlete" }), json!([])), "title": "Race",
            "completion_status": "completed", "start_date": "2026-08-10",
            "segments": [{ "label": "whole race", "sport": "functional_fitness", "machine": "none" }],
            "result_record_ids": [PLANNED] });
        let error = create(&mut store, RecordType::Event, event.clone(), athlete.clone()).unwrap_err().to_string();
        assert!(error.contains("event_result must name a workout_session or benchmark_result"), "{error}");
        let mut good = event;
        good["result_record_ids"] = json!([WORKOUT]);
        create(&mut store, RecordType::Event, good, athlete).unwrap();
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    /// Erasing a subject erases its approvals (D293), through record_links.
    #[test]
    fn erasing_an_approved_session_erases_its_approval() {
        let (directory, mut store) = demo_store("ath-new-types-erase-");
        let preview = preview_erasure(&store, PLANNED, 1).unwrap();
        let ids: Vec<&str> = preview.records.iter().map(|record| record.record_id.as_str()).collect();
        assert!(ids.contains(&APPROVAL), "{ids:?}");
        erase_record(&mut store, &preview, ErasureReasonCode::AthleteRequest, None).unwrap();
        assert!(store.get_record(APPROVAL).unwrap().is_none());
        let report = athleticstandard::store::check::check_database(&store).unwrap();
        assert!(report.valid, "{:?}", report.issues);
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_package_before_3_0_0_cannot_hold_a_3_0_0_record_type() {
        let (directory, store) = demo_store("ath-new-types-package-");
        let out = directory.join("package");
        export_package(&store, &out, &ExportOptions::default()).unwrap();
        let text = fs::read_to_string(out.join(PACKAGE_DOCUMENT)).unwrap();
        let current = json::parse(&text).unwrap();
        assert_eq!(registry::shape("AthleticStandardPackage").unwrap().issues(&current).len(), 0);
        let older = json::parse(&text.replacen(
            &format!("\"athleticstandard_version\": \"{}\"", athleticstandard::model::ATHLETIC_STANDARD_VERSION),
            "\"athleticstandard_version\": \"2.1.3\"",
            1,
        ))
        .unwrap();
        let messages: Vec<String> = registry::shape("AthleticStandardPackage")
            .unwrap()
            .issues(&older)
            .iter()
            .map(|issue| issue.message.clone())
            .collect();
        for record_type in ["intensity_reference", "event", "approval", "calculation_result"] {
            let message =
                format!("A {record_type} record needs Athletic Standard 3.0.0 or later; this package declares 2.1.3");
            assert!(messages.contains(&message), "{messages:?}");
        }
        drop(store);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_value_in_effect_is_the_latest_known_on_or_before_the_date() {
        let (directory, mut store) = demo_store("ath-new-types-in-effect-");
        // The demo has 250 W from 2026-08-11.
        let query = |date: &str, known_at: Option<&str>| InEffectQuery {
            quantity: IntensityQuantity::ThresholdPower,
            sport: Some(Sport::Cycling),
            machine: Some(Machine::StationaryBike),
            movement: None,
            on_date: date.to_string(),
            known_at: known_at.map(str::to_string),
        };
        let value = |store: &Store, date: &str, known_at: Option<&str>| {
            store.intensity_in_effect(&query(date, known_at)).unwrap().map(|found| found.data.value)
        };
        assert_eq!(value(&store, "2026-08-10", None), None, "before the first effective date");
        assert_eq!(value(&store, "2026-08-15", None), Some(250.0));
        let mut later = NewRecord::new(
            RecordData::decode(
                RecordType::IntensityReference,
                &json::parse(&threshold(265.0, "2026-09-01").to_string()).unwrap(),
            )
            .unwrap(),
            coach_actor(),
        );
        later.became_known_at = Some("2026-08-20T00:00:00.000Z".into());
        store.apply(Changes { creates: vec![later], ..Changes::default() }).unwrap();
        assert_eq!(value(&store, "2026-09-02", None), Some(265.0));
        assert_eq!(value(&store, "2026-08-31", None), Some(250.0));
        assert_eq!(value(&store, "2026-09-02", Some("2026-08-19T00:00:00.000Z")), Some(250.0), "not known yet");

        // A value for given conditions is used only when named.
        let mut hot = threshold(240.0, "2026-09-05");
        hot["environment"] = json!({ "temperature_c": 35 });
        create(&mut store, RecordType::IntensityReference, hot, coach_actor()).unwrap();
        assert_eq!(value(&store, "2026-09-06", None), Some(265.0));

        // An unknown machine never matches.
        let mut unknown = query("2026-09-06", None);
        unknown.machine = Some(Machine::Unknown);
        assert!(store.intensity_in_effect(&unknown).unwrap().is_none());

        // A tie is refused.
        create(&mut store, RecordType::IntensityReference, threshold(270.0, "2026-09-01"), coach_actor()).unwrap();
        let error = store.intensity_in_effect(&query("2026-09-02", None)).unwrap_err().to_string();
        assert!(error.contains("2 intensity references for threshold_power take effect on 2026-09-01"), "{error}");
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }
}

// ---- New fields on earlier record types (spec sections 4.4 to 4.11) ------

mod new_fields {
    use super::new_types::demo_store;
    use super::*;
    use athleticstandard::json;
    use athleticstandard::model::{registry, ErasureReasonCode, RecordActor, RecordData};
    use athleticstandard::package::{erase_record, preview_erasure};
    use athleticstandard::store::{Changes, Correction, ExtensionsUpdate, NewRecord};
    use serde_json::{json, Value};

    const PLANNED: &str = "01890f3e-e7d3-7cc0-88c8-000000000015";
    const THRESHOLD: &str = "01890f3e-e7d3-7cc0-88c8-000000000020";
    const EVENT: &str = "01890f3e-e7d3-7cc0-88c8-000000000021";
    const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";
    const GOAL: &str = "01890f3e-e7d3-7cc0-88c8-000000000018";
    const REPORT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000d";

    fn issues(shape: &str, data: Value) -> Vec<String> {
        let value = json::parse(&data.to_string()).unwrap();
        registry::shape(shape).unwrap().issues(&value).iter().map(|issue| issue.message.clone()).collect()
    }

    fn current(store: &Store, id: &str) -> (Value, u64) {
        let record = store.get_record(id).unwrap().unwrap();
        (serde_json::from_str(&record.data.to_json()).unwrap(), record.current_revision)
    }

    fn correct(store: &mut Store, id: &str, data: Value) -> athleticstandard::Result<()> {
        let record = store.get_record(id).unwrap().unwrap();
        let decoded = RecordData::decode(record.record_type(), &json::parse(&data.to_string()).unwrap())?;
        store.apply(Changes {
            corrections: vec![Correction {
                record_id: id.into(),
                expected_revision: record.current_revision,
                data: decoded,
                extensions: ExtensionsUpdate::Keep,
                changed_by: RecordActor::Athlete,
                became_known_at: None,
                became_known_at_basis: athleticstandard::model::BecameKnownAtBasis::LocalWrite,
                stale_style: athleticstandard::store::write::StaleStyle::Revision,
            }],
            ..Changes::default()
        })?;
        Ok(())
    }

    fn block(extra: Value) -> Value {
        let mut base = json!({ "block_type": "interval", "title": "Work" });
        for (key, value) in extra.as_object().unwrap() {
            base[key] = value.clone();
        }
        base
    }

    #[test]
    fn groups_and_targets_follow_their_rules() {
        let shape = "PlannedSessionBlock";
        let ok = |data: Value| assert_eq!(issues(shape, data.clone()), Vec::<String>::new(), "{data}");
        let child = json!({ "block_type": "movement", "title": "Burpees", "planned_reps": 10 });
        ok(block(json!({ "group_format": "emom", "round_interval_s": 60, "round_count": 10, "blocks": [child] })));
        ok(block(json!({ "group_format": "amrap", "time_cap_s": 720, "blocks": [child] })));
        ok(block(
            json!({ "group_format": "rounds", "round_count": 3, "reps_by_round": [21, 15, 9], "blocks": [child] }),
        ));
        ok(block(json!({ "group_format": "rounds", "round_count": 2,
            "blocks": [{ "block_type": "group", "title": "Pair", "group_format": "for_time", "blocks": [child] }] })));
        let first = |data: Value| issues(shape, data).first().cloned().unwrap_or_default();
        assert_eq!(
            first(block(json!({ "blocks": [child] }))),
            "A group of blocks says how it runs: rounds, amrap, emom, or for_time"
        );
        assert_eq!(
            first(block(json!({ "group_format": "amrap", "blocks": [child] }))),
            "An amrap group needs time_cap_s"
        );
        assert_eq!(
            first(block(json!({ "group_format": "emom", "blocks": [child] }))),
            "An emom group needs round_interval_s"
        );
        assert_eq!(
            first(block(json!({ "group_format": "rounds", "blocks": [child] }))),
            "A rounds group needs round_count"
        );
        assert_eq!(
            first(block(
                json!({ "group_format": "rounds", "round_count": 3, "reps_by_round": [21, 15], "blocks": [child] })
            )),
            "reps_by_round lists one number for each round"
        );
        // A third level of groups is refused by the shape itself.
        let deep =
            block(json!({ "group_format": "rounds", "round_count": 2, "blocks": [{ "block_type": "g", "title": "g",
            "group_format": "rounds", "round_count": 2, "blocks": [{ "block_type": "g", "title": "g",
            "group_format": "rounds", "round_count": 2, "blocks": [child] }] }] }));
        assert!(!issues(shape, deep).is_empty(), "groups nest at most two levels deep");

        let target = |target: Value| issues("PlannedTarget", target).first().cloned().unwrap_or_default();
        assert_eq!(
            target(
                json!({ "quantity": "power", "low": 88, "high": 94, "unit": "%", "relative_to": "threshold_power" })
            ),
            ""
        );
        assert_eq!(target(json!({ "quantity": "power", "low": 240, "high": 260, "unit": "W" })), "");
        assert_eq!(target(json!({ "quantity": "cadence", "low": 85, "high": 95, "unit": "rpm" })), "");
        assert_eq!(target(json!({ "quantity": "effort", "low": 7, "high": 8, "unit": "rpe_1_10" })), "");
        assert_eq!(
            target(json!({ "quantity": "power", "low": 88, "high": 94, "unit": "%" })),
            "A percent target names the intensity reference it is a percent of"
        );
        assert_eq!(
            target(
                json!({ "quantity": "power", "low": 88, "high": 94, "unit": "%", "relative_to": "maximum_heart_rate" })
            ),
            "A power target cannot be a percent of maximum_heart_rate"
        );
        assert_eq!(
            target(json!({ "quantity": "load", "low": 100, "high": 100, "unit": "kg" })),
            "A load target is a percent of one_rep_max; a fixed load is planned_weight_kg"
        );
        assert_eq!(
            target(json!({ "quantity": "work_capacity_used", "low": 50, "high": 60, "unit": "%",
                "relative_to": "work_capacity_above_threshold" })),
            "A work_capacity_used target names the method that works it out"
        );
        assert_eq!(
            target(json!({ "quantity": "power", "low": 300, "high": 250, "unit": "W" })),
            "A target's high cannot be below its low"
        );
    }

    #[test]
    fn a_threshold_target_needs_a_sport_and_pins_and_erases_with_its_threshold() {
        let (directory, mut store) = demo_store("ath-new-fields-targets-");
        let (mut session, _) = current(&store, PLANNED);
        session["blocks"] =
            json!([block(json!({ "targets": [{ "quantity": "power", "low": 90, "high": 95, "unit": "%",
            "relative_to": "threshold_power", "relative_to_record": { "record_id": THRESHOLD, "revision": 1 } }] }))]);
        let error = correct(&mut store, PLANNED, session.clone()).unwrap_err().to_string();
        assert!(error.contains("A target relative to a threshold needs a sport and machine"), "{error}");
        session["sport"] = json!("cycling");
        session["machine"] = json!("stationary_bike");
        correct(&mut store, PLANNED, session.clone()).unwrap();

        // A pinned target must name an intensity reference.
        let mut wrong = session.clone();
        wrong["blocks"][0]["targets"][0]["relative_to_record"] = json!({ "record_id": WORKOUT, "revision": 1 });
        let error = correct(&mut store, PLANNED, wrong).unwrap_err().to_string();
        assert!(error.contains("target_reference must name an intensity_reference"), "{error}");

        // Erasing the threshold erases the session that pins it, and the session's approval.
        let preview = preview_erasure(&store, THRESHOLD, 1).unwrap();
        let ids: Vec<&str> = preview.records.iter().map(|record| record.record_id.as_str()).collect();
        assert!(ids.contains(&PLANNED), "{ids:?}");
        erase_record(&mut store, &preview, ErasureReasonCode::AthleteRequest, None).unwrap();
        assert!(store.get_record(PLANNED).unwrap().is_none());
        assert!(athleticstandard::store::check::check_database(&store).unwrap().valid);
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn goals_and_plans_name_their_event() {
        let (directory, mut store) = demo_store("ath-new-fields-event-");
        let (mut goal, _) = current(&store, GOAL);
        goal["event_id"] = json!(EVENT);
        let messages = issues("GoalData", goal.clone());
        if goal.get("target_date").is_some() {
            assert_eq!(messages, ["A goal with an event takes its date from the event, so it has no target_date"]);
            goal.as_object_mut().unwrap().remove("target_date");
        }
        correct(&mut store, GOAL, goal.clone()).unwrap();
        let preview = preview_erasure(&store, EVENT, 1).unwrap();
        assert!(preview.records.iter().any(|record| record.record_id == GOAL), "erasing the event erases its goal");
        let mut not_event = goal;
        not_event["event_id"] = json!(WORKOUT);
        assert!(correct(&mut store, GOAL, not_event).is_err(), "event_id must name an event");
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn injury_and_illness_reports_keep_their_own_fields() {
        let report = |extra: Value| {
            let mut data = json!({ "report_type": "injury", "reported_at": "2026-08-12T08:00:00.000Z",
                "input_reported_at": { "timestamp_missing_reason": "not_applicable", "utc_offset_missing_reason": "not_applicable" },
                "reported_via": "text", "body_region": "knee", "note": "Sharp pain on the stairs." });
            for (key, value) in extra.as_object().unwrap() {
                data[key] = value.clone();
            }
            issues("AthleteReportData", data)
        };
        assert_eq!(
            report(
                json!({ "side": "left", "onset": "sudden", "onset_date": "2026-08-11", "problem_status": "new", "training_impact": "reduced" })
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            report(json!({ "report_type": "illness", "side": "left" })),
            ["side is used only on an injury report"]
        );
        assert_eq!(
            report(json!({ "report_type": "soreness", "onset": "gradual" })),
            ["onset is used only on an injury or illness report"]
        );

        let (directory, mut store) = demo_store("ath-new-fields-reports-");
        let new_report = |store: &mut Store, data: Value| {
            let decoded =
                RecordData::decode(RecordType::AthleteReport, &json::parse(&data.to_string()).unwrap()).unwrap();
            store
                .apply(Changes { creates: vec![NewRecord::new(decoded, RecordActor::Athlete)], ..Changes::default() })
                .map(|applied| applied.records[0].record_id.clone())
        };
        let base = json!({ "report_type": "injury", "reported_at": "2026-08-12T08:00:00.000Z",
            "input_reported_at": { "timestamp_missing_reason": "not_applicable", "utc_offset_missing_reason": "not_applicable" },
            "reported_via": "text", "side": "left", "problem_status": "new", "note": "Knee pain." });
        let first = new_report(&mut store, base.clone()).unwrap();
        let mut follow_up = base.clone();
        follow_up["problem_status"] = json!("ongoing");
        follow_up["first_report_id"] = json!(first);
        new_report(&mut store, follow_up.clone()).unwrap();
        let mut wrong = follow_up;
        wrong["first_report_id"] = json!(REPORT);
        let error = new_report(&mut store, wrong).unwrap_err().to_string();
        assert!(error.contains("first_report_id names a sleep_quality report"), "{error}");
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn workouts_profiles_and_benchmarks_take_their_new_fields() {
        let (directory, mut store) = demo_store("ath-new-fields-workout-");
        let (mut workout, _) = current(&store, WORKOUT);
        workout["sport"] = json!("functional_fitness");
        let error = correct(&mut store, WORKOUT, workout.clone()).unwrap_err().to_string();
        assert!(error.contains("machine is required wherever sport is present"), "{error}");
        workout["machine"] = json!("none");
        workout["field_basis"]["machine"] = json!("preference_default");
        workout["environment"] = json!({ "indoor": true, "temperature_c": 21 });
        workout["original_file"] = json!({ "sha256": "a".repeat(64), "format": "fit", "byte_count": 108250,
            "file_name": "ride.fit", "scope": "workout" });
        correct(&mut store, WORKOUT, workout.clone()).unwrap();
        let stored: (String, String) = {
            let connection = inspect(store.path());
            connection
                .query_row("SELECT sport, machine FROM workout_sessions WHERE record_id = ?1", [WORKOUT], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .unwrap()
        };
        assert_eq!(stored, ("functional_fitness".into(), "none".into()));
        let mut ride = workout.clone();
        ride["sport"] = json!("cycling");
        ride["source_reported_summaries"] = json!([
            { "summary_type": "average_cadence", "standard_value": 88, "standard_unit": "steps/min",
              "input_value": 88, "input_unit": "steps/min" }
        ]);
        let error = correct(&mut store, WORKOUT, ride).unwrap_err().to_string();
        assert!(error.contains("average_cadence for cycling is written in rpm"), "{error}");
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();

        let profile = |preferences: Value| issues("AthleteProfileData", json!({ "preferences": preferences }));
        assert_eq!(
            profile(json!({ "main_sports": ["rowing", "running"], "follow_up_questions": "ask_required_only",
                "machine_defaults": [{ "sport": "rowing", "machine": "rowing_machine" }], "communication": "Short answers." })),
            Vec::<String>::new()
        );
        assert_eq!(
            profile(
                json!({ "machine_defaults": [{ "sport": "rowing", "machine": "rowing_machine" }, { "sport": "rowing", "machine": "none" }] })
            ),
            ["machine_defaults names rowing twice"]
        );
        assert_eq!(profile(json!({})), ["preferences needs at least one preference"]);

        let definition = |score_type: &str, duration: Option<f64>| {
            let mut data = json!({ "authorship": { "author": { "author_type": "athlete" }, "authored_at": "2026-08-12T08:00:00.000Z",
                "evidence": [], "content_version": 1, "status": "active" }, "benchmark_key": "row-20-min",
                "benchmark_type": "custom", "score_type": score_type, "definition": "20 minute row for distance" });
            if let Some(duration) = duration {
                data["score_duration_s"] = json!(duration);
            }
            issues("BenchmarkDefinitionData", data)
        };
        assert_eq!(definition("distance", Some(1200.0)), Vec::<String>::new());
        assert_eq!(definition("power", None), ["A power benchmark says how long it lasts in score_duration_s"]);
        assert_eq!(definition("time", Some(60.0)), ["score_duration_s is used only with power, distance, and energy"]);
        assert_eq!(issues("Score", json!({ "power_w": 0 })).len(), 1, "a zero score is refused");
        assert_eq!(issues("Score", json!({ "energy_kcal": 42 })), Vec::<String>::new());
    }

    #[test]
    fn a_package_before_3_0_0_cannot_hold_a_3_0_0_field() {
        use athleticstandard::package::{export_package, ExportOptions, PACKAGE_DOCUMENT};
        let (directory, mut store) = demo_store("ath-new-fields-package-");
        let (mut workout, _) = current(&store, WORKOUT);
        workout["sport"] = json!("functional_fitness");
        workout["machine"] = json!("none");
        correct(&mut store, WORKOUT, workout).unwrap();
        let out = directory.join("package");
        export_package(&store, &out, &ExportOptions::default()).unwrap();
        let text = fs::read_to_string(out.join(PACKAGE_DOCUMENT)).unwrap();
        let older = json::parse(&text.replacen(
            &format!("\"athleticstandard_version\": \"{}\"", athleticstandard::model::ATHLETIC_STANDARD_VERSION),
            "\"athleticstandard_version\": \"2.1.3\"",
            1,
        ))
        .unwrap();
        let messages: Vec<String> = registry::shape("AthleticStandardPackage")
            .unwrap()
            .issues(&older)
            .iter()
            .map(|issue| issue.message.clone())
            .collect();
        assert!(
            messages.contains(&"sport needs Athletic Standard 3.0.0 or later; this package declares 2.1.3".into()),
            "{messages:?}"
        );
        assert!(
            messages.contains(&"machine needs Athletic Standard 3.0.0 or later; this package declares 2.1.3".into()),
            "{messages:?}"
        );
        store.close().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }
}
