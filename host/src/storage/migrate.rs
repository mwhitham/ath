//! `ath-host migrate`: bring each athlete's database to this version's SQL step.
//!
//! **Directory mode.** Each record is an ordinary database file. The library's
//! migration runs on it with its verified backup, as `ath migrate` does (D124).
//!
//! **Remote mode** (D258). The host never writes `user_version` on a server, and it
//! cannot make a verified SQLite backup there. Before it changes a server database
//! it:
//!
//! 1. copies every table of the server database into a local file and checks the
//!    copy row for row against the server. The copy is the restore point;
//! 2. migrates a second local copy with the library, checks it with the database
//!    check, and exports the complete package from it with every attachment file;
//! 3. runs the missing steps on the server in one transaction, with foreign keys
//!    off, and commits only when `PRAGMA foreign_key_check` finds nothing and the
//!    database revision has not moved since the copy;
//! 4. compares every row of the server with the migrated local copy;
//! 5. moves routes stored inside workouts into recordings (D349) as one ordinary
//!    write, which reaches the server the way every remote write does (D268).
//!
//! The trial copy runs the SQL files alone, as the server does, so steps 2 to 4
//! compare like with like. The package from step 2 keeps routes inside their
//! workouts, where they stay valid 3.2.0 data; importing it moves them.
//!
//! If any of these fails, the server is left as it was, or as the migrated copy
//! describes. The host must not be serving while this runs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use athleticstandard::store::migrate::{MIGRATION_CHAIN, SQL_SCHEMA_VERSION};
use athleticstandard::store::{OpenOptions, Store};

use super::{blocking, Mode, ObjectStore, Remote, Storage};
use crate::db::{first_integer, split_statements, text, Db, Row};

/// What `ath-host migrate` did for one athlete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    pub athlete_id: String,
    pub from_step: u32,
    pub to_step: u32,
    /// The verified backup (directory mode) or the checked copy of the server
    /// database (remote mode), before any change. None when nothing changed.
    pub restore_copy: Option<PathBuf>,
    /// The complete package exported from the migrated copy (remote mode).
    pub package: Option<PathBuf>,
    /// Workouts whose stored route moved into recordings (D349).
    pub routes_moved: usize,
}

/// Tables a server keeps for itself. They are not part of the record.
fn server_table(name: &str) -> bool {
    name.starts_with("sqlite_") || name.starts_with("libsql_") || name.starts_with('_')
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Every row of every table, keyed by table, each table's rows in a stable order.
type AllRows = BTreeMap<String, Vec<String>>;

fn sorted(rows: Vec<Row>) -> Vec<String> {
    let mut rows: Vec<String> = rows.into_iter().map(|row| format!("{row:?}")).collect();
    rows.sort_unstable();
    rows
}

async fn server_rows(server: &Db) -> Result<AllRows, String> {
    let tables = server
        .query("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name", Vec::new())
        .await
        .map_err(|error| error.to_string())?;
    let mut all = AllRows::new();
    for name in tables.iter().filter_map(|row| row.first().and_then(text)) {
        if server_table(name) {
            continue;
        }
        let rows = server
            .query(&format!("SELECT * FROM {}", quoted(name)), Vec::new())
            .await
            .map_err(|error| format!("reading {name} from the server: {error}"))?;
        all.insert(name.to_string(), sorted(rows));
    }
    Ok(all)
}

async fn local_rows(path: &Path) -> Result<AllRows, String> {
    // Opened directly, so the file's journal mode stays as it is.
    let connection = rusqlite::Connection::open(path).map_err(|error| error.to_string())?;
    server_rows(&Db::Local(std::sync::Arc::new(tokio::sync::Mutex::new(connection)))).await
}

/// Copy a server database into a new local file: tables first, then every row
/// with foreign keys off, then indexes, views, and triggers, so no trigger runs
/// on the copied rows.
async fn copy_server(server: &Db, path: &Path, step: u32) -> Result<(), String> {
    let schema = server
        .query(
            "SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL
             ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'index' THEN 1 WHEN 'view' THEN 2 ELSE 3 END, rowid",
            Vec::new(),
        )
        .await
        .map_err(|error| error.to_string())?;
    let mut copied = Vec::new();
    for row in &schema {
        let (Some(kind), Some(name), Some(sql)) =
            (row.first().and_then(text), row.get(1).and_then(text), row.get(2).and_then(text))
        else {
            continue;
        };
        if !server_table(name) {
            copied.push((kind.to_string(), name.to_string(), sql.to_string()));
        }
    }
    let mut tables = Vec::new();
    for (kind, name, _) in &copied {
        if kind == "table" {
            let rows = server
                .query(&format!("SELECT * FROM {}", quoted(name)), Vec::new())
                .await
                .map_err(|error| format!("reading {name} from the server: {error}"))?;
            tables.push((name.clone(), rows));
        }
    }
    let path = path.to_path_buf();
    blocking(move || -> athleticstandard::Result<()> {
        let mut connection = rusqlite::Connection::open(&path)?;
        connection.execute_batch("PRAGMA foreign_keys = OFF; PRAGMA journal_mode = DELETE;")?;
        let transaction = connection.transaction()?;
        for (kind, _, sql) in &copied {
            if kind == "table" {
                transaction.execute_batch(sql)?;
            }
        }
        for (name, rows) in &tables {
            let Some(width) = rows.first().map(Vec::len) else { continue };
            let marks = vec!["?"; width].join(", ");
            let mut insert = transaction.prepare(&format!("INSERT INTO {} VALUES ({marks})", quoted(name)))?;
            for row in rows {
                insert.execute(rusqlite::params_from_iter(row.iter()))?;
            }
        }
        for (kind, _, sql) in &copied {
            if kind != "table" {
                transaction.execute_batch(sql)?;
            }
        }
        // The metadata table is authoritative (D93); the local header follows it.
        transaction.pragma_update(None, "user_version", step)?;
        transaction.pragma_update(None, "application_id", athleticstandard::store::SQLITE_APPLICATION_ID)?;
        transaction.commit()?;
        athleticstandard::files::set_owner_only(&path)?;
        Ok(())
    })
    .await
    .map_err(|error| format!("copying the server database: {error}"))
}

fn integer_of(rows: &[Row]) -> Option<u64> {
    first_integer(rows).map(|value| value as u64)
}

async fn server_step_and_revision(server: &Db) -> Result<(u32, u64), String> {
    let step = server
        .query("SELECT sql_schema_version FROM database_metadata WHERE singleton_id = 1", Vec::new())
        .await
        .map_err(|error| error.to_string())?;
    let revision = server
        .query("SELECT current_revision FROM database_state WHERE singleton_id = 1", Vec::new())
        .await
        .map_err(|error| error.to_string())?;
    match (integer_of(&step), integer_of(&revision)) {
        (Some(step), Some(revision)) => Ok((step as u32, revision)),
        _ => Err("the server database has no Athletic Standard metadata".into()),
    }
}

impl Storage {
    /// Bring one athlete's database to this version's SQL step, keeping what
    /// [`Migrated`] names in `backup/<athlete>/`. A database already at this step
    /// is left alone.
    pub async fn migrate(&self, resource_id: &str, backup: &Path) -> Result<Migrated, String> {
        super::checked(resource_id).map_err(|error| error.message)?;
        let folder = backup.join(resource_id);
        match &self.mode {
            Mode::Directory => self.migrate_file(resource_id, &folder).await,
            Mode::Remote(remote) => self.migrate_server(remote, resource_id, &folder).await,
        }
    }

    async fn migrate_file(&self, resource_id: &str, folder: &Path) -> Result<Migrated, String> {
        let path = self.database(resource_id);
        let folder = folder.to_path_buf();
        let athlete_id = resource_id.to_string();
        blocking(move || -> athleticstandard::Result<Migrated> {
            let mut store = Store::open(&path, OpenOptions { read_only: false, allow_outdated_schema: true })?;
            let from_step = store.metadata().sql_schema_version;
            if from_step >= SQL_SCHEMA_VERSION {
                return Ok(Migrated {
                    athlete_id,
                    from_step,
                    to_step: from_step,
                    restore_copy: None,
                    package: None,
                    routes_moved: 0,
                });
            }
            std::fs::create_dir_all(&folder)?;
            let backup_path = folder.join(format!("athlete-step-{from_step}.ath.sqlite"));
            let options = athleticstandard::store::migrate::MigrationOptions {
                backup_path: Some(backup_path.clone()),
                now_millis: None,
            };
            // Step 10 moves every current workout's stored route (D349).
            let mut routes_moved = 0;
            store.each_current_record(Some(athleticstandard::model::RecordType::WorkoutSession), false, |record| {
                if let athleticstandard::model::RecordData::WorkoutSession(workout) = &record.data {
                    routes_moved += usize::from(workout.route.is_some());
                }
                Ok(())
            })?;
            athleticstandard::store::migrate::execute_confirmed_migration(&mut store, &options)?;
            Ok(Migrated {
                athlete_id,
                from_step,
                to_step: store.metadata().sql_schema_version,
                restore_copy: Some(backup_path),
                package: None,
                routes_moved,
            })
        })
        .await
        .map_err(|error| error.to_string())
    }

    async fn migrate_server(&self, remote: &Remote, resource_id: &str, folder: &Path) -> Result<Migrated, String> {
        let server = remote.server(resource_id).await.map_err(|error| error.message)?;
        let (from_step, revision) = server_step_and_revision(&server).await?;
        let unchanged = Migrated {
            athlete_id: resource_id.into(),
            from_step,
            to_step: from_step,
            restore_copy: None,
            package: None,
            routes_moved: 0,
        };
        if from_step >= SQL_SCHEMA_VERSION {
            return Ok(unchanged);
        }
        let steps: Vec<_> = MIGRATION_CHAIN
            .iter()
            .filter(|step| step.version > from_step && step.version <= SQL_SCHEMA_VERSION)
            .collect();
        // Step 2 needs the library's repair, which runs only on a local file. A server
        // database starts at step 7, so this never happens in practice.
        if from_step < 7 {
            return Err(format!(
                "the server database is at SQL step {from_step}; ath-host migrates from step 7. Export it and restore the package instead"
            ));
        }
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        crate::owner_only(folder, 0o700)?;

        // 1. The restore point: a checked copy of every table.
        let restore = folder.join(format!("server-step-{from_step}.ath.sqlite"));
        let _ = std::fs::remove_file(&restore);
        copy_server(&server, &restore, from_step).await?;
        let before = server_rows(&server).await?;
        if local_rows(&restore).await? != before {
            return Err("the copy of the server database does not match the server; nothing was changed".into());
        }

        // 2. A trial on a second copy, checked, and the complete package from it.
        let trial_folder = folder.join("migrated");
        let _ = std::fs::remove_dir_all(&trial_folder);
        std::fs::create_dir_all(&trial_folder).map_err(|error| error.to_string())?;
        let trial = trial_folder.join("athlete.ath.sqlite");
        std::fs::copy(&restore, &trial).map_err(|error| error.to_string())?;
        let names = {
            let trial = trial.clone();
            blocking(move || -> athleticstandard::Result<Vec<String>> {
                let mut store = Store::open(&trial, OpenOptions { read_only: false, allow_outdated_schema: true })?;
                // The SQL files alone, as the server runs them; routes move in step 5.
                athleticstandard::store::migrate::apply_pending_sql_only(&mut store)?;
                // Every attachment record, deleted ones too. A revision's JSON is its data.
                let connection = rusqlite::Connection::open(&trial)?;
                let mut statement = connection.prepare(
                    "SELECT records.record_id, record_revisions.record_json FROM records
                     JOIN record_revisions ON record_revisions.record_id = records.record_id
                      AND record_revisions.revision = records.current_revision
                     WHERE records.record_type = 'attachment' ORDER BY records.record_id",
                )?;
                let rows = statement
                    .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                drop(store);
                rows.into_iter()
                    .map(|(record_id, record_json)| {
                        let data = athleticstandard::json::parse(&record_json)?;
                        match athleticstandard::model::RecordData::decode(
                            athleticstandard::model::RecordType::Attachment,
                            &data,
                        )? {
                            athleticstandard::model::RecordData::Attachment(data) => {
                                Ok(athleticstandard::files::attachments::stored_attachment_name(&record_id, &data))
                            }
                            _ => Err(athleticstandard::Error::other("an attachment record holds other data")),
                        }
                    })
                    .collect()
            })
            .await
            .map_err(|error| format!("the trial migration failed, so the server was not changed: {error}"))?
        };
        let attachments = trial_folder.join("attachments");
        for name in names {
            let bytes = remote
                .objects
                .get(&ObjectStore::key(resource_id, &name))
                .await
                .map_err(|error| error.message)?
                .ok_or_else(|| format!("the bucket has no file for attachment {name}; nothing was changed"))?;
            std::fs::create_dir_all(&attachments).map_err(|error| error.to_string())?;
            std::fs::write(attachments.join(&name), bytes).map_err(|error| error.to_string())?;
        }
        let package_folder = folder.join("package");
        let zip = folder.join(format!("athlete-step-{SQL_SCHEMA_VERSION}.zip"));
        {
            let (trial, package_folder, zip) = (trial.clone(), package_folder.clone(), zip.clone());
            blocking(move || -> athleticstandard::Result<()> {
                let store = Store::open(&trial, OpenOptions { read_only: true, allow_outdated_schema: false })?;
                let report = athleticstandard::store::check::check_database(&store)?;
                if !report.valid {
                    return Err(athleticstandard::Error::other("the migrated copy did not pass the database check"));
                }
                let _ = std::fs::remove_dir_all(&package_folder);
                athleticstandard::package::export_package(&store, &package_folder, &Default::default())?;
                let bytes = crate::package_zip::pack(&package_folder).map_err(athleticstandard::Error::other)?;
                std::fs::write(&zip, bytes)?;
                athleticstandard::files::set_owner_only(&zip)?;
                Ok(())
            })
            .await
            .map_err(|error| format!("the complete export failed, so the server was not changed: {error}"))?;
        }

        // 3. The server, in one transaction. Any failure rolls it back.
        let mut transaction = server.rebuild_transaction().await.map_err(|error| error.to_string())?;
        let outcome = async {
            let now = transaction
                .query("SELECT current_revision FROM database_state WHERE singleton_id = 1", Vec::new())
                .await
                .map_err(|error| error.to_string())?;
            if integer_of(&now) != Some(revision) {
                return Err("the server database changed after it was copied; nothing was changed. Stop every host copy and run migrate again".to_string());
            }
            for step in &steps {
                for statement in split_statements(step.sql).map_err(|error| error.to_string())? {
                    transaction.execute(&statement, Vec::new()).await.map_err(|error| {
                        format!("step {} failed on the server, and nothing was changed: {error}", step.version)
                    })?;
                }
            }
            let broken = transaction.query("PRAGMA foreign_key_check", Vec::new()).await.map_err(|error| error.to_string())?;
            if !broken.is_empty() {
                return Err(format!("the migration would leave {} broken link(s); nothing was changed", broken.len()));
            }
            let reached = transaction
                .query("SELECT sql_schema_version FROM database_metadata WHERE singleton_id = 1", Vec::new())
                .await
                .map_err(|error| error.to_string())?;
            if integer_of(&reached) != Some(SQL_SCHEMA_VERSION as u64) {
                return Err("the migration did not reach this version's SQL step; nothing was changed".to_string());
            }
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => transaction.commit().await.map_err(|error| error.to_string())?,
            Err(message) => {
                transaction.rollback().await;
                return Err(message);
            }
        }

        // 4. The server now holds exactly what the migrated copy holds.
        if server_rows(&server).await? != local_rows(&trial).await? {
            return Err(format!(
                "the server database was migrated but differs from the migrated copy; restore it from {}",
                restore.display()
            ));
        }
        let _ = std::fs::remove_dir_all(&package_folder);
        let _ = std::fs::remove_dir_all(self.folder(resource_id));

        // 5. Routes stored inside workouts move into recordings as one write (D349).
        let moved = self
            .write(resource_id, None, |store, _| store.move_stored_routes())
            .await
            .map_err(|error| {
                format!(
                    "the server database was migrated, but its routes did not move into recordings: {}. They stay valid inside their workouts; run migrate again",
                    error.message
                )
            })?;
        Ok(Migrated {
            to_step: SQL_SCHEMA_VERSION,
            restore_copy: Some(restore),
            package: Some(zip),
            routes_moved: moved
                .iter()
                .filter(|record| record.record_type() == athleticstandard::model::RecordType::WorkoutSession)
                .count(),
            ..unchanged
        })
    }
}
