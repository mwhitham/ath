//! Backups and restores of one athlete at a time (D264).
//!
//! A backup is each athlete's complete package as a zip, checked by restoring it into
//! an empty database before it is kept. A restore replaces one athlete's record from
//! such a package, then applies every erasure recorded since, and raises the access
//! epoch so a write that started before the restore cannot commit after it.
//!
//! One athlete's failed backup does not stop the others. The cleanup afterwards
//! keeps the newest backup of every record on the host, so a record whose
//! backup fails keeps its last good one until a backup works or the record is
//! deleted (D410). It keeps the newest good copy of the directory too
//! (D421, D423).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use athleticstandard::store::{CreateOptions, Store};

use athleticstandard::package::{export_package, ExportOptions, MANIFEST_DOCUMENT};
use sha2::{Digest, Sha256};

use crate::api::{erase_again, AppState};
use crate::config::{Config, StorageConfig};
use crate::directory::ErasureNote;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackedUp {
    pub athlete_id: String,
    pub file: PathBuf,
    pub manifest_digest: String,
}

/// One athlete whose backup failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub athlete_id: String,
    pub error: ApiError,
    /// True when the backup read the record, or a part of it, before it
    /// failed, such as when the trial restore or the write failed. With
    /// libSQL storage, building the working copy first checks the server's
    /// revision and the database's SQL step, which read no record data, and
    /// then asks for the record's rows. It is true for every failure from
    /// then on, because some rows may have arrived: copying the rows, and
    /// later a photo that could not be fetched or a package that could not
    /// be made. The audit log then names every category, as for a backup
    /// that worked (D421, D423).
    pub read_record: bool,
}

/// A copy on the host that a backup leaves out, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub athlete_id: String,
    pub reason: &'static str,
}

/// The athletes a backup covers, in order, and the copies it leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub athletes: Vec<String>,
    pub skipped: Vec<Skipped>,
    /// Every record on the host whose newest backup the cleanup keeps: active
    /// or frozen, and not being deleted. With `--athlete`, the others too.
    pub live: BTreeSet<String>,
}

/// Why a backup or a migration leaves out a copy that the athlete is deleting
/// (D401).
pub const DELETION_NOT_FINISHED: &str = "its deletion is not finished";

/// Why a backup leaves out a copy that is moving in from another host.
pub const ARRIVING: &str = "it is still arriving from another host";

/// The form of the time at the start of a backup's file name.
const STAMP: &str = "%Y%m%dT%H%M%SZ";

/// How long a half-written backup file is left alone, because a backup may
/// still be writing it.
const PARTIAL_AGE: std::time::Duration = std::time::Duration::from_secs(3600);

/// The time a backup started, as its file names begin.
pub fn stamp(now: chrono::DateTime<chrono::Utc>) -> String {
    now.format(STAMP).to_string()
}

/// Back up every athlete that is not retired into `output/<athlete>/<time>-<digest>.zip`.
/// One failure does not stop the others; the first one is returned after them.
pub async fn backup_all(state: &AppState, output: &Path) -> ApiResult<Vec<BackedUp>> {
    backup(state, output, None).await
}

/// Back up every athlete that is not retired, or only the athlete `only`, into
/// `output/<athlete>/<time>-<digest>.zip`. One failure does not stop the
/// others; the first one is returned after them. `ath-host backup` uses
/// [`plan`] and [`backup_one`] itself, so it can log each backup as it ends.
pub async fn backup(state: &AppState, output: &Path, only: Option<&str>) -> ApiResult<Vec<BackedUp>> {
    let plan = plan(state, only).await?;
    let stamp = stamp(chrono::Utc::now());
    let mut done = Vec::new();
    let mut first_failure = None;
    for athlete in &plan.athletes {
        match backup_one(state, output, athlete, &stamp).await {
            Ok(entry) => done.push(entry),
            Err(failed) => {
                first_failure.get_or_insert(failed.error);
            }
        }
    }
    match first_failure {
        Some(error) => Err(error),
        None => Ok(done),
    }
}

/// The copies a backup covers: every athlete that is not retired, or only
/// `only`. A copy that is moving in is left out, and so is one whose deletion
/// is not finished. Named with `only`, such a copy is refused.
pub async fn plan(state: &AppState, only: Option<&str>) -> ApiResult<Plan> {
    let directory = |error| ApiError::internal("directory", error);
    if let Some(only) = only {
        if state.directory.deleting(only).await.map_err(directory)? {
            return Err(ApiError::refused(format!(
                "athlete {only} is not backed up: the athlete deleted it, and its deletion is not finished. The host finishes it after it starts, or the athlete finishes it on the account page"
            )));
        }
    }
    let mut athletes = state.directory.all_athletes().await.map_err(directory)?;
    let mut skipped = Vec::new();
    match only {
        Some(only) => {
            if !athletes.iter().any(|athlete| athlete.resource_id == only) {
                return Err(ApiError::new(
                    axum::http::StatusCode::NOT_FOUND,
                    "not_found",
                    format!("this host has no athlete {only}"),
                ));
            }
        }
        None => {
            for athlete_id in being_deleted(state).await? {
                skipped.push(Skipped { athlete_id, reason: DELETION_NOT_FINISHED });
            }
        }
    }
    // A copy that is moving in is not live yet.
    let live = |athlete: &crate::directory::Athlete| athlete.state == "active" || athlete.state == "frozen";
    let mut plan = Plan {
        athletes: Vec::new(),
        skipped,
        live: athletes.iter().filter(|athlete| live(athlete)).map(|athlete| athlete.resource_id.clone()).collect(),
    };
    if let Some(only) = only {
        athletes.retain(|athlete| athlete.resource_id == only);
    }
    for athlete in athletes {
        if live(&athlete) {
            plan.athletes.push(athlete.resource_id);
        } else {
            plan.skipped.push(Skipped { athlete_id: athlete.resource_id, reason: ARRIVING });
        }
    }
    Ok(plan)
}

/// The copies on this host whose deletion is not finished, in order. Nobody can
/// read them, so backups and migrations leave them out (D401).
pub async fn being_deleted(state: &AppState) -> ApiResult<Vec<String>> {
    let requests =
        state.directory.open_deletions(None).await.map_err(|error| ApiError::internal("directory", error))?;
    let copies: BTreeSet<String> = requests.into_iter().filter_map(|request| request.athlete_id).collect();
    Ok(copies.into_iter().collect())
}

/// Back up one athlete into `output/<athlete>/<stamp>-<digest>.zip`. The
/// package is made and checked in a folder of its own in `staging/verify/`,
/// which is removed afterwards, and which the next backup clears if this one
/// stopped partway. With libSQL storage, the record's working copy is removed
/// afterwards too, whether the backup worked or not
/// (D411).
pub async fn backup_one(state: &AppState, output: &Path, athlete_id: &str, stamp: &str) -> Result<BackedUp, Failed> {
    let failed = |error, read_record| Failed { athlete_id: athlete_id.to_string(), error, read_record };
    let work = state.storage.staging().join("verify").join(uuid::Uuid::new_v4().simple().to_string());
    let result = match export_into(state, athlete_id, &work.join("export")).await {
        Err((error, read_record)) => Err(failed(error, read_record)),
        Ok((bytes, digest)) => match trial_restore(&work.join("trial"), &bytes).await {
            Err(error) => Err(failed(error, true)),
            Ok(()) => {
                let file = output.join(athlete_id).join(format!("{stamp}-{}.zip", &digest[..12]));
                match keep(&file, &bytes) {
                    Err(error) => Err(failed(ApiError::internal("writing a backup", error), true)),
                    Ok(()) => Ok(BackedUp { athlete_id: athlete_id.to_string(), file, manifest_digest: digest }),
                }
            }
        },
    };
    let _ = std::fs::remove_dir_all(&work);
    state.storage.discard_working_copy(athlete_id).await;
    result
}

/// The complete package of one record as a zip, and the digest of its
/// manifest, as [`crate::api::export_zip`] gives them. The package is
/// unpacked in `folder`, a folder of the backup's own, and never in the
/// serving host's `staging/exports`, which a backup does not clear. An error
/// comes with whether the whole record was read before it.
async fn export_into(state: &AppState, athlete_id: &str, folder: &Path) -> Result<(Vec<u8>, String), (ApiError, bool)> {
    // With libSQL storage, this builds the working copy, a whole copy of the
    // record, before it fetches the photos, so its error says whether the
    // host had asked for the record's rows. Once it worked, the record was
    // read, so every later error says so too (D421, D423).
    state.storage.fetch_attachment_files(athlete_id).await?;
    let copied = state.storage.is_remote();
    let failed = |error| (error, copied);
    let read = |error: String| (ApiError::internal("packing a backup", error), true);
    std::fs::create_dir_all(folder.parent().expect("a backup's folder"))
        .map_err(|error| failed(ApiError::internal("exporting a backup", error)))?;
    let output = folder.to_path_buf();
    state
        .storage
        .read(athlete_id, move |store| export_package(store, &output, &ExportOptions::default()).map(|_| ()))
        .await
        .map_err(failed)?;
    let manifest = std::fs::read(folder.join(MANIFEST_DOCUMENT)).map_err(|error| read(error.to_string()))?;
    let bytes = crate::package_zip::pack(folder).map_err(read)?;
    Ok((bytes, crate::directory::hex(&Sha256::digest(&manifest))))
}

/// Write a backup file through `<file>.partial`, which only its owner may
/// read, and rename it into place. A partial file is removed when any step
/// fails, because it holds a whole record.
fn keep(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let partial = file.with_extension("zip.partial");
    let written = write_partial(&partial, bytes).and_then(|()| std::fs::rename(&partial, file));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

fn write_partial(partial: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(partial.parent().expect("a backup's folder"))?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut opened = options.open(partial)?;
    // A backup holds a whole record, so only its owner may read it. A file
    // that was there already keeps its mode when it is opened, so set it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        opened.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    opened.write_all(bytes)?;
    opened.sync_all()
}

/// What the cleanup after a backup did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pruned {
    /// The files it deleted.
    pub removed: Vec<PathBuf>,
    /// Backups older than the retention setting that it kept: the newest
    /// backup of each record on the host, and the newest good copy of the
    /// directory.
    pub kept: Vec<PathBuf>,
    /// The folders and files it could not read or delete, each with the
    /// reason. The cleanup went on with the others. It also names each copy
    /// of the directory, newer than the newest good one and within the
    /// setting, that is not a good copy.
    pub left: Vec<(PathBuf, String)>,
}

impl Pruned {
    /// Delete one file or empty folder, and note what happened.
    fn remove(&mut self, path: &Path, folder: bool) -> bool {
        let removed = if folder { std::fs::remove_dir(path) } else { std::fs::remove_file(path) };
        match removed {
            Ok(()) => {
                if !folder {
                    self.removed.push(path.to_path_buf());
                }
                true
            }
            Err(error) => {
                self.left.push((path.to_path_buf(), error.to_string()));
                false
            }
        }
    }
}

/// Delete the backups in `output` made more than `retention_days` ago, and the
/// folders that leaves empty (spec section 15.4). A deleted record's backups go
/// here too, once they are that old.
///
/// Only what a backup makes is touched: in a real folder named `ath_…`, a
/// regular file named exactly `<time>-<12 lowercase hex>.zip`, and a
/// half-written `….zip.partial` that has not changed for an hour. At the top
/// of `output`, a copy of the directory named `host-<time>.sqlite`, as the
/// guide saves it, goes after the same number of days. The guide's command
/// writes the copy as `host-<time>.sqlite.partial` and renames it only when
/// SQLite finished, so such a file that has not changed for an hour is what a
/// failed run left, and goes too. No link is followed, and only a folder that
/// this cleanup emptied is removed.
///
/// For each record in `live`, one on the host that is not being deleted, the
/// newest backup stays even when it is older than the setting. So a record
/// whose backup fails keeps its last good backup until a backup works or the
/// record is deleted, also in a run that backs up only another athlete
/// (D410). The newest good copy of the directory stays in the same way, so
/// the last good copy stays when the directory's own backup stops working
/// (D421). A newer copy that is not good, such as the empty file that a
/// failed run of an older form of the guide's command left, does not count
/// (`prune_directory_copies`, D423).
///
/// A folder or file that cannot be read or deleted does not stop the
/// cleanup: it goes on with the others, and [`Pruned::left`] names each one.
pub fn prune(
    output: &Path,
    retention_days: u32,
    now: chrono::DateTime<chrono::Utc>,
    live: &BTreeSet<String>,
) -> Pruned {
    let oldest = (now - chrono::Duration::days(i64::from(retention_days))).naive_utc();
    let mut pruned = Pruned::default();
    let entries = match std::fs::read_dir(output) {
        Ok(entries) => entries,
        // No backup was ever written there, so there is nothing to clean.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return pruned,
        Err(error) => {
            pruned.left.push((output.to_path_buf(), error.to_string()));
            return pruned;
        }
    };
    let mut directory_copies = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                pruned.left.push((output.to_path_buf(), error.to_string()));
                continue;
            }
        };
        let (Ok(kind), Some(name)) = (entry.file_type(), entry.file_name().to_str().map(str::to_string)) else {
            continue;
        };
        if kind.is_file() {
            if let Some(made) = directory_copy_time(&name) {
                directory_copies.push((made, entry.path()));
            } else if name.strip_suffix(".partial").and_then(directory_copy_time).is_some()
                && unchanged_for(&entry, PARTIAL_AGE)
            {
                pruned.remove(&entry.path(), false);
            }
        } else if kind.is_dir() && name.starts_with("ath_") {
            prune_athlete(&entry.path(), oldest, live.contains(&name), &mut pruned);
        }
    }
    prune_directory_copies(directory_copies, oldest, &mut pruned);
    pruned
}

/// The cleanup of the copies of the directory. Going from the newest, it
/// checks each copy until it finds a good one, a whole directory database
/// ([`check_directory_copy`]). That copy stays even when it is older than
/// the setting, and the older copies go after the setting, unchecked.
///
/// A newer copy that is not good is named in [`Pruned::left`] while it is
/// within the setting, so the command fails and the operator sees it. Its
/// reason says whether the cleanup found a good copy. Once it is older than
/// the setting it goes, as it holds no directory to keep. A copy that
/// cannot be opened or read stays and is named, because it may be a good
/// copy (D423).
fn prune_directory_copies(
    mut copies: Vec<(chrono::NaiveDateTime, PathBuf)>,
    oldest: chrono::NaiveDateTime,
    pruned: &mut Pruned,
) {
    copies.sort();
    // The copies named as not good, by their place in `pruned.left`. Their
    // reason says whether a good copy stays, which is known only at the end.
    let mut bad = Vec::new();
    let mut good = false;
    while let Some((made, path)) = copies.pop() {
        match check_directory_copy(&path) {
            DirectoryCopy::Good => {
                copies.push((made, path));
                prune_newest_kept(copies, oldest, true, pruned);
                good = true;
                break;
            }
            DirectoryCopy::Unread(error) => pruned.left.push((path, error)),
            DirectoryCopy::Bad(_) if made < oldest => {
                pruned.remove(&path, false);
            }
            DirectoryCopy::Bad(why) => {
                bad.push(pruned.left.len());
                pruned.left.push((path, why));
            }
        }
    }
    let stays = if good { "The newest good copy stays" } else { "The cleanup found no good copy" };
    for index in bad {
        let why = &mut pruned.left[index].1;
        *why = format!(
            "{why}, so it is not a good copy of the directory. {stays}. Check the command that saves the directory"
        );
    }
}

/// The tables that every copy of the directory has, from the first host on:
/// its settings, which hold the receipt key, the people, and the records
/// they own.
const DIRECTORY_TABLES: [&str; 3] = ["host_settings", "principals", "athletes"];

/// What the cleanup found in a copy of the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DirectoryCopy {
    /// A whole directory database: it starts with SQLite's header, passes
    /// SQLite's quick database check, and has the directory's tables.
    Good,
    /// A file that is not one, and why, such as the empty file that a failed
    /// run of an older form of the guide's command left.
    Bad(String),
    /// A file that the cleanup cannot open or read, and why. It may be a
    /// good copy.
    Unread(String),
}

/// Check one copy of the directory. It is opened read-only and immutable,
/// so SQLite reads the file as it is and makes no file beside it, also for
/// a copy whose header says it uses a WAL file (write-ahead log), as
/// `.backup` saves a copy of the host's directory.
fn check_directory_copy(path: &Path) -> DirectoryCopy {
    use std::io::Read;
    let mut header = Vec::new();
    if let Err(error) = std::fs::File::open(path).and_then(|file| file.take(100).read_to_end(&mut header)) {
        return DirectoryCopy::Unread(error.to_string());
    }
    if header.is_empty() {
        return DirectoryCopy::Bad("it is empty".to_string());
    }
    if header.len() < 100 || !header.starts_with(b"SQLite format 3\0") {
        return DirectoryCopy::Bad("it is not a SQLite database".to_string());
    }
    let address = std::path::absolute(path).ok().and_then(|path| url::Url::from_file_path(path).ok());
    let Some(address) = address else {
        return DirectoryCopy::Unread("SQLite cannot be given its path".to_string());
    };
    check_directory_database(&sqlite_address(address))
}

/// The address at which SQLite opens a copy: the file's `file:` address,
/// with `immutable=1`. A file on a Windows network share,
/// `\\server\share\…`, has the server's name in its address, as
/// `file://server/share/…`. SQLite as the host builds it refuses such an
/// address, so the name goes in the path instead, as `file:////server/share/…`,
/// the form that SQLite's own code gives for such a file.
fn sqlite_address(mut file: url::Url) -> String {
    file.set_query(Some("immutable=1"));
    match file.host_str() {
        Some(server) if !server.is_empty() => format!("file:////{server}{}?immutable=1", file.path()),
        _ => file.into(),
    }
}

/// Check the database at `address`, as [`check_directory_copy`] does once
/// the file starts with SQLite's header.
fn check_directory_database(address: &str) -> DirectoryCopy {
    use rusqlite::{ErrorCode, OpenFlags};
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    // Opening reads no page that could show the file is not a database, so
    // a copy that SQLite cannot open may still be good. After that, an error
    // that says the file could not be read means the same. Any other error
    // means that the copy is not good.
    let connection = match rusqlite::Connection::open_with_flags(address, flags) {
        Ok(connection) => connection,
        Err(error) => return DirectoryCopy::Unread(format!("SQLite cannot open it: {error}")),
    };
    let failed = |error: rusqlite::Error| match error.sqlite_error_code() {
        Some(ErrorCode::CannotOpen | ErrorCode::SystemIoFailure | ErrorCode::PermissionDenied) => {
            DirectoryCopy::Unread(format!("SQLite cannot read it: {error}"))
        }
        _ => DirectoryCopy::Bad(format!("SQLite's check of it failed: {error}")),
    };
    match connection.query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0)) {
        Ok(result) if result == "ok" => {}
        Ok(result) => return DirectoryCopy::Bad(format!("SQLite's check of it failed: {result}")),
        Err(error) => return failed(error),
    }
    let mut missing = Vec::new();
    for table in DIRECTORY_TABLES {
        let found = connection.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get::<_, i64>(0),
        );
        match found {
            Ok(0) => missing.push(table),
            Ok(_) => {}
            Err(error) => return failed(error),
        }
    }
    match missing.len() {
        0 => DirectoryCopy::Good,
        count if count == DIRECTORY_TABLES.len() => {
            DirectoryCopy::Bad("it has none of the directory's tables".to_string())
        }
        _ => DirectoryCopy::Bad(format!("it lacks the directory's tables {}", missing.join(", "))),
    }
}

/// Delete each of `backups` made before `oldest`, except the newest when
/// `keep_newest` is true, which is kept and named in [`Pruned::kept`] when it
/// is that old. True when it deleted one.
fn prune_newest_kept(
    mut backups: Vec<(chrono::NaiveDateTime, PathBuf)>,
    oldest: chrono::NaiveDateTime,
    keep_newest: bool,
    pruned: &mut Pruned,
) -> bool {
    backups.sort();
    let newest = if keep_newest { backups.pop() } else { None };
    let mut removed = false;
    for (made, path) in backups {
        if made < oldest {
            removed |= pruned.remove(&path, false);
        }
    }
    if let Some((made, path)) = newest {
        if made < oldest {
            pruned.kept.push(path);
        }
    }
    removed
}

/// The cleanup of one athlete's folder of backups.
fn prune_athlete(folder: &Path, oldest: chrono::NaiveDateTime, keep_newest: bool, pruned: &mut Pruned) {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => {
            pruned.left.push((folder.to_path_buf(), error.to_string()));
            return;
        }
    };
    let mut backups = Vec::new();
    let mut emptied = false;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                pruned.left.push((folder.to_path_buf(), error.to_string()));
                continue;
            }
        };
        let (Ok(kind), Some(name)) = (entry.file_type(), entry.file_name().to_str().map(str::to_string)) else {
            continue;
        };
        if !kind.is_file() {
            continue;
        }
        if let Some(made) = backup_time(&name, ".zip") {
            backups.push((made, entry.path()));
        } else if backup_time(&name, ".zip.partial").is_some() && unchanged_for(&entry, PARTIAL_AGE) {
            emptied |= pruned.remove(&entry.path(), false);
        }
    }
    emptied |= prune_newest_kept(backups, oldest, keep_newest, pruned);
    if emptied && std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none()) {
        pruned.remove(folder, true);
    }
}

/// The time in a backup's file name, `<time>-<12 lowercase hex><suffix>`.
fn backup_time(name: &str, suffix: &str) -> Option<chrono::NaiveDateTime> {
    let (stamp, digest) = name.strip_suffix(suffix)?.split_once('-')?;
    let hex = digest.len() == 12 && digest.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    hex.then(|| stamp_time(stamp)).flatten()
}

/// The time in the name of a copy of the directory, `host-<time>.sqlite`.
fn directory_copy_time(name: &str) -> Option<chrono::NaiveDateTime> {
    stamp_time(name.strip_prefix("host-")?.strip_suffix(".sqlite")?)
}

/// A time written exactly as [`STAMP`] writes it, such as `20261213T210142Z`.
fn stamp_time(stamp: &str) -> Option<chrono::NaiveDateTime> {
    let made = chrono::NaiveDateTime::parse_from_str(stamp, STAMP).ok()?;
    (made.format(STAMP).to_string() == stamp).then_some(made)
}

/// True when nothing changed the file for `age`.
fn unchanged_for(entry: &std::fs::DirEntry, age: std::time::Duration) -> bool {
    entry
        .metadata()
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|elapsed| elapsed >= age)
}

/// Where a backup says another host is using its data folder with libSQL
/// storage.
pub const OWN_DATA_FOLDER: &str =
    "https://ath.fit/docs/developers/host/back-up-and-restore#back-up-with-libsql-storage";

/// The locks a backup holds on its data folder while it runs.
#[derive(Debug)]
pub struct Locks {
    _backup: std::fs::File,
    _host: Option<std::fs::File>,
}

/// Take the data folder for a backup, before the host's state is opened. One
/// backup at a time uses a data folder, so a backup can remove the trial
/// restores that an earlier one left. With libSQL storage, a backup builds
/// working copies of whole records there and removes them, so it also takes
/// the lock a serving host holds, and refuses a folder that a host uses. With
/// folder storage, the records are in the data folder, and a backup runs
/// while the host serves them (D411).
pub fn take_data_folder(config: &Config) -> Result<Locks, String> {
    let data = &config.data_directory;
    std::fs::create_dir_all(data).map_err(|error| format!("cannot create the data folder: {error}"))?;
    let open = |name: &str| {
        std::fs::File::create(data.join(name)).map_err(|error| format!("cannot open the data folder's lock: {error}"))
    };
    let backup = open(".ath-host-backup.lock")?;
    if backup.try_lock().is_err() {
        return Err("another ath-host backup is using this data folder".to_string());
    }
    let host = match config.storage {
        StorageConfig::Directory => None,
        StorageConfig::Libsql { .. } | StorageConfig::LocalServer { .. } => {
            let host = open(".ath-host.lock")?;
            if host.try_lock().is_err() {
                return Err(format!(
                    "a running ath-host is using this data folder. With libSQL storage, give the backup a data folder of its own: {OWN_DATA_FOLDER}"
                ));
            }
            Some(host)
        }
    };
    Ok(Locks { _backup: backup, _host: host })
}

/// Remove what a backup leaves in the data folder: the packages it made and
/// their trial restores, in `staging/verify/`, and with libSQL storage every
/// working copy and temporary file, as a host does when it starts (D268). `ath-host backup` runs it when it starts, for what a
/// backup that stopped partway left, and before it ends, also after a failure.
/// It needs the [`Locks`] of [`take_data_folder`]. With folder storage, the
/// records and the serving host's other files stay
/// (D411).
pub fn clear(state: &AppState) {
    if state.storage.is_remote() {
        state.storage.clear_working_copies();
    } else {
        let _ = std::fs::remove_dir_all(state.storage.staging().join("verify"));
    }
}

/// Restore the package into an empty database in `folder` and check it. The
/// caller removes the folder whatever the result.
async fn trial_restore(folder: &Path, bytes: &[u8]) -> ApiResult<()> {
    let package = folder.join("package");
    crate::package_zip::unpack(bytes, &package).map_err(|error| ApiError::internal("checking a backup", error))?;
    let database = folder.join("record").join("athlete.ath.sqlite");
    std::fs::create_dir_all(database.parent().expect("record folder"))
        .map_err(|error| ApiError::internal("checking a backup", error))?;
    tokio::task::spawn_blocking(move || -> athleticstandard::Result<()> {
        let mut store = Store::create(&database, CreateOptions::default())?;
        let preview = athleticstandard::package::preview_package_import(&store, &package)?;
        athleticstandard::package::apply_package_import(&mut store, &preview, &[])?;
        let report = athleticstandard::store::check::check_database(&store)?;
        if !report.valid {
            return Err(athleticstandard::Error::other("the restored backup did not pass the database check"));
        }
        Ok(())
    })
    .await
    .map_err(|error| ApiError::internal("checking a backup", error))?
    .map_err(|error| ApiError::internal("checking a backup", error))
}

/// Replace one athlete's record with a backup, then reapply later erasures and raise
/// the access epoch. Directory mode only: in remote mode, use the provider's restore
/// for the athlete's database (see docs/developers/host/back-up-and-restore.mdx).
/// A record that is deleted, or whose deletion has not finished, is refused, so
/// a backup never brings back what the athlete deleted (spec section 15.4).
pub async fn restore_athlete(state: &AppState, athlete_id: &str, zip: &[u8]) -> ApiResult<u64> {
    if state.directory.deleting(athlete_id).await.map_err(|error| ApiError::internal("directory", error))? {
        return Err(ApiError::refused(
            "The athlete deleted this record and its deletion is not finished, so it is being deleted and a backup cannot bring it back. The host finishes the deletion when it starts, or the athlete finishes it on the account page",
        ));
    }
    state
        .directory
        .athlete(athlete_id)
        .await
        .map_err(|error| ApiError::internal("directory", error))?
        .ok_or_else(ApiError::not_found)?;
    let folder = state.storage.staging().join("restore").join(uuid::Uuid::new_v4().simple().to_string());
    crate::package_zip::unpack(zip, &folder)
        .map_err(|error| ApiError::invalid(format!("The backup is not a readable zip: {error}")))?;
    let result = state.storage.replace_from_package(athlete_id, &folder).await;
    let _ = std::fs::remove_dir_all(&folder);
    result?;
    let notes =
        state.directory.erasure_notes(athlete_id).await.map_err(|error| ApiError::internal("directory", error))?;
    // A note whose erasure the host saw through is applied again, at any
    // revision (D264). The notes of an erasure that the host could not tell
    // whether it made are finished only as the athlete confirmed them. The
    // backup is older than the erasure, so a noted record may be at an older
    // revision there, which the athlete's confirmation covers
    // (D428).
    let (unknown, done): (Vec<ErasureNote>, Vec<ErasureNote>) =
        notes.into_iter().partition(|note| note.completed_at.is_none() && unknown_outcome(note));
    for note in &done {
        erase_again(state, athlete_id, &note.record_id, &note.reason_code).await?;
        if let Some(name) = &note.stored_name {
            state.storage.remove_erased_files(athlete_id, std::slice::from_ref(name)).await;
        }
        state
            .directory
            .complete_erasure_intent(&note.intent_id)
            .await
            .map_err(|error| ApiError::internal("directory", error))?;
    }
    for erasure in by_erasure(unknown) {
        finish_listed(state, athlete_id, &erasure, Revisions::AtOrBelow).await?;
    }
    state.storage.raise_access_epoch(athlete_id).await?;
    state.storage.read(athlete_id, |store| store.database_revision()).await
}

/// True for the note of an erasure the host could not tell whether it made:
/// it names its erasure, and the host never saw its record gone.
fn unknown_outcome(note: &ErasureNote) -> bool {
    note.erasure_id.is_some() && note.erased_at.is_none()
}

/// The notes of each erasure together, in the order they were written. A note
/// that names no erasure, written before 3.3.0 or by a sync, is an erasure of
/// its own.
fn by_erasure(notes: Vec<ErasureNote>) -> Vec<Vec<ErasureNote>> {
    let mut erasures: Vec<Vec<ErasureNote>> = Vec::new();
    for note in notes {
        let same = |erasure: &&mut Vec<ErasureNote>| {
            note.erasure_id.is_some()
                && erasure[0].erasure_id == note.erasure_id
                && erasure[0].resource_id == note.resource_id
        };
        match erasures.iter_mut().find(same) {
            Some(erasure) => erasure.push(note),
            None => erasures.push(vec![note]),
        }
    }
    erasures
}

/// Finish erasures that were requested but not completed, as the host does when it
/// starts (D264). Each erasure is finished only as the athlete confirmed it
/// (D428):
///
/// - A note whose record the host saw gone is applied again, at any revision,
///   and the stored file it names is removed. So a file the host could not
///   remove before goes now, and an operator who marks notes unfinished after a
///   provider's restore gets each erasure applied again.
/// - A note of an erasure the host could not tell whether it made erases its
///   record only when that record, and every record that depends on it now,
///   is on the confirmed list at the revision the athlete confirmed. So a
///   record that changed, or that a new record depends on, stays, and so
///   does every noted record that it depends on. The other confirmed records
///   are erased. The host never erases a record the athlete did not see in
///   that list. The note of each record that stays is taken back, and the
///   log says how many stayed. After a restore, an older revision than the
///   one confirmed is covered too.
/// - A note written before 3.3.0, or by a sync that erases what a computer
///   erased, names only its record, and is applied at any revision, as before.
///
/// With libSQL storage, several host processes can run at once. A note
/// younger than [`crate::api::ERASURE_LEASE`] may belong to an erasure that
/// another process is still making, so it is left for later.
pub async fn finish_erasures(state: &AppState) -> ApiResult<usize> {
    Ok(finish_free_erasures(state).await?.0)
}

/// [`finish_erasures`], with how long until the next note that another
/// process may own is free. `None` when no note waits.
pub async fn finish_free_erasures(state: &AppState) -> ApiResult<(usize, Option<std::time::Duration>)> {
    let notes =
        state.directory.unfinished_erasure_notes().await.map_err(|error| ApiError::internal("directory", error))?;
    let now = chrono::Utc::now();
    let lease = chrono::Duration::from_std(crate::api::ERASURE_LEASE).unwrap_or_else(|_| chrono::Duration::zero());
    let mut finished = 0;
    let mut wait: Option<std::time::Duration> = None;
    for erasure in by_erasure(notes) {
        if state.storage.is_remote() {
            let youngest = erasure
                .iter()
                .filter_map(|note| chrono::DateTime::parse_from_rfc3339(&note.requested_at).ok())
                .map(|at| at.with_timezone(&chrono::Utc))
                .max();
            let free_at = youngest.map(|at| at + lease);
            if let Some(free_at) = free_at.filter(|free_at| *free_at > now) {
                let left = (free_at - now).to_std().unwrap_or_default();
                wait = Some(wait.map_or(left, |wait| wait.min(left)));
                continue;
            }
        }
        let resource_id = erasure[0].resource_id.clone();
        finished += finish_listed(state, &resource_id, &erasure, Revisions::Exact).await?;
    }
    Ok((finished, wait))
}

/// Finish the erasures that wait for their lease, once it ends. A host with
/// libSQL storage runs this after it starts.
pub async fn finish_erasures_later(state: std::sync::Arc<AppState>, mut wait: std::time::Duration) {
    loop {
        tokio::time::sleep(wait + std::time::Duration::from_secs(1)).await;
        match finish_free_erasures(&state).await {
            Ok((finished, next)) => {
                if finished > 0 {
                    eprintln!("ath-host: finished {finished} erasure(s) that an earlier run did not complete");
                }
                match next {
                    Some(next) => wait = next,
                    None => return,
                }
            }
            Err(error) => {
                crate::error::log("finishing erasures", error.message);
                wait = crate::api::ERASURE_LEASE;
            }
        }
    }
}

/// Finish one erasure whose record this process could not read after its
/// write. `Ok` once nothing of it is left to finish.
pub async fn finish_erasure(state: &AppState, resource_id: &str, erasure_id: &str) -> ApiResult<()> {
    let notes =
        state.directory.unfinished_erasure_notes().await.map_err(|error| ApiError::internal("directory", error))?;
    let erasure: Vec<ErasureNote> = notes
        .into_iter()
        .filter(|note| note.resource_id == resource_id && note.erasure_id.as_deref() == Some(erasure_id))
        .collect();
    if !erasure.is_empty() {
        finish_listed(state, resource_id, &erasure, Revisions::Exact).await?;
    }
    let left =
        state.directory.unfinished_erasure_notes().await.map_err(|error| ApiError::internal("directory", error))?;
    if left.iter().any(|note| note.resource_id == resource_id && note.erasure_id.as_deref() == Some(erasure_id)) {
        return Err(ApiError::internal("finishing an erasure", "a file is still to be removed"));
    }
    Ok(())
}

/// Which revisions of a noted record the athlete's confirmation covers.
#[derive(Clone, Copy)]
enum Revisions {
    /// Only the revision the athlete confirmed: at a start, and in a retry.
    Exact,
    /// That revision or an older one: after a restore, which puts back a
    /// backup made before the erasure. A newer revision still keeps the
    /// record, because the athlete never saw it.
    AtOrBelow,
}

impl Revisions {
    fn covers(self, confirmed: Option<&u64>, now: u64) -> bool {
        match (self, confirmed) {
            (Revisions::Exact, Some(confirmed)) => now == *confirmed,
            (Revisions::AtOrBelow, Some(confirmed)) => now <= *confirmed,
            (_, None) => false,
        }
    }
}

/// Finish the unfinished notes of one erasure, as [`finish_erasures`] says.
/// The answer is how many notes were finished or taken back.
async fn finish_listed(
    state: &AppState,
    resource_id: &str,
    notes: &[ErasureNote],
    revisions: Revisions,
) -> ApiResult<usize> {
    let internal = |error| ApiError::internal("directory", error);
    // A record frozen for a move takes no change, so its package stays the
    // one the move checks. Its notes wait.
    let athlete = state.directory.athlete(resource_id).await.map_err(internal)?;
    if athlete.as_ref().is_some_and(|athlete| crate::api::not_moving(athlete).is_err()) {
        eprintln!("ath-host: an unfinished erasure waits, because its record is moving to another host");
        return Ok(0);
    }
    // A note of an erasure the host saw through, or that names only its
    // record, is applied again at any revision.
    let (unknown, again): (Vec<&ErasureNote>, Vec<&ErasureNote>) = notes.iter().partition(|note| unknown_outcome(note));
    for note in &again {
        erase_again(state, resource_id, &note.record_id, &note.reason_code).await?;
    }
    if !unknown.is_empty() {
        let reason: athleticstandard::model::ErasureReasonCode =
            serde_json::from_value(serde_json::Value::String(unknown[0].reason_code.clone()))
                .map_err(|_| ApiError::invalid(format!("Unknown erasure reason: {}", unknown[0].reason_code)))?;
        // Each record on the list the athlete confirmed, at its revision.
        let confirmed: std::collections::BTreeMap<String, u64> =
            notes.iter().filter_map(|note| note.revision.map(|revision| (note.record_id.clone(), revision))).collect();
        let roots: Vec<String> = unknown.iter().map(|note| note.record_id.clone()).collect();
        state
            .storage
            .write(resource_id, None, move |store, _| erase_within(store, &roots, &confirmed, revisions, reason))
            .await?;
    }
    // Which noted records are gone now.
    let wanted: Vec<String> = notes.iter().map(|note| note.record_id.clone()).collect();
    let present = state
        .storage
        .read(resource_id, move |store| {
            wanted.iter().map(|record_id| Ok(store.get_record(record_id)?.is_some())).collect::<Result<Vec<_>, _>>()
        })
        .await?;
    let mut complete = Vec::new();
    let mut erased = Vec::new();
    let mut kept = Vec::new();
    let mut names = Vec::new();
    for (note, present) in notes.iter().zip(present) {
        match (present, &note.stored_name) {
            (true, _) => kept.push(note.intent_id.clone()),
            (false, Some(name)) => names.push((note.intent_id.clone(), name.clone())),
            (false, None) => complete.push(note.intent_id.clone()),
        }
    }
    let gone = state
        .storage
        .remove_erased_files(resource_id, &names.iter().map(|(_, name)| name.clone()).collect::<Vec<_>>())
        .await;
    for ((intent, _), gone) in names.into_iter().zip(gone) {
        if gone {
            complete.push(intent)
        } else {
            erased.push(intent)
        }
    }
    state.directory.complete_erasure_intents(&complete).await.map_err(internal)?;
    state.directory.mark_erased(&erased).await.map_err(internal)?;
    if !kept.is_empty() {
        // Only a note of an erasure the host could not tell whether it made
        // can name a record that stays: every other note was applied above.
        state.directory.withdraw_erasure_intents(&kept).await.map_err(internal)?;
        eprintln!(
            "ath-host: an unfinished erasure left {} record(s), because the records that depend on them, or their revisions, changed after the athlete confirmed it; nothing the athlete did not confirm was erased, and the athlete can erase them again",
            kept.len()
        );
    }
    Ok(complete.len() + kept.len())
}

/// Erase each of `roots` that is still there, when it and every record that
/// depends on it now are on the confirmed list, at a revision the
/// confirmation covers. A record whose list reaches past that stays, and so
/// does every noted record that depends on it.
fn erase_within(
    store: &mut Store,
    roots: &[String],
    confirmed: &std::collections::BTreeMap<String, u64>,
    revisions: Revisions,
    reason: athleticstandard::model::ErasureReasonCode,
) -> athleticstandard::Result<()> {
    for root in roots {
        let Some(current) = store.get_record(root)? else { continue };
        let preview = athleticstandard::package::preview_erasure(store, root, current.current_revision)?;
        let within = preview
            .records
            .iter()
            .all(|record| revisions.covers(confirmed.get(&record.record_id), record.current_revision));
        if !within {
            continue;
        }
        match athleticstandard::package::erase_record(store, &preview, reason, None) {
            Ok(_) => {}
            // The records are erased, and a file is left: the note names it.
            Err(_) if store.get_record(root)?.is_none() => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A start and a retry erase a noted record only at the revision the
    /// athlete confirmed. A restore also erases it at an older revision,
    /// which its backup may hold, and never at a newer one.
    #[test]
    fn a_restore_covers_older_revisions_and_never_newer_ones() {
        assert!(Revisions::Exact.covers(Some(&2), 2));
        assert!(!Revisions::Exact.covers(Some(&2), 1));
        assert!(Revisions::AtOrBelow.covers(Some(&2), 1));
        assert!(Revisions::AtOrBelow.covers(Some(&2), 2));
        assert!(!Revisions::AtOrBelow.covers(Some(&2), 3), "a newer revision stays");
        assert!(!Revisions::AtOrBelow.covers(None, 1), "a record the athlete did not confirm stays");
    }

    fn folder() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ath-host-keep-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A backup file that cannot be renamed into place leaves no partial
    /// file, because the partial file holds a whole record.
    #[test]
    fn a_backup_that_cannot_be_kept_leaves_no_partial_file() {
        let folder = folder();
        let file = folder.join("20261213T210142Z-acb11675cdc8.zip");
        // A folder in the backup's place, which the rename cannot replace.
        std::fs::create_dir_all(file.join("in the way")).unwrap();
        assert!(keep(&file, b"a whole record").is_err());
        assert!(!file.with_extension("zip.partial").exists(), "the partial file is removed");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_backup_is_kept_readable_by_its_owner_only() {
        let folder = folder();
        let file = folder.join("ath_x").join("20261213T210142Z-acb11675cdc8.zip");
        keep(&file, b"a whole record").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"a whole record");
        assert!(!file.with_extension("zip.partial").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_names_in_the_exact_form_are_backups() {
        assert!(backup_time("20261213T210142Z-acb11675cdc8.zip", ".zip").is_some());
        assert!(backup_time("20261213T210142Z-acb11675cdc8.zip.partial", ".zip.partial").is_some());
        for name in [
            "20261213T210142Z-acb11675cdc8.zip.partial",
            "20261213T210142Z-ACB11675CDC8.zip",
            "20261213T210142Z-acb11675cdc.zip",
            "20261213T210142Z-acb11675cdc8-holiday.zip",
            "2026121T210142Z-acb11675cdc8.zip",
            "+20261213T210142Z-acb11675cdc8.zip",
            "20261213T210142-acb11675cdc8.zip",
            "20200101T000000Z-holiday.zip",
        ] {
            assert!(backup_time(name, ".zip").is_none(), "{name}");
        }
        assert!(directory_copy_time("host-20261213T210142Z.sqlite").is_some());
        assert!(directory_copy_time("host.sqlite").is_none());
        assert!(directory_copy_time("host-2026-12-13.sqlite").is_none());
    }

    /// A database at `path` with these tables, in WAL mode when `wal` is
    /// true, as `.backup` saves a copy of the host's directory.
    fn database(path: &Path, tables: &[&str], wal: bool) {
        let connection = rusqlite::Connection::open(path).unwrap();
        for table in tables {
            connection.execute_batch(&format!("CREATE TABLE {table} (id TEXT PRIMARY KEY)")).unwrap();
        }
        if tables.is_empty() {
            // SQLite writes the file's first page only when it changes.
            connection.execute_batch("CREATE TABLE gone (id TEXT); DROP TABLE gone;").unwrap();
        }
        if wal {
            let mode: String = connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0)).unwrap();
            assert_eq!(mode, "wal");
        }
    }

    /// Only a whole directory database is a good copy of the directory: an
    /// empty file, a file that is not a database, a damaged one, and one
    /// without the directory's tables are not. The check leaves no file
    /// beside the copy, also for a copy in WAL mode.
    #[test]
    fn only_a_whole_directory_database_is_a_good_copy() {
        let folder = folder();
        let bad = |name: &str| matches!(check_directory_copy(&folder.join(name)), DirectoryCopy::Bad(_));
        database(&folder.join("good.sqlite"), &DIRECTORY_TABLES, true);
        database(&folder.join("rollback.sqlite"), &DIRECTORY_TABLES, false);
        assert_eq!(check_directory_copy(&folder.join("good.sqlite")), DirectoryCopy::Good);
        assert_eq!(check_directory_copy(&folder.join("rollback.sqlite")), DirectoryCopy::Good);
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["good.sqlite", "rollback.sqlite"], "the check left no file beside the copies");

        std::fs::write(folder.join("empty.sqlite"), b"").unwrap();
        std::fs::write(folder.join("text.sqlite"), b"an invented note that is not a database").unwrap();
        database(&folder.join("no-tables.sqlite"), &[], false);
        database(&folder.join("some-tables.sqlite"), &["principals"], true);
        // A copy whose first page after the header is overwritten.
        let mut damaged = std::fs::read(folder.join("rollback.sqlite")).unwrap();
        damaged[100..4096].fill(0xff);
        std::fs::write(folder.join("damaged.sqlite"), &damaged).unwrap();
        for name in ["empty.sqlite", "text.sqlite", "no-tables.sqlite", "some-tables.sqlite", "damaged.sqlite"] {
            assert!(bad(name), "{name}: {:?}", check_directory_copy(&folder.join(name)));
        }
        assert_eq!(check_directory_copy(&folder.join("empty.sqlite")), DirectoryCopy::Bad("it is empty".into()));
        assert!(matches!(check_directory_copy(&folder.join("missing.sqlite")), DirectoryCopy::Unread(_)));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = folder.join("good.sqlite");
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            // An administrator reads every file, so there is nothing to show then.
            if std::fs::File::open(&locked).is_err() {
                assert!(matches!(check_directory_copy(&locked), DirectoryCopy::Unread(_)), "a copy it cannot read");
            }
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// From the newest copy of the directory, the cleanup checks each copy
    /// until it finds a good one. That one stays past the setting, and the
    /// older ones go unchecked. A newer copy that is not good is named
    /// within the setting and goes after it.
    #[test]
    fn the_newest_good_copy_of_the_directory_stays() {
        let folder = folder();
        let time = |stamp: &str| stamp_time(stamp).unwrap();
        let oldest = time("20250101T000000Z");
        let copy = |stamp: &str| folder.join(format!("host-{stamp}.sqlite"));
        std::fs::write(copy("20230101T000000Z"), b"older, never checked").unwrap();
        database(&copy("20240101T000000Z"), &DIRECTORY_TABLES, true);
        std::fs::write(copy("20240601T000000Z"), b"").unwrap();
        std::fs::write(copy("20250601T000000Z"), b"").unwrap();
        let copies = ["20230101T000000Z", "20240101T000000Z", "20240601T000000Z", "20250601T000000Z"]
            .map(|stamp| (time(stamp), copy(stamp)))
            .to_vec();
        let mut pruned = Pruned::default();
        prune_directory_copies(copies, oldest, &mut pruned);
        let mut removed = pruned.removed.clone();
        removed.sort();
        assert_eq!(removed, [copy("20230101T000000Z"), copy("20240601T000000Z")]);
        assert_eq!(pruned.kept, [copy("20240101T000000Z")]);
        assert_eq!(pruned.left.len(), 1, "{:?}", pruned.left);
        assert_eq!(pruned.left[0].0, copy("20250601T000000Z"));
        assert!(pruned.left[0].1.starts_with("it is empty, so it is not a good copy"), "{:?}", pruned.left);
        assert!(pruned.left[0].1.contains("The newest good copy stays."), "{:?}", pruned.left);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// When the cleanup finds no good copy of the directory, the reason it
    /// gives for a copy that is not good does not say that a good copy stays.
    #[test]
    fn a_copy_that_is_not_good_says_when_no_good_copy_stays() {
        let folder = folder();
        let copy = folder.join("host-20250601T000000Z.sqlite");
        std::fs::write(&copy, b"").unwrap();
        let mut pruned = Pruned::default();
        let made = stamp_time("20250601T000000Z").unwrap();
        prune_directory_copies(vec![(made, copy.clone())], stamp_time("20250101T000000Z").unwrap(), &mut pruned);
        assert_eq!(pruned.left.len(), 1, "{:?}", pruned.left);
        assert_eq!(pruned.left[0].0, copy);
        let reason = &pruned.left[0].1;
        assert!(!reason.contains("good copy stays"), "{reason}");
        assert!(reason.contains("The cleanup found no good copy."), "{reason}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A copy that SQLite cannot open may still be good, so the cleanup
    /// leaves it. A copy on a Windows network share, `\\server\share\…`, gets
    /// an address with the server in the path, `file:////server/share/…`,
    /// because SQLite refuses an address that names a server,
    /// `file://server/share/…`, which is how the `url` crate writes it.
    #[test]
    fn a_copy_that_sqlite_cannot_open_may_be_good() {
        let refused = check_directory_database("file://nas/backups/host-20261213T031000Z.sqlite?immutable=1");
        assert!(matches!(refused, DirectoryCopy::Unread(_)), "{refused:?}");
        let share = url::Url::parse("file://nas/backups/host-20261213T031000Z.sqlite").unwrap();
        assert_eq!(sqlite_address(share), "file:////nas/backups/host-20261213T031000Z.sqlite?immutable=1");
        let local = url::Url::parse("file:///srv/ath-host-backups/host-20261213T031000Z.sqlite").unwrap();
        assert_eq!(sqlite_address(local), "file:///srv/ath-host-backups/host-20261213T031000Z.sqlite?immutable=1");
        // SQLite opens an address whose path starts with two slashes, which
        // on this computer names the same file as one slash.
        #[cfg(unix)]
        {
            let folder = folder();
            database(&folder.join("good.sqlite"), &DIRECTORY_TABLES, true);
            let path = url::Url::from_file_path(folder.join("good.sqlite")).unwrap();
            let address = format!("file:///{}?immutable=1", path.path());
            assert_eq!(check_directory_database(&address), DirectoryCopy::Good, "{address}");
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }

    /// On Windows, a good copy on a network share is good. The share here is
    /// this computer's own drive share, `\\localhost\C$\…`, which reaches the
    /// same file as a network path, as `\\server\share\…` does.
    #[cfg(windows)]
    #[test]
    fn a_good_copy_on_a_windows_network_share_is_good() {
        let folder = folder();
        let file = folder.join("host-20261213T031000Z.sqlite");
        database(&file, &DIRECTORY_TABLES, true);
        // The real path, `\\?\C:\…`, without its `\\?\` start.
        let local = std::fs::canonicalize(&file).unwrap().to_string_lossy().into_owned();
        let local = local.strip_prefix(r"\\?\").unwrap_or(&local).to_string();
        let (drive, rest) = local.split_once(':').expect("a path on a drive");
        let share = PathBuf::from(format!(r"\\localhost\{drive}${rest}"));
        assert!(share.exists(), "{} cannot be reached as a network path", share.display());
        assert_eq!(check_directory_copy(&share), DirectoryCopy::Good, "{}", share.display());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
