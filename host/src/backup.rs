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
//! deleted (D410). It keeps the newest copy of the directory too
//! (D421).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use athleticstandard::store::{CreateOptions, Store};

use athleticstandard::package::{export_package, ExportOptions, MANIFEST_DOCUMENT};
use sha2::{Digest, Sha256};

use crate::api::{erase_again, AppState};
use crate::config::{Config, StorageConfig};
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
    /// True when the backup read the whole record before it failed, such as
    /// when the trial restore or the write failed. With libSQL storage, it is
    /// true for every failure after the working copy was built, such as a
    /// photo that could not be fetched or a package that could not be made.
    /// The audit log then names every category, as for a backup that worked.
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
    // record was read. Once it worked, the record was read, so every later
    // error says so too (D421).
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
    /// backup of each record on the host, and the newest copy of the
    /// directory.
    pub kept: Vec<PathBuf>,
    /// The folders and files it could not read or delete, each with the
    /// reason. The cleanup went on with the others.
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
/// guide saves it, goes after the same number of days. No link is followed,
/// and only a folder that this cleanup emptied is removed.
///
/// For each record in `live`, one on the host that is not being deleted, the
/// newest backup stays even when it is older than the setting. So a record
/// whose backup fails keeps its last good backup until a backup works or the
/// record is deleted, also in a run that backs up only another athlete
/// (D410). The newest copy of the directory stays in the same way, so the
/// last good copy stays when the directory's own backup stops working
/// (D421).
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
            }
        } else if kind.is_dir() && name.starts_with("ath_") {
            prune_athlete(&entry.path(), oldest, live.contains(&name), &mut pruned);
        }
    }
    prune_newest_kept(directory_copies, oldest, true, &mut pruned);
    pruned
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
    for (intent, record_id, reason) in
        state.directory.erasure_intents(athlete_id).await.map_err(|error| ApiError::internal("directory", error))?
    {
        erase_again(state, athlete_id, &record_id, &reason).await?;
        state
            .directory
            .complete_erasure_intent(&intent)
            .await
            .map_err(|error| ApiError::internal("directory", error))?;
    }
    state.storage.raise_access_epoch(athlete_id).await?;
    state.storage.read(athlete_id, |store| store.database_revision()).await
}

/// Finish erasures that were requested but not completed, as the host does when it
/// starts (D264).
pub async fn finish_erasures(state: &AppState) -> ApiResult<usize> {
    let unfinished =
        state.directory.unfinished_erasure_intents().await.map_err(|error| ApiError::internal("directory", error))?;
    for (intent, athlete_id, record_id, reason) in &unfinished {
        erase_again(state, athlete_id, record_id, reason).await?;
        state
            .directory
            .complete_erasure_intent(intent)
            .await
            .map_err(|error| ApiError::internal("directory", error))?;
    }
    Ok(unfinished.len())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
