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
