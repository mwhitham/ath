//! `ath-host migrate` (3.0.0 spec section 5, D258): a record an older host wrote
//! at SQL step 7 moves to step 8 with every row unchanged, in directory mode and on
//! a stand-in server. In remote mode a checked copy of the server database and the
//! complete package come first. The record is the invented 2.1.0 demo.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use athleticstandard::store::migrate::SQL_SCHEMA_VERSION;
use serde_json::json;
use support::*;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn fixture() -> PathBuf {
    repository().join("tests/fixtures/version-2-1-0")
}

/// The invented demo as a 2.1.3 program left it: the published steps after its
/// own, up to step 7, run on a copy at `path`.
fn demo_at_step_7(path: &Path) {
    std::fs::copy(fixture().join("athlete.ath.sqlite"), path).unwrap();
    let connection = rusqlite::Connection::open(path).unwrap();
    let from: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
    assert!(from >= 2);
    connection.execute_batch("PRAGMA journal_mode = DELETE; BEGIN IMMEDIATE; PRAGMA defer_foreign_keys = ON;").unwrap();
    for step in athleticstandard::store::migrate::MIGRATION_CHAIN {
        if step.version > from && step.version <= 7 {
            connection.execute_batch(step.sql).unwrap();
        }
    }
    connection.execute_batch("PRAGMA user_version = 7; COMMIT;").unwrap();
}

/// The columns of every table at step 7, except the version row, which step 8
/// changes on purpose.
type Columns = BTreeMap<String, Vec<String>>;

fn columns(path: &Path) -> Columns {
    let connection = rusqlite::Connection::open(path).unwrap();
    let tables: Vec<String> = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    tables
        .into_iter()
        .filter(|table| table != "database_metadata")
        .map(|table| {
            let names: Vec<String> = connection
                .prepare(&format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid"))
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            (table, names)
        })
        .collect()
}

/// Every row of the given tables and columns, each table's rows sorted.
fn every_row(path: &Path, columns: &Columns) -> BTreeMap<String, Vec<String>> {
    let connection = rusqlite::Connection::open(path).unwrap();
    columns
        .iter()
        .map(|(table, names)| {
            let list = names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ");
            let mut statement = connection.prepare(&format!("SELECT {list} FROM \"{table}\"")).unwrap();
            let mut rows: Vec<String> = statement
                .query_map([], |row| {
                    Ok((0..names.len())
                        .map(|index| format!("{:?}", row.get_ref(index).unwrap()))
                        .collect::<Vec<_>>()
                        .join("|"))
                })
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            rows.sort();
            (table.clone(), rows)
        })
        .collect()
}

/// The new tables of step 8 exist and are empty.
fn step_8_tables_are_empty(path: &Path, before: &Columns) {
    let after = columns(path);
    assert!(after.contains_key("record_types") && after.contains_key("device_recordings"));
    for table in after.keys().filter(|table| !before.contains_key(*table) && table.as_str() != "record_types") {
        let connection = rusqlite::Connection::open(path).unwrap();
        let count: i64 =
            connection.query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |row| row.get(0)).unwrap();
        assert_eq!(count, 0, "{table}");
    }
}

fn step_of(path: &Path) -> i64 {
    let connection = rusqlite::Connection::open(path).unwrap();
    connection.query_row("SELECT sql_schema_version FROM database_metadata", [], |row| row.get(0)).unwrap()
}

fn record_count(host: &Host, owner: &str, id: &str) -> usize {
    let listed = call("GET", &format!("{}/v1/athletes/{id}/records?limit=1000", host.url), owner, None, None);
    assert_eq!(listed.status, 200, "{}", listed.json);
    listed.json["records"].as_array().unwrap().len()
}

/// The demo's current records that are not deleted.
fn demo_record_count() -> usize {
    let connection = rusqlite::Connection::open(fixture().join("athlete.ath.sqlite")).unwrap();
    let count: i64 =
        connection.query_row("SELECT count(*) FROM records WHERE is_deleted = 0", [], |row| row.get(0)).unwrap();
    count as usize
}

fn create_athlete(host: &Host, owner: &str) -> String {
    let reply = call("POST", &format!("{}/v1/athletes", host.url), owner, Some(json!({})), None);
    assert_eq!(reply.status, 201, "{}", reply.json);
    reply.json["athlete_id"].as_str().unwrap().to_string()
}

#[test]
fn directory_mode_moves_an_older_record_to_this_step() {
    let jwks = key_server();
    let data = temporary("ath-host-migrate-dir-");
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host(config(&data, Mode::Directory, &jwks)), &owner);

    // The record an older host left: the demo at step 7, with its attachment files.
    let folder = data.join("athletes").join(&id);
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let database = folder.join("athlete.ath.sqlite");
    demo_at_step_7(&database);
    copy_folder(&fixture().join("attachments"), &folder.join("attachments"));
    let step_7 = columns(&database);
    let before = every_row(&database, &step_7);

    let backup = temporary("ath-host-migrate-dir-backup-");
    let state = runtime().block_on(ath_host::state(config(&data, Mode::Directory, &jwks))).unwrap();
    let done = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap();
    assert_eq!((done.from_step, done.to_step), (7, SQL_SCHEMA_VERSION));
    let copy = done.restore_copy.unwrap();
    assert_eq!(step_of(&copy), 7);
    assert_eq!(every_row(&copy, &step_7), before);
    assert_eq!(step_of(&database), SQL_SCHEMA_VERSION as i64);
    assert_eq!(every_row(&database, &step_7), before);
    step_8_tables_are_empty(&database, &step_7);

    // A second run changes nothing, and a host serves the record.
    let again = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap();
    assert_eq!(again.restore_copy, None);
    let served = host(config(&data, Mode::Directory, &jwks));
    assert_eq!(record_count(&served, &owner, &id), demo_record_count());
}

#[test]
fn remote_mode_copies_exports_and_then_moves_an_older_record() {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let server = temporary("ath-host-migrate-server-");
    let remote =
        |prefix: &str| config(&temporary(prefix), Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks);
    let owner = token("athlete-1", ATHLETE_APP);
    // The record is listed in the directory, and its server database is the one
    // an older host left. No host has opened that file, so it can be written
    // on every system, Windows included.
    let id = runtime().block_on(async {
        let state = ath_host::state(remote("ath-host-migrate-first-")).await.unwrap();
        let principal = state.directory.principal(ISSUER, "athlete-1", None).await.unwrap();
        state.directory.create_athlete(&principal.principal_id, None).await.unwrap().resource_id
    });
    let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
    demo_at_step_7(&database);
    for entry in std::fs::read_dir(fixture().join("attachments")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let key = ath_host::objects::ObjectStore::key(&id, &name);
        bucket.objects.lock().unwrap().insert(key, std::fs::read(entry.path()).unwrap());
    }
    let step_7 = columns(&database);
    let before = every_row(&database, &step_7);

    // A host that meets the older database refuses to serve it.
    let early = host(remote("ath-host-migrate-early-"));
    assert_eq!(call("GET", &format!("{}/v1/athletes/{id}/records", early.url), &owner, None, None).status, 500);

    let backup = temporary("ath-host-migrate-backup-");
    let state = runtime().block_on(ath_host::state(remote("ath-host-migrate-run-"))).unwrap();

    // Without a complete export, the server is not changed.
    let (key, file) = {
        let mut objects = bucket.objects.lock().unwrap();
        let key = objects.keys().next().unwrap().clone();
        let file = objects.remove(&key).unwrap();
        (key, file)
    };
    let refused = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap_err();
    assert!(refused.contains("nothing was changed"), "{refused}");
    assert_eq!(step_of(&database), 7);
    assert_eq!(every_row(&database, &step_7), before);
    bucket.objects.lock().unwrap().insert(key, file);

    let done = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap();
    assert_eq!((done.from_step, done.to_step), (7, SQL_SCHEMA_VERSION));

    // The restore copy is the server database before the change, row for row.
    let copy = done.restore_copy.unwrap();
    assert_eq!(step_of(&copy), 7);
    assert_eq!(every_row(&copy, &step_7), before);
    // The package is complete: it restores with every record and attachment.
    let zip = std::fs::read(done.package.unwrap()).unwrap();
    let (restored, store) = open_on_another_device(&zip);
    assert_eq!(store.list_records(&Default::default()).unwrap().len(), demo_record_count());
    let attachments = std::fs::read_dir(restored.parent().unwrap().join("attachments")).unwrap().count();
    assert_eq!(attachments, std::fs::read_dir(fixture().join("attachments")).unwrap().count());
    // The server is at step 8 with every row unchanged.
    assert_eq!(step_of(&database), SQL_SCHEMA_VERSION as i64);
    assert_eq!(every_row(&database, &step_7), before);
    step_8_tables_are_empty(&database, &step_7);

    let again = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap();
    assert_eq!(again.restore_copy, None);
    let served = host(remote("ath-host-migrate-served-"));
    assert_eq!(record_count(&served, &owner, &id), demo_record_count());
    assert_eq!(call("GET", &format!("{}/v1/athletes/{id}/export", served.url), &owner, None, None).status, 200);
}

/// A record whose server database is at an older SQL step can still be
/// deleted. The deletion reads the names of its photos with a plain query and
/// builds no working copy, which would refuse the older step. So `ath-host
/// migrate --athlete`, which refuses a copy whose deletion is open, is not
/// needed to finish it (D401, D410).
#[test]
fn remote_mode_deletes_a_record_at_an_older_step() {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let server = temporary("ath-host-delete-older-server-");
    let data = temporary("ath-host-delete-older-");
    let state = runtime()
        .block_on(ath_host::state(config(&data, Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks)))
        .unwrap();
    let (id, principal_id) = runtime().block_on(async {
        let principal = state.directory.principal(ISSUER, "athlete-1", None).await.unwrap();
        let id = state.directory.create_athlete(&principal.principal_id, None).await.unwrap().resource_id;
        (id, principal.principal_id)
    });
    let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
    demo_at_step_7(&database);
    let mut photos = 0;
    for entry in std::fs::read_dir(fixture().join("attachments")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let key = ath_host::objects::ObjectStore::key(&id, &name);
        bucket.objects.lock().unwrap().insert(key, std::fs::read(entry.path()).unwrap());
        photos += 1;
    }
    assert!(photos > 0, "the demo has photos");

    let target =
        ath_host::directory::DeletionTarget { athlete_id: Some(id.clone()), database_id: None, shared_rows: false };
    runtime().block_on(state.directory.request_deletions(&principal_id, &[target], false)).unwrap();
    let (finished, left) = runtime().block_on(ath_host::connector::account::finish_deletions(&state));
    assert_eq!((finished, left), (1, Vec::<String>::new()));
    assert!(!runtime().block_on(state.directory.deleting(&id)).unwrap(), "the deletion is finished");
    let prefix = ath_host::objects::ObjectStore::key(&id, "");
    assert!(
        !bucket.objects.lock().unwrap().keys().any(|key| key.starts_with(&prefix)),
        "every photo of the record is gone from the bucket"
    );
    assert!(!database.exists(), "the server database is gone");
}

/// Every step-7 row of a server database, in the same form as [`every_row`].
fn server_rows(server: &ath_host::db::Db, columns: &Columns) -> BTreeMap<String, Vec<String>> {
    columns
        .iter()
        .map(|(table, names)| {
            let list = names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ");
            let rows =
                runtime().block_on(server.query(&format!("SELECT {list} FROM \"{table}\""), Vec::new())).unwrap();
            let mut rows: Vec<String> = rows
                .into_iter()
                .map(|row| {
                    row.iter()
                        .map(|value| match value {
                            athleticstandard::store::replica::SqlValue::Null => "Null".to_string(),
                            athleticstandard::store::replica::SqlValue::Integer(value) => format!("Integer({value})"),
                            athleticstandard::store::replica::SqlValue::Real(value) => format!("Real({value:?})"),
                            athleticstandard::store::replica::SqlValue::Text(value) => {
                                format!("Text({:?})", value.as_bytes())
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("|")
                })
                .collect();
            rows.sort();
            (table.clone(), rows)
        })
        .collect()
}

/// Fill an empty server database from a local file: its tables, its rows, and
/// then its indexes, views, and triggers, with foreign keys off.
fn load_onto_server(server: &ath_host::db::Db, file: &Path) {
    let connection = rusqlite::Connection::open(file).unwrap();
    let objects: Vec<(String, String, Option<String>)> = connection
        .prepare(
            "SELECT type, name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'
             ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'index' THEN 1 WHEN 'view' THEN 2 ELSE 3 END, rowid",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    runtime().block_on(async {
        let mut transaction = server.rebuild_transaction().await.unwrap();
        for (kind, _, sql) in &objects {
            if kind == "table" {
                transaction.execute(sql.as_deref().unwrap(), Vec::new()).await.unwrap();
            }
        }
        for (kind, name, _) in &objects {
            if kind != "table" {
                continue;
            }
            let mut statement = connection.prepare(&format!("SELECT * FROM \"{name}\"")).unwrap();
            let width = statement.column_count();
            let rows: Vec<Vec<athleticstandard::store::replica::SqlValue>> = statement
                .query_map([], |row| {
                    (0..width)
                        .map(|index| {
                            Ok(match row.get_ref(index)? {
                                rusqlite::types::ValueRef::Null => athleticstandard::store::replica::SqlValue::Null,
                                rusqlite::types::ValueRef::Integer(value) => {
                                    athleticstandard::store::replica::SqlValue::Integer(value)
                                }
                                rusqlite::types::ValueRef::Real(value) => {
                                    athleticstandard::store::replica::SqlValue::Real(value)
                                }
                                rusqlite::types::ValueRef::Text(bytes) => {
                                    athleticstandard::store::replica::SqlValue::Text(
                                        String::from_utf8_lossy(bytes).into_owned(),
                                    )
                                }
                                rusqlite::types::ValueRef::Blob(_) => panic!("binary value in {name}"),
                            })
                        })
                        .collect()
                })
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            let marks = vec!["?"; width].join(", ");
            for row in rows {
                transaction.execute(&format!("INSERT INTO \"{name}\" VALUES ({marks})"), row).await.unwrap();
            }
        }
        for (kind, _, sql) in &objects {
            if kind != "table" {
                if let Some(sql) = sql {
                    transaction.execute(sql, Vec::new()).await.unwrap();
                }
            }
        }
        transaction.commit().await.unwrap();
    });
}

/// `ath-host migrate` against a real libSQL server, with the variables the
/// qualification suite reads (`host_api.rs`). Run with
/// `cargo test -p athleticstandard-host --test migrate -- --ignored --nocapture`.
#[test]
#[ignore = "needs a libSQL server; see the qualification suite in host_api.rs"]
fn remote_mode_moves_an_older_record_on_a_libsql_server() {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let remote = |prefix: &str| config(&temporary(prefix), Mode::Libsql { bucket: &bucket_url }, &jwks);
    let owner = token("migrate-on-server", ATHLETE_APP);
    let id = create_athlete(&host(remote("ath-host-migrate-libsql-first-")), &owner);

    let step_7_file = temporary("ath-host-migrate-libsql-file-").join("athlete.ath.sqlite");
    demo_at_step_7(&step_7_file);
    let step_7 = columns(&step_7_file);
    let before = every_row(&step_7_file, &step_7);
    let url = std::env::var("ATH_QUALIFY_LIBSQL_URL_TEMPLATE").unwrap().replace("{database}", &id.replace('_', "-"));
    let token_value = std::env::var("ATH_QUALIFY_LIBSQL_TOKEN").unwrap();
    // The server database an older host left: the host's new database is
    // removed through the server's admin address and made again, empty.
    let admin = std::env::var("ATH_QUALIFY_PROVISION").unwrap();
    let admin = admin.strip_prefix("sqld-admin:").expect("a sqld-admin provisioner");
    let namespace = id.replace('_', "-");
    ureq::delete(&format!("{admin}/v1/namespaces/{namespace}")).call().unwrap();
    ureq::post(&format!("{admin}/v1/namespaces/{namespace}/create")).send_json(json!({})).unwrap();
    let server = runtime().block_on(ath_host::db::Db::open_remote(&url, &token_value)).unwrap();
    load_onto_server(&server, &step_7_file);
    assert_eq!(server_rows(&server, &step_7), before);
    for entry in std::fs::read_dir(fixture().join("attachments")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        bucket
            .objects
            .lock()
            .unwrap()
            .insert(ath_host::objects::ObjectStore::key(&id, &name), std::fs::read(entry.path()).unwrap());
    }

    let backup = temporary("ath-host-migrate-libsql-backup-");
    let state = runtime().block_on(ath_host::state(remote("ath-host-migrate-libsql-run-"))).unwrap();
    let started = std::time::Instant::now();
    let done = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap();
    println!("migrated on the server in {:?}", started.elapsed());
    assert_eq!((done.from_step, done.to_step), (7, SQL_SCHEMA_VERSION));
    assert_eq!(every_row(&done.restore_copy.unwrap(), &step_7), before);
    assert_eq!(server_rows(&server, &step_7), before);
    let step =
        runtime().block_on(server.query("SELECT sql_schema_version FROM database_metadata", Vec::new())).unwrap();
    assert_eq!(ath_host::db::first_integer(&step), Some(SQL_SCHEMA_VERSION as i64));
    let served = host(remote("ath-host-migrate-libsql-served-"));
    assert_eq!(record_count(&served, &owner, &id), demo_record_count());
}

/// A server database at step 9 that holds a workout with a stored route moves to
/// step 10, and the route moves into a position recording on the server through an
/// ordinary replicated write (D350). Every value is invented.
#[test]
fn remote_mode_moves_stored_routes_into_recordings() {
    use athleticstandard::model::{RecordActor, RecordData, RecordType};
    use athleticstandard::store::{Changes, CreateOptions, NewRecord, OpenOptions, Store};

    let jwks = key_server();
    let (bucket_url, _bucket) = bucket_server();
    let server = temporary("ath-host-routes-server-");
    let remote =
        |prefix: &str| config(&temporary(prefix), Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks);
    let owner = token("athlete-1", ATHLETE_APP);
    let id = runtime().block_on(async {
        let state = ath_host::state(remote("ath-host-routes-first-")).await.unwrap();
        let principal = state.directory.principal(ISSUER, "athlete-1", None).await.unwrap();
        state.directory.create_athlete(&principal.principal_id, None).await.unwrap().resource_id
    });
    // The database as 3.1.0 left it: step 9, with a route inside a workout.
    let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
    drop(Store::create(&database, CreateOptions::default()).unwrap());
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch(
            "DROP TABLE nutrition_targets;
             DELETE FROM record_types WHERE record_type = 'nutrition_target';
             UPDATE database_metadata SET sql_schema_version = 9, athleticstandard_version = '3.1.0';
             PRAGMA user_version = 9;",
        )
        .unwrap();
    let decode = |record_type: RecordType, value: serde_json::Value| {
        RecordData::decode(record_type, &athleticstandard::json::parse(&value.to_string()).unwrap()).unwrap()
    };
    let source_id = "01890f3e-e7d3-7cc0-88c8-b00000000001";
    let workout_id = "01890f3e-e7d3-7cc0-88c8-b00000000002";
    let missing = serde_json::json!({ "timestamp_missing_reason": "not_exposed_by_route", "utc_offset_missing_reason": "not_exposed_by_route" });
    {
        let mut store = Store::open(&database, OpenOptions { read_only: false, allow_outdated_schema: true }).unwrap();
        let source = decode(
            RecordType::Source,
            serde_json::json!({ "source_type": "export_file", "data_writer": "Invented Watch", "data_route": "garmin_account" }),
        );
        let workout = decode(
            RecordType::WorkoutSession,
            serde_json::json!({
                "source_id": source_id, "received_at": "2026-11-03T16:00:00.000Z", "received_at_basis": "import_time",
                "start_at": "2026-11-03T15:00:00.000Z", "end_at": "2026-11-03T15:30:00.000Z",
                "input_start_timestamp": missing, "input_end_timestamp": missing, "source_reported_summaries": [],
                "route": [
                    { "recorded_at": "2026-11-03T15:00:00.000Z", "latitude_deg": 40.0, "longitude_deg": -105.0 },
                    { "recorded_at": "2026-11-03T15:00:05.000Z", "latitude_deg": 40.0005, "longitude_deg": -105.0 }
                ] }),
        );
        store
            .apply(Changes {
                creates: vec![
                    NewRecord { record_id: Some(source_id.into()), ..NewRecord::new(source, RecordActor::Athlete) },
                    NewRecord { record_id: Some(workout_id.into()), ..NewRecord::new(workout, RecordActor::Athlete) },
                ],
                ..Changes::default()
            })
            .unwrap();
    }
    let route_in = |path: &std::path::Path| -> bool {
        rusqlite::Connection::open(path)
            .unwrap()
            .query_row(
                "SELECT json_type(record_revisions.record_json, '$.route') IS NOT NULL FROM records
                 JOIN record_revisions ON record_revisions.record_id = records.record_id
                  AND record_revisions.revision = records.current_revision
                 WHERE records.record_id = ?1",
                [workout_id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert!(route_in(&database), "3.1.0 kept the route inside the workout");

    let backup = temporary("ath-host-routes-backup-");
    let state = runtime().block_on(ath_host::state(remote("ath-host-routes-run-"))).unwrap();
    let done = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap();
    assert_eq!((done.from_step, done.to_step, done.routes_moved), (9, SQL_SCHEMA_VERSION, 1));
    assert_eq!(step_of(&database), SQL_SCHEMA_VERSION as i64);
    assert!(!route_in(&database), "the workout's current revision has no route");
    let positions: Vec<(String, String)> = rusqlite::Connection::open(&database)
        .unwrap()
        .prepare(
            "SELECT json_extract(record_revisions.record_json, '$.quantity'),
                    json_extract(record_revisions.record_json, '$.workout_session_id') FROM records
             JOIN record_revisions ON record_revisions.record_id = records.record_id
              AND record_revisions.revision = records.current_revision
             WHERE records.record_type = 'device_recording'",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(positions, vec![("position".to_string(), workout_id.to_string())]);
    // The host serves the moved record, and a second run changes nothing.
    let served = host(remote("ath-host-routes-served-"));
    assert_eq!(call("GET", &format!("{}/v1/athletes/{id}/export", served.url), &owner, None, None).status, 200);
    let again = runtime().block_on(state.storage.migrate(&id, &backup)).unwrap();
    assert_eq!((again.restore_copy, again.routes_moved), (None, 0));
}
