//! Where athletes' databases live and how the host reads and writes them (D256, D257,
//! D268).
//!
//! **Directory mode.** Each athlete has a private folder in `data/athletes/` with an
//! ordinary database and its attachments. One host process owns the data folder; a
//! lock per athlete orders that athlete's writes.
//!
//! **Remote mode.** Each athlete has a database on a libSQL server (or, for tests, a
//! local file standing in for one) and attachments in an S3-compatible bucket. The
//! host keeps a working copy in `data/working/`. Every operation runs on the working
//! copy through the library, unchanged. A write's row changes are then committed to
//! the server in one transaction that first checks the database revision and access
//! epoch. If the check fails, the copy is discarded and the request runs again.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use athleticstandard::store::replica::{
    schema_scripts, Changeset, ReplayStatement, SqlValue, TableRows, TableShape, NOT_COPIED,
};
use athleticstandard::store::{CreateOptions, OpenOptions, Store};

mod migrate;
pub use migrate::Migrated;
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::config::{Config, Provision, StorageConfig};
use crate::db::{first_integer, integer, text, Db};
use crate::error::{ApiError, ApiResult};
use crate::objects::ObjectStore;

/// How many times a write runs again after the server moved on.
const ATTEMPTS: usize = 3;

/// How long an upload waits for the record that uses it.
pub const UPLOAD_LIFETIME: Duration = Duration::from_secs(3600);

/// How long a staged write waits for its commit (#62). It outlives a restart,
/// so an interrupted upload can go on.
pub const STAGED_WRITE_LIFETIME: Duration = Duration::from_secs(24 * 3600);

pub struct Storage {
    data: PathBuf,
    mode: Mode,
    locks: std::sync::Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// Records whose deletion began in this process. A read or a write that
    /// waited for the record's lock while it was deleted is refused, so it
    /// cannot reach a database that the deletion left, or add a photo after
    /// the photos were deleted.
    deleted: std::sync::Mutex<HashSet<String>>,
}

enum Mode {
    Directory,
    Remote(Box<Remote>),
}

struct Remote {
    servers: Servers,
    objects: ObjectStore,
    shapes: Vec<TableShape>,
    idle: Duration,
    connections: Mutex<HashMap<String, Db>>,
    last_used: std::sync::Mutex<HashMap<String, Instant>>,
}

enum Servers {
    Libsql { url_template: String, token: String, provision: Provision },
    Local { directory: PathBuf },
}

impl Storage {
    pub fn new(config: &Config) -> Result<Storage, String> {
        let data = config.data_directory.clone();
        std::fs::create_dir_all(data.join("staging"))
            .map_err(|error| format!("cannot create the data folder: {error}"))?;
        let mode = match &config.storage {
            StorageConfig::Directory => {
                std::fs::create_dir_all(data.join("athletes")).map_err(|error| error.to_string())?;
                Mode::Directory
            }
            StorageConfig::Libsql { url_template, token_env, provision, attachments, .. } => {
                Mode::Remote(Box::new(Remote::new(
                    &data,
                    Servers::Libsql {
                        url_template: url_template.clone(),
                        token: Config::secret(token_env)?,
                        provision: provision.clone(),
                    },
                    ObjectStore::new(attachments)?,
                    config.limits.working_copy_idle_seconds,
                )?))
            }
            StorageConfig::LocalServer { directory, attachments } => {
                std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
                Mode::Remote(Box::new(Remote::new(
                    &data,
                    Servers::Local { directory: directory.clone() },
                    ObjectStore::new(attachments)?,
                    config.limits.working_copy_idle_seconds,
                )?))
            }
        };
        Ok(Storage {
            data,
            mode,
            locks: std::sync::Mutex::new(HashMap::new()),
            deleted: std::sync::Mutex::new(HashSet::new()),
        })
    }

    pub fn is_remote(&self) -> bool {
        matches!(self.mode, Mode::Remote(_))
    }

    pub fn staging(&self) -> PathBuf {
        self.data.join("staging")
    }

    /// The athlete's folder: the record in directory mode, the working copy in remote
    /// mode.
    fn folder(&self, resource_id: &str) -> PathBuf {
        match self.mode {
            Mode::Directory => self.data.join("athletes").join(resource_id),
            Mode::Remote(_) => self.data.join("working").join(resource_id),
        }
    }

    fn database(&self, resource_id: &str) -> PathBuf {
        self.folder(resource_id).join("athlete.ath.sqlite")
    }

    async fn lock(&self, resource_id: &str) -> OwnedMutexGuard<()> {
        let lock = self.locks.lock().expect("lock map").entry(resource_id.to_string()).or_default().clone();
        lock.lock_owned().await
    }

    /// Refuse a record whose deletion began, as if it did not exist. Check it
    /// after taking the record's lock, because a request may have waited for
    /// the lock while the record was deleted.
    fn refuse_deleted(&self, resource_id: &str) -> ApiResult<()> {
        if self.deleted.lock().expect("deleted records").contains(resource_id) {
            return Err(ApiError::not_found());
        }
        Ok(())
    }

    /// Create a new, empty record for a new athlete.
    pub async fn create(&self, resource_id: &str) -> ApiResult<u64> {
        checked(resource_id)?;
        let _guard = self.lock(resource_id).await;
        match &self.mode {
            Mode::Directory => {
                let folder = self.folder(resource_id);
                std::fs::create_dir_all(&folder)
                    .map_err(|error| ApiError::internal("creating a record folder", error))?;
                let path = self.database(resource_id);
                blocking(move || Store::create(&path, CreateOptions::default())?.database_revision()).await
            }
            Mode::Remote(remote) => {
                let server = remote.provision(resource_id).await?;
                let database_id = athleticstandard::ids::new_record_id();
                let created_at = crate::directory::now();
                for script in schema_scripts(&database_id, &created_at) {
                    server
                        .execute_script(&script)
                        .await
                        .map_err(|error| ApiError::internal("creating a database", error))?;
                }
                remote.current(self, resource_id).await
            }
        }
    }

    /// Run a read on the athlete's record.
    pub async fn read<T: Send + 'static>(
        &self,
        resource_id: &str,
        read: impl FnOnce(&Store) -> athleticstandard::Result<T> + Send + 'static,
    ) -> ApiResult<T> {
        checked(resource_id)?;
        let _guard = self.lock(resource_id).await;
        self.refuse_deleted(resource_id)?;
        self.read_held(resource_id, read).await
    }

    /// [`Storage::read`], for a caller that holds the record's lock already.
    /// It reads a record whose deletion began, so the deletion can list its
    /// photos.
    async fn read_held<T: Send + 'static>(
        &self,
        resource_id: &str,
        read: impl FnOnce(&Store) -> athleticstandard::Result<T> + Send + 'static,
    ) -> ApiResult<T> {
        if let Mode::Remote(remote) = &self.mode {
            remote.current(self, resource_id).await?;
        }
        let path = self.database(resource_id);
        blocking(move || {
            let store = Store::open(&path, OpenOptions::default())?;
            read(&store)
        })
        .await
    }

    /// Run a write. `guard_epoch` is the access epoch read before the grant check, for
    /// a write made under a grant (D262). The write is given it so the library can
    /// check it in directory mode; in remote mode the server check uses it.
    pub async fn write<T: Send + 'static>(
        &self,
        resource_id: &str,
        guard_epoch: Option<u64>,
        write: impl Fn(&mut Store, Option<u64>) -> athleticstandard::Result<T> + Send + Sync + 'static,
    ) -> ApiResult<T> {
        checked(resource_id)?;
        let write = Arc::new(write);
        match &self.mode {
            Mode::Directory => {
                let _guard = self.lock(resource_id).await;
                self.refuse_deleted(resource_id)?;
                let path = self.database(resource_id);
                let value = blocking(move || {
                    let mut store = Store::open(&path, OpenOptions::default())?;
                    write(&mut store, guard_epoch)
                })
                .await?;
                Ok(value)
            }
            Mode::Remote(remote) => {
                for attempt in 1..=ATTEMPTS {
                    let _guard = self.lock(resource_id).await;
                    self.refuse_deleted(resource_id)?;
                    remote.current(self, resource_id).await?;
                    let (_, epoch) = remote.revision_and_epoch(resource_id).await?;
                    if let Some(expected) = guard_epoch {
                        if expected != epoch {
                            return Err(ApiError::stale(
                                "Access to this record changed while the request was waiting; check the grant and try again",
                            ));
                        }
                    }
                    let path = self.database(resource_id);
                    let attachments = path.parent().expect("record folder").join("attachments");
                    let before = file_names(&attachments);
                    let write = write.clone();
                    let captured = blocking(move || {
                        let mut store = Store::open(&path, OpenOptions::default())?;
                        let captured = store.capture(|store| write(store, None))?;
                        let statements = store.replay_statements(&captured.changeset)?;
                        Ok((captured, statements))
                    })
                    .await;
                    let (captured, statements) = match captured {
                        Ok(result) => result,
                        Err(error) => {
                            // The library rolled the operation back; the copy is intact.
                            return Err(error);
                        }
                    };
                    if captured.changeset.is_empty() {
                        return Ok(captured.value);
                    }
                    let after = file_names(&attachments);
                    let mut uploaded = Vec::new();
                    let outcome = async {
                        for name in after.difference(&before) {
                            let bytes = std::fs::read(attachments.join(name))
                                .map_err(|error| ApiError::internal("reading a new attachment", error))?;
                            remote.objects.put(&ObjectStore::key(resource_id, name), bytes).await?;
                            uploaded.push(name.clone());
                        }
                        remote
                            .commit(
                                resource_id,
                                captured.base_revision,
                                captured.new_revision,
                                guard_epoch.unwrap_or(epoch),
                                &captured.changeset,
                                &statements,
                            )
                            .await
                    }
                    .await;
                    match outcome {
                        Ok(()) => {
                            // The write is saved, so a photo the bucket keeps
                            // after it is logged, not a failed write. An
                            // erasure removes each file it lists again, by its
                            // stored name, and a host that starts tries again
                            // (D428).
                            for name in before.difference(&after) {
                                if let Err(error) = remote.objects.delete(&ObjectStore::key(resource_id, name)).await {
                                    crate::error::log("removing a photo a saved write removed", error);
                                }
                            }
                            return Ok(captured.value);
                        }
                        Err(error) => {
                            // The photos sent before the commit stay in the bucket
                            // only when their records reached the server.
                            remote.remove_unused(resource_id, &uploaded).await;
                            // The copy is ahead of the server. Discard it.
                            remote.discard(self, resource_id);
                            // A guarded write may run again: the next attempt checks the
                            // epoch before it writes.
                            if error.code == "stale" && attempt < ATTEMPTS {
                                continue;
                            }
                            return Err(error);
                        }
                    }
                }
                Err(ApiError::stale("The record kept changing; try again"))
            }
        }
    }

    /// The host's own path to the record's file: the record in directory mode,
    /// the working copy in remote mode. A result for a chat app leaves it out.
    pub fn record_file(&self, resource_id: &str) -> PathBuf {
        self.database(resource_id)
    }

    /// Remove the files of erased attachments by their stored names: from the
    /// bucket in remote mode, where a working copy holds no photo until an
    /// export asks for it, and from the record's folder in directory mode,
    /// where the library notes a removal it could not finish. An erased
    /// attachment has no record left, so nothing else finds its file
    /// (D428). The answer says, for each name, whether its file
    /// is gone now. A failure is logged.
    pub async fn remove_erased_files(&self, resource_id: &str, names: &[String]) -> Vec<bool> {
        if names.is_empty() {
            return Vec::new();
        }
        if checked(resource_id).is_err() || names.iter().any(|name| name.contains(['/', '\\']) || name.starts_with('.'))
        {
            return vec![false; names.len()];
        }
        match &self.mode {
            Mode::Remote(remote) => {
                let mut removed = Vec::with_capacity(names.len());
                for name in names {
                    match remote.objects.delete(&ObjectStore::key(resource_id, name)).await {
                        Ok(()) => removed.push(true),
                        Err(error) => {
                            crate::error::log("removing an erased photo from the bucket", error);
                            removed.push(false);
                        }
                    }
                }
                removed
            }
            Mode::Directory => {
                let _guard = self.lock(resource_id).await;
                // A deletion that began removes the record's whole folder.
                if self.refuse_deleted(resource_id).is_err() {
                    return vec![true; names.len()];
                }
                let path = self.database(resource_id);
                let count = names.len();
                let names = names.to_vec();
                let removed = blocking(move || {
                    let mut store = Store::open(&path, OpenOptions::default())?;
                    // The library's own notes of a removal it could not
                    // finish, as the next `ath` command on a computer does.
                    if let Err(error) = athleticstandard::package::resume_pending_file_operations(&mut store) {
                        crate::error::log("finishing a record's file removals", error);
                    }
                    let folder = path.parent().expect("record folder").join("attachments");
                    Ok(names
                        .iter()
                        .map(|name| {
                            let file = folder.join(name);
                            match athleticstandard::files::durable::remove_file_if_present(&file) {
                                Ok(_) => true,
                                Err(error) => {
                                    crate::error::log("removing an erased file", error);
                                    false
                                }
                            }
                        })
                        .collect::<Vec<_>>())
                })
                .await;
                removed.unwrap_or_else(|error| {
                    crate::error::log("removing erased files", error.message);
                    vec![false; count]
                })
            }
        }
    }

    /// The access epoch: in the record in directory mode, on the server in remote mode.
    pub async fn access_epoch(&self, resource_id: &str) -> ApiResult<u64> {
        checked(resource_id)?;
        self.refuse_deleted(resource_id)?;
        match &self.mode {
            Mode::Directory => self.read(resource_id, |store| store.current_access_epoch()).await,
            Mode::Remote(remote) => Ok(remote.revision_and_epoch(resource_id).await?.1),
        }
    }

    /// Raise the access epoch after a grant is revoked (D262).
    pub async fn raise_access_epoch(&self, resource_id: &str) -> ApiResult<u64> {
        checked(resource_id)?;
        let _guard = self.lock(resource_id).await;
        self.refuse_deleted(resource_id)?;
        match &self.mode {
            Mode::Directory => {
                let path = self.database(resource_id);
                blocking(move || Store::open(&path, OpenOptions::default())?.raise_access_epoch()).await
            }
            Mode::Remote(remote) => {
                let server = remote.server(resource_id).await?;
                server
                    .execute(
                        "UPDATE internal_access_state SET access_epoch = access_epoch + 1 WHERE singleton_id = 1",
                        Vec::new(),
                    )
                    .await
                    .map_err(|error| ApiError::internal("raising the access epoch", error))?;
                Ok(remote.revision_and_epoch(resource_id).await?.1)
            }
        }
    }

    /// Start deleting a record's storage (spec section 15.4). Only the
    /// account page's deletion request calls this, so every step is noted
    /// and can be finished later. The answer holds the record's lock until it
    /// is dropped, so no read or write of the record runs between listing its
    /// photos and deleting its database. From now on, this process refuses
    /// every other read and write of the record, the ones that waited for the
    /// lock too.
    pub async fn deleting(&self, resource_id: &str) -> ApiResult<Deleting<'_>> {
        checked(resource_id)?;
        let guard = self.lock(resource_id).await;
        self.deleted.lock().expect("deleted records").insert(resource_id.to_string());
        Ok(Deleting { storage: self, resource_id: resource_id.to_string(), _guard: guard })
    }

    /// True when a deleted record's database stays on the libSQL server,
    /// because the operator made it there, so the operator deletes it.
    pub fn leaves_databases_on_server(&self) -> bool {
        match &self.mode {
            Mode::Remote(remote) => {
                matches!(&remote.servers, Servers::Libsql { provision: Provision::Existing, .. })
            }
            Mode::Directory => false,
        }
    }

    /// Make sure every attachment file the record names is in the local folder, so
    /// export and download work. In directory mode they always are.
    pub async fn ensure_attachment_files(&self, resource_id: &str) -> ApiResult<()> {
        self.fetch_attachment_files(resource_id).await.map_err(|(error, _)| error)
    }

    /// [`Storage::ensure_attachment_files`], whose error also says whether the
    /// record, or a part of it, was read before it. With libSQL storage, the
    /// host first brings the working copy, a whole copy of the record, up to
    /// date. A failure in the checks before it asks the server for the
    /// record's rows is not a read. A failure once it asked for them is,
    /// because some rows may have arrived (`Remote::current_reading`). Then
    /// it lists the photos in the copy and fetches each photo the copy lacks.
    /// A failure there comes after the record was read (D421,
    /// D423).
    ///
    /// A photo is fetched without the record's lock, so reads and writes of the
    /// record go on meanwhile. It is written with the lock, and only while the
    /// record's deletion has not begun and its working copy is there. So a
    /// deletion, or the removal of an idle copy, that runs while a photo is on
    /// its way leaves no file of the record behind. Each photo written marks
    /// the copy as in use, so a fetch that takes longer than the idle time
    /// keeps its copy.
    pub async fn fetch_attachment_files(&self, resource_id: &str) -> Result<(), (ApiError, bool)> {
        checked(resource_id).map_err(|error| (error, false))?;
        let Mode::Remote(remote) = &self.mode else {
            return Ok(());
        };
        let read = |error| (error, true);
        let path = self.database(resource_id);
        let names = {
            let _guard = self.lock(resource_id).await;
            self.refuse_deleted(resource_id).map_err(|error| (error, false))?;
            remote.current_reading(self, resource_id).await?;
            let copy = path.clone();
            blocking(move || attachment_names(&Store::open(&copy, OpenOptions::default())?)).await.map_err(read)?
        };
        let folder = path.parent().expect("record folder").join("attachments");
        for name in names {
            let target = folder.join(&name);
            if target.exists() {
                continue;
            }
            let bytes =
                remote.objects.get(&ObjectStore::key(resource_id, &name)).await.map_err(read)?.ok_or_else(|| {
                    read(ApiError::internal("reading an attachment", format!("missing object for {resource_id}")))
                })?;
            let _guard = self.lock(resource_id).await;
            self.refuse_deleted(resource_id).map_err(read)?;
            if !path.exists() {
                return Err(read(ApiError::internal(
                    "writing an attachment",
                    "the working copy was removed while its photos were fetched; try again",
                )));
            }
            std::fs::create_dir_all(&folder)
                .map_err(|error| read(ApiError::internal("creating an attachment folder", error)))?;
            std::fs::write(&target, bytes).map_err(|error| read(ApiError::internal("writing an attachment", error)))?;
            // The copy is in use, so the removal of idle copies leaves it.
            remote.touch(resource_id);
        }
        Ok(())
    }

    /// The bytes of one attachment file, after the permission check. In remote
    /// mode a file the working copy lacks comes straight from the bucket, and
    /// no other file is fetched.
    pub async fn attachment_bytes(&self, resource_id: &str, stored_name: &str) -> ApiResult<Vec<u8>> {
        checked(resource_id)?;
        self.refuse_deleted(resource_id)?;
        if stored_name.contains(['/', '\\']) || stored_name.starts_with('.') {
            return Err(ApiError::not_found());
        }
        let path = self.folder(resource_id).join("attachments").join(stored_name);
        if let Mode::Remote(remote) = &self.mode {
            if let Ok(bytes) = std::fs::read(&path) {
                return Ok(bytes);
            }
            return remote
                .objects
                .get(&ObjectStore::key(resource_id, stored_name))
                .await?
                .ok_or_else(ApiError::not_found);
        }
        std::fs::read(&path).map_err(|_| ApiError::not_found())
    }

    /// Replace one athlete's record with the package in `package` (D264). Directory
    /// mode only. The old folder is kept beside it, renamed, until the operator removes
    /// it.
    pub async fn replace_from_package(&self, resource_id: &str, package: &Path) -> ApiResult<()> {
        checked(resource_id)?;
        if self.is_remote() {
            return Err(ApiError::refused(
                "In remote mode, restore the athlete's database with the provider's restore; see https://ath.fit/docs/developers/host/back-up-and-restore#restore-with-libsql-storage",
            ));
        }
        let _guard = self.lock(resource_id).await;
        self.refuse_deleted(resource_id)?;
        let folder = self.folder(resource_id);
        let staged = self.data.join("athletes").join(format!("{resource_id}.restoring"));
        let _ = std::fs::remove_dir_all(&staged);
        std::fs::create_dir_all(&staged).map_err(|error| ApiError::internal("restoring a record", error))?;
        let database = staged.join("athlete.ath.sqlite");
        let package = package.to_path_buf();
        blocking(move || {
            let mut store = Store::create(&database, CreateOptions::default())?;
            let preview = athleticstandard::package::preview_package_import(&store, &package)?;
            athleticstandard::package::apply_package_import(&mut store, &preview, &[])?;
            Ok(())
        })
        .await?;
        let replaced = self
            .data
            .join("athletes")
            .join(format!("{resource_id}.replaced-{}", chrono::Utc::now().format("%Y%m%dT%H%M%S%.3fZ")));
        if folder.exists() {
            std::fs::rename(&folder, &replaced).map_err(|error| ApiError::internal("restoring a record", error))?;
        }
        std::fs::rename(&staged, &folder).map_err(|error| ApiError::internal("restoring a record", error))?;
        Ok(())
    }

    /// Delete idle working copies (D268). Directory mode keeps every record.
    pub fn sweep_idle(&self) {
        self.expire_uploads(UPLOAD_LIFETIME);
        self.expire_staged_writes(STAGED_WRITE_LIFETIME);
        if let Mode::Remote(remote) = &self.mode {
            let idle: Vec<String> = remote
                .last_used
                .lock()
                .expect("last-used map")
                .iter()
                .filter(|(_, used)| used.elapsed() > remote.idle)
                .map(|(id, _)| id.clone())
                .collect();
            for id in idle {
                if let Ok(lock) =
                    self.locks.lock().expect("lock map").entry(id.clone()).or_default().clone().try_lock_owned()
                {
                    remote.discard(self, &id);
                    drop(lock);
                }
            }
        }
    }

    /// Remove one record's working copy and its attachment files, as a backup
    /// does after it read the record (D268). Folder storage keeps the record.
    pub async fn discard_working_copy(&self, resource_id: &str) {
        if checked(resource_id).is_err() {
            return;
        }
        if let Mode::Remote(remote) = &self.mode {
            let _guard = self.lock(resource_id).await;
            remote.discard(self, resource_id);
        }
    }

    /// Remove every working copy, as `ath-host backup` does in its own data
    /// folder when it starts and ends.
    pub fn clear_working_copies(&self) {
        self.clear(true);
    }

    /// Remove every working copy and what the last process left in the staging
    /// folder, as the host does when it starts (D268). The trial restores in
    /// `staging/verify/` go only while the host holds `.ath-host-backup.lock`.
    /// With folder storage a backup runs beside the host and works there, so
    /// they may be a running backup's, which removes them itself
    /// (D411, D421, D423).
    ///
    /// The host opens the lock file for writing, makes it when it is not there
    /// yet, and tries to take the lock. When it gets the lock, it holds it
    /// until the staging folders are clear. So a backup that starts meanwhile
    /// refuses, and cannot make a trial restore that the host then removes.
    /// When a backup holds the lock, or the file cannot be opened or locked,
    /// the trial restores stay, and the next backup removes them.
    pub fn clear_at_start(&self) {
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.data.join(".ath-host-backup.lock"));
        let held = lock.as_ref().is_ok_and(|lock| lock.try_lock().is_ok());
        self.clear(held);
        drop(lock);
    }

    fn clear(&self, trial_restores: bool) {
        if self.is_remote() {
            let _ = std::fs::remove_dir_all(self.data.join("working"));
        }
        // Exports, account downloads, package uploads, merges, trial restores, and
        // restores in progress belong to requests that ended with the last process.
        // Each can hold a copy of a whole record.
        for folder in ["exports", "account-exports", "packages", "merges", "verify", "restore"] {
            if folder != "verify" || trial_restores {
                let _ = std::fs::remove_dir_all(self.staging().join(folder));
            }
        }
        self.expire_uploads(Duration::ZERO);
    }

    /// Remove staged writes nobody touched for `age`.
    pub fn expire_staged_writes(&self, age: Duration) {
        let Ok(athletes) = std::fs::read_dir(self.staging().join("writes")) else {
            return;
        };
        for athlete in athletes.filter_map(|entry| entry.ok()) {
            for write in std::fs::read_dir(athlete.path()).into_iter().flatten().filter_map(|entry| entry.ok()) {
                let old = write
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_none_or(|elapsed| elapsed >= age);
                if old {
                    let _ = std::fs::remove_dir_all(write.path());
                }
            }
        }
    }

    /// Remove uploads older than `age` that no record used (spec 6.10).
    pub fn expire_uploads(&self, age: Duration) {
        let Ok(athletes) = std::fs::read_dir(self.staging().join("uploads")) else {
            return;
        };
        for athlete in athletes.filter_map(|entry| entry.ok()) {
            let Ok(uploads) = std::fs::read_dir(athlete.path()) else {
                continue;
            };
            for upload in uploads.filter_map(|entry| entry.ok()) {
                let old = upload
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_none_or(|elapsed| elapsed >= age);
                if old {
                    let _ = std::fs::remove_file(upload.path());
                }
            }
        }
    }
}

impl Remote {
    fn new(data: &Path, servers: Servers, objects: ObjectStore, idle_seconds: u64) -> Result<Remote, String> {
        let working = data.join("working");
        std::fs::create_dir_all(&working).map_err(|error| error.to_string())?;
        let template = data.join("staging").join("schema-template.ath.sqlite");
        let _ = std::fs::remove_file(&template);
        let store = Store::create(&template, CreateOptions::default()).map_err(|error| error.to_string())?;
        let shapes = store.table_shapes().map_err(|error| error.to_string())?;
        drop(store);
        let _ = std::fs::remove_file(&template);
        Ok(Remote {
            servers,
            objects,
            shapes,
            idle: Duration::from_secs(idle_seconds),
            connections: Mutex::new(HashMap::new()),
            last_used: std::sync::Mutex::new(HashMap::new()),
        })
    }

    fn database_name(resource_id: &str) -> String {
        resource_id.replace('_', "-")
    }

    /// Whether the server holds a record for this athlete. False only when
    /// that is certain: the athlete has no database, or the database has no
    /// record tables, as when creating the record stopped after the database
    /// was made. A record that never had its tables never took a write, so it
    /// names no photo. An answer that is not certain, such as a server that
    /// does not answer, is an error.
    async fn holds_record(&self, resource_id: &str) -> ApiResult<bool> {
        let name = Remote::database_name(resource_id);
        let exists = match &self.servers {
            Servers::Local { directory } => directory.join(format!("{name}.sqlite")).exists(),
            Servers::Libsql { provision, .. } => {
                let provision = provision.clone();
                blocking_plain(move || database_exists(&provision, &name)).await?
            }
        };
        if !exists {
            return Ok(false);
        }
        let server = self.server(resource_id).await?;
        let rows = server
            .query("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'database_state'", Vec::new())
            .await
            .map_err(|error| ApiError::internal("reading a server database", error))?;
        match first_integer(&rows) {
            Some(0) => Ok(false),
            Some(_) => Ok(true),
            None => Err(ApiError::internal("reading a server database", "the table list had no count")),
        }
    }

    /// The stored file name of every photo the record's server database names,
    /// deleted ones too, with no limit, read with a plain query. A deletion
    /// uses it, so it builds no working copy, which refuses a database at an
    /// older SQL step: such a record can still be deleted (D401,
    /// D410).
    async fn attachment_names(&self, resource_id: &str) -> ApiResult<Vec<String>> {
        let failed = |error: &dyn std::fmt::Display| ApiError::internal("listing a record's photos", error);
        let server = self.server(resource_id).await?;
        let rows = server.query(ATTACHMENT_ROWS, Vec::new()).await.map_err(|error| failed(&error))?;
        rows.iter()
            .map(|row| match (row.first().and_then(text), row.get(1).and_then(text)) {
                (Some(record_id), Some(record_json)) => {
                    stored_attachment_name(record_id, record_json).map_err(|error| failed(&error))
                }
                _ => Err(failed(&"a row had no record ID or no JSON")),
            })
            .collect()
    }

    /// After a write that did not commit, remove the photos it sent to the
    /// bucket whose records are not on the server, so no photo is left without
    /// its record. A stored name starts with its record's ID. A photo whose
    /// record is on the server, as after a commit whose answer was lost, stays,
    /// and so does each photo the server cannot be asked about.
    async fn remove_unused(&self, resource_id: &str, names: &[String]) {
        if names.is_empty() {
            return;
        }
        let Ok(server) = self.server(resource_id).await else { return };
        for name in names {
            let record_id = name.split('.').next().unwrap_or(name);
            let found = server
                .query("SELECT count(*) FROM records WHERE record_id = ?1", vec![SqlValue::Text(record_id.to_string())])
                .await;
            if let Ok(rows) = found {
                if first_integer(&rows) == Some(0) {
                    if let Err(error) = self.objects.delete(&ObjectStore::key(resource_id, name)).await {
                        crate::error::log("removing a photo whose record was not saved", error);
                    }
                }
            }
        }
    }

    /// Forget the connection to a database that is being deleted, so no later
    /// request reaches it.
    async fn forget(&self, resource_id: &str) {
        self.connections.lock().await.remove(resource_id);
        self.last_used.lock().expect("last-used map").remove(resource_id);
    }

    async fn server(&self, resource_id: &str) -> ApiResult<Db> {
        checked(resource_id)?;
        if let Some(db) = self.connections.lock().await.get(resource_id) {
            return Ok(db.clone());
        }
        let db = match &self.servers {
            Servers::Local { directory } => {
                let path = directory.join(format!("{}.sqlite", Remote::database_name(resource_id)));
                if !path.exists() {
                    return Err(ApiError::not_found());
                }
                Db::open_local(&path).map_err(|error| ApiError::internal("opening a server database", error))?
            }
            Servers::Libsql { url_template, token, .. } => {
                let url = url_template.replace("{database}", &Remote::database_name(resource_id));
                Db::open_remote(&url, token)
                    .await
                    .map_err(|error| ApiError::internal("opening a server database", error))?
            }
        };
        self.connections.lock().await.insert(resource_id.to_string(), db.clone());
        Ok(db)
    }

    /// Create the athlete's database on the server.
    async fn provision(&self, resource_id: &str) -> ApiResult<Db> {
        let name = Remote::database_name(resource_id);
        match &self.servers {
            Servers::Local { directory } => {
                let path = directory.join(format!("{name}.sqlite"));
                Db::open_local(&path).map_err(|error| ApiError::internal("creating a server database", error))?;
            }
            Servers::Libsql { provision, .. } => {
                let provision = provision.clone();
                let name = name.clone();
                tokio::task::spawn_blocking(move || provision_database(&provision, &name))
                    .await
                    .map_err(|error| ApiError::internal("creating a server database", error))?
                    .map_err(|error| ApiError::internal("creating a server database", error))?;
            }
        }
        self.server(resource_id).await
    }

    async fn revision_and_epoch(&self, resource_id: &str) -> ApiResult<(u64, u64)> {
        let server = self.server(resource_id).await?;
        let rows = server
            .query(
                "SELECT (SELECT current_revision FROM database_state WHERE singleton_id = 1),
                        (SELECT access_epoch FROM internal_access_state WHERE singleton_id = 1)",
                Vec::new(),
            )
            .await
            .map_err(|error| ApiError::internal("reading the server revision", error))?;
        let row = rows.first().ok_or_else(|| ApiError::internal("reading the server revision", "no row"))?;
        match (row.first().and_then(integer), row.get(1).and_then(integer)) {
            (Some(revision), Some(epoch)) => Ok((revision as u64, epoch as u64)),
            _ => Err(ApiError::internal("reading the server revision", "the database is not initialized")),
        }
    }

    /// Note that the record's working copy is in use now, so
    /// [`Storage::sweep_idle`] leaves it until it is idle again.
    fn touch(&self, resource_id: &str) {
        self.last_used.lock().expect("last-used map").insert(resource_id.to_string(), Instant::now());
    }

    /// Bring the working copy to the server's revision and return that revision.
    async fn current(&self, storage: &Storage, resource_id: &str) -> ApiResult<u64> {
        self.current_reading(storage, resource_id).await.map_err(|(error, _)| error)
    }

    /// [`Remote::current`], whose error also says whether the host had asked
    /// the server for the record's rows before it failed. The revision check
    /// and the check of the database's SQL step read no record data, so a
    /// failure there is not a read. A failure once the host asked for the
    /// replication log or for a table of the record is, because some rows
    /// may have arrived. That holds also when the log could not bring the
    /// copy up to date and the rebuild after it fails in its check of the
    /// SQL step (D423).
    async fn current_reading(&self, storage: &Storage, resource_id: &str) -> Result<u64, (ApiError, bool)> {
        self.touch(resource_id);
        let (revision, _) = self.revision_and_epoch(resource_id).await.map_err(|error| (error, false))?;
        let path = storage.database(resource_id);
        // True once the host asked for the replication log. Rows of it may
        // have arrived, so a later failure of the rebuild is a read too.
        let mut asked = false;
        if path.exists() {
            let copy_path = path.clone();
            let copy_revision =
                blocking(move || Store::open(&copy_path, OpenOptions::default())?.database_revision()).await;
            match copy_revision {
                Ok(copy) if copy == revision => return Ok(revision),
                Ok(copy) if copy < revision => {
                    asked = true;
                    if let Some(entries) =
                        self.log_after(resource_id, copy, revision).await.map_err(|error| (error, true))?
                    {
                        let copy_path = path.clone();
                        let caught_up = blocking(move || {
                            let mut store = Store::open(&copy_path, OpenOptions::default())?;
                            for (base, _, changeset) in &entries {
                                let epoch = store.access_epoch()?;
                                store.replay(*base, epoch, changeset)?;
                            }
                            store.database_revision()
                        })
                        .await;
                        if caught_up.as_ref().is_ok_and(|reached| *reached == revision) {
                            return Ok(revision);
                        }
                    }
                }
                _ => {}
            }
        }
        self.rebuild(storage, resource_id).await.map_err(|(error, read)| (error, read || asked))?;
        Ok(revision)
    }

    async fn log_after(
        &self,
        resource_id: &str,
        revision: u64,
        current: u64,
    ) -> ApiResult<Option<Vec<(u64, u64, Changeset)>>> {
        let server = self.server(resource_id).await?;
        let rows = server
            .query(
                "SELECT base_revision, database_revision, changeset FROM internal_replication_log
                 WHERE database_revision > ?1 ORDER BY database_revision",
                vec![SqlValue::Integer(revision as i64)],
            )
            .await
            .map_err(|error| ApiError::internal("reading the replication log", error))?;
        let mut at = revision;
        let mut entries = Vec::new();
        for row in rows {
            let (Some(base), Some(new), Some(json)) =
                (row.first().and_then(integer), row.get(1).and_then(integer), row.get(2).and_then(text))
            else {
                return Ok(None);
            };
            if base as u64 != at {
                return Ok(None);
            }
            entries.push((base as u64, new as u64, Changeset::from_json(json)?));
            at = new as u64;
        }
        Ok((at == current).then_some(entries))
    }

    /// Build the working copy from the server's tables. The error says whether
    /// the host had asked for the record's rows before it failed, as
    /// [`Remote::current_reading`] gives it.
    async fn rebuild(&self, storage: &Storage, resource_id: &str) -> Result<(), (ApiError, bool)> {
        let (unread, read) = (|error| (error, false), |error| (error, true));
        let server = self.server(resource_id).await.map_err(unread)?;
        // A database an older host wrote needs `ath-host migrate` first. The reason
        // goes to the operator's log; the caller sees an internal error.
        let step = server
            .query("SELECT sql_schema_version FROM database_metadata WHERE singleton_id = 1", Vec::new())
            .await
            .map_err(|error| unread(ApiError::internal("reading a server database", error)))?;
        let step = crate::db::first_integer(&step).unwrap_or(0) as u32;
        if step != athleticstandard::store::migrate::SQL_SCHEMA_VERSION {
            return Err(unread(ApiError::internal(
                "opening a server database",
                format!(
                    "{resource_id} is at SQL step {step}, and this host writes step {}; stop the host and run ath-host migrate",
                    athleticstandard::store::migrate::SQL_SCHEMA_VERSION
                ),
            )));
        }
        // From here on, the host asks for the record's rows.
        let mut tables = Vec::new();
        for shape in &self.shapes {
            if NOT_COPIED.contains(&shape.name.as_str()) {
                continue;
            }
            let columns = shape.columns.iter().map(|column| format!("\"{column}\"")).collect::<Vec<_>>().join(", ");
            let order = shape.primary_key.iter().map(|column| format!("\"{column}\"")).collect::<Vec<_>>().join(", ");
            let rows = server
                .query(&format!("SELECT {columns} FROM \"{}\" ORDER BY {order}", shape.name), Vec::new())
                .await
                .map_err(|error| read(ApiError::internal("copying a server database", error)))?;
            tables.push(TableRows { table: shape.name.clone(), columns: shape.columns.clone(), rows });
        }
        let folder = storage.folder(resource_id);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).map_err(|error| read(ApiError::internal("creating a working copy", error)))?;
        let path = storage.database(resource_id);
        blocking(move || Store::build_working_copy(&path, &tables).map(|_| ())).await.map_err(read)
    }

    fn discard(&self, storage: &Storage, resource_id: &str) {
        let _ = std::fs::remove_dir_all(storage.folder(resource_id));
        self.last_used.lock().expect("last-used map").remove(resource_id);
    }

    /// Commit a changeset to the server in one transaction (D268).
    async fn commit(
        &self,
        resource_id: &str,
        base_revision: u64,
        new_revision: u64,
        access_epoch: u64,
        changeset: &Changeset,
        statements: &[ReplayStatement],
    ) -> ApiResult<()> {
        let server = self.server(resource_id).await?;
        let failed = |error: crate::db::DbError| ApiError::internal("committing to the server", error);
        let mut transaction = server.transaction().await.map_err(failed)?;
        let rows = transaction
            .query(
                "SELECT (SELECT current_revision FROM database_state WHERE singleton_id = 1),
                        (SELECT access_epoch FROM internal_access_state WHERE singleton_id = 1)",
                Vec::new(),
            )
            .await
            .map_err(failed)?;
        let row = rows.first().cloned().unwrap_or_default();
        let (revision, epoch) = (row.first().and_then(integer), row.get(1).and_then(integer));
        if revision != Some(base_revision as i64) || epoch != Some(access_epoch as i64) {
            return Err(ApiError::stale("The record changed on the server; the request will run again"));
        }
        // A changeset too large for one server value is not logged; another
        // copy rebuilds from the server instead (#62).
        let logged = changeset.to_json();
        if logged.len() <= athleticstandard::store::replica::MAX_LOGGED_CHANGESET_BYTES {
            transaction
                .execute(
                    "INSERT INTO internal_replication_log (database_revision, base_revision, changeset, committed_at) VALUES (?1, ?2, ?3, ?4)",
                    vec![
                        SqlValue::Integer(new_revision as i64),
                        SqlValue::Integer(base_revision as i64),
                        SqlValue::Text(logged),
                        SqlValue::Text(crate::directory::now()),
                    ],
                )
                .await
                .map_err(failed)?;
        }
        // Insertions go in scripts of many statements, one round trip each (spec 5.2).
        // An insertion either adds its row or fails the script, so no row count is
        // needed. Updates and deletions run one at a time so their row counts can be
        // checked.
        let mut script = String::new();
        let mut in_script = 0usize;
        for statement in statements {
            if let Some(literal) = statement_literal(statement) {
                script.push_str(&literal);
                script.push_str(";\n");
                in_script += 1;
                if in_script >= BATCH_STATEMENTS || script.len() >= BATCH_BYTES {
                    transaction.execute_batch(&script).await.map_err(failed)?;
                    script.clear();
                    in_script = 0;
                }
                continue;
            }
            if !script.is_empty() {
                transaction.execute_batch(&script).await.map_err(failed)?;
                script.clear();
                in_script = 0;
            }
            let changed = transaction.execute(&statement.sql, statement.params.clone()).await.map_err(failed)?;
            if !statement.accepts(changed) {
                return Err(ApiError::stale(format!("A change to {} did not apply on the server", statement.table)));
            }
        }
        if !script.is_empty() {
            transaction.execute_batch(&script).await.map_err(failed)?;
        }
        let ended = first_integer(
            &transaction
                .query("SELECT current_revision FROM database_state WHERE singleton_id = 1", Vec::new())
                .await
                .map_err(failed)?,
        );
        if ended != Some(new_revision as i64) {
            return Err(ApiError::internal("committing to the server", "the changeset ended at another revision"));
        }
        transaction.commit().await.map_err(failed)
    }
}

/// Refuse an athlete ID the host did not issue before it becomes part of a path or a
/// database address.
fn checked(resource_id: &str) -> ApiResult<()> {
    if crate::directory::valid_resource_id(resource_id) {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

/// Insertions per script, and the largest script, when committing to a server.
const BATCH_STATEMENTS: usize = 500;
const BATCH_BYTES: usize = 1024 * 1024;

/// An insertion with its values written into the SQL, for a script. `None` for any
/// other statement, or when a value cannot be written as a literal exactly.
fn statement_literal(statement: &ReplayStatement) -> Option<String> {
    if statement.kind != athleticstandard::store::replica::ChangeKind::Insert {
        return None;
    }
    let mut literals = Vec::with_capacity(statement.params.len());
    for value in &statement.params {
        literals.push(match value {
            SqlValue::Null => "NULL".to_string(),
            SqlValue::Integer(number) => number.to_string(),
            // Rust prints the shortest text that reads back as the same number.
            SqlValue::Real(number) if number.is_finite() => {
                let text = format!("{number:?}");
                if text.contains(['.', 'e', 'E']) {
                    text
                } else {
                    format!("{text}.0")
                }
            }
            SqlValue::Real(_) => return None,
            SqlValue::Text(text) if !text.contains('\0') => format!("'{}'", text.replace('\'', "''")),
            SqlValue::Text(_) => return None,
        });
    }
    // The statement is `INSERT … VALUES (?1, …, ?n)`; keep everything before the
    // values and write the values in, so no value's text is ever rewritten.
    let prefix = &statement.sql[..statement.sql.rfind("VALUES (")?];
    Some(format!("{prefix}VALUES ({})", literals.join(", ")))
}

/// A record whose storage is being deleted, with the record's lock held.
pub struct Deleting<'a> {
    storage: &'a Storage,
    resource_id: String,
    _guard: OwnedMutexGuard<()>,
}

impl Deleting<'_> {
    /// Delete the record's photos in the bucket, and give how many it named.
    /// Every photo the record names is listed first, with no limit. When the
    /// list cannot be read, nothing is deleted and the error comes back, so
    /// the database that lists the photos stays for a later try. When it is
    /// certain that the server holds no record, there is no list and no photo
    /// to delete. With folder storage, the photos are in the record's folder,
    /// which [`Deleting::delete_storage`] deletes.
    pub async fn delete_photos(&self) -> ApiResult<usize> {
        let Mode::Remote(remote) = &self.storage.mode else { return Ok(0) };
        if !remote.holds_record(&self.resource_id).await? {
            // No record is left to list photos from, or to keep them for.
            return Ok(0);
        }
        let names = remote.attachment_names(&self.resource_id).await?;
        for name in &names {
            remote.objects.delete(&ObjectStore::key(&self.resource_id, name)).await?;
        }
        Ok(names.len())
    }

    /// Delete the record's database and its files on this machine: the record
    /// folder or working copy, the `.replaced-…` and `.restoring` copies a
    /// restore or a move left beside it, its photo uploads, and its staged
    /// writes. A part that is gone already counts as deleted. On a libSQL
    /// server the host deletes the database it made; a database the operator
    /// made stays for the operator, and the answer says so. The copies
    /// `ath-host migrate` keeps are in the folder given with `--backup`, which
    /// the host does not know, so the operator deletes those. Backups go
    /// later, under the retention setting.
    pub async fn delete_storage(&self) -> ApiResult<DeletedStorage> {
        let storage = self.storage;
        let id = self.resource_id.as_str();
        let mut deleted = DeletedStorage::default();
        if let Mode::Remote(remote) = &storage.mode {
            remote.forget(id).await;
            let name = Remote::database_name(id);
            match &remote.servers {
                Servers::Libsql { provision, .. } => {
                    let provision = provision.clone();
                    deleted.left_on_server = !blocking_plain(move || delete_database(&provision, &name)).await?;
                }
                Servers::Local { directory } => {
                    for suffix in ["", "-wal", "-shm", "-journal"] {
                        remove_path(&directory.join(format!("{name}.sqlite{suffix}")))?;
                    }
                }
            }
        }
        for parent in [storage.data.join("athletes"), storage.data.join("working")] {
            let Ok(entries) = std::fs::read_dir(&parent) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let ours = name == id || name.starts_with(&format!("{id}."));
                if ours && remove_path(&entry.path())? {
                    deleted.copies += 1;
                }
            }
        }
        for folder in ["uploads", "writes"] {
            remove_path(&storage.staging().join(folder).join(id))?;
        }
        Ok(deleted)
    }
}

/// Remove a file or a folder. False when it was not there.
fn remove_path(path: &Path) -> ApiResult<bool> {
    let removed = match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => Err(error),
        Ok(metadata) if metadata.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
    };
    match removed {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ApiError::internal("deleting a record", error)),
    }
}

/// Every attachment record, deleted ones too, with the JSON of its current
/// revision, which is its data. Every SQL step has these columns, so a
/// database at an older step can be read too.
const ATTACHMENT_ROWS: &str = "SELECT records.record_id, record_revisions.record_json FROM records
     JOIN record_revisions ON record_revisions.record_id = records.record_id
      AND record_revisions.revision = records.current_revision
     WHERE records.record_type = 'attachment' ORDER BY records.record_id";

/// The stored file name of one attachment record, from its revision's JSON.
fn stored_attachment_name(record_id: &str, record_json: &str) -> athleticstandard::Result<String> {
    let data = athleticstandard::json::parse(record_json)?;
    match athleticstandard::model::RecordData::decode(athleticstandard::model::RecordType::Attachment, &data)? {
        athleticstandard::model::RecordData::Attachment(data) => {
            Ok(athleticstandard::files::attachments::stored_attachment_name(record_id, &data))
        }
        _ => Err(athleticstandard::Error::other("an attachment record holds other data")),
    }
}

/// The stored file name of every attachment the record names, deleted ones
/// too, with no limit, so a download reaches each one.
pub fn attachment_names(store: &Store) -> athleticstandard::Result<Vec<String>> {
    let mut names = Vec::new();
    store.each_current_record(Some(athleticstandard::model::RecordType::Attachment), true, |record| {
        if let athleticstandard::model::RecordData::Attachment(data) = &record.data {
            names.push(athleticstandard::files::attachments::stored_attachment_name(&record.record_id, data));
        }
        Ok(())
    })?;
    Ok(names)
}

/// What deleting a record's storage did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeletedStorage {
    /// Folders and files removed on this machine: the record and its copies.
    pub copies: usize,
    /// True when the database is on a libSQL server the operator set up, so the
    /// operator deletes it there.
    pub left_on_server: bool,
}

/// Whether one database is on the server. False only when the provider says
/// it is not there: Turso's Platform API or the libSQL admin address answers
/// 404, as it does when deleting a database that is gone. A database the
/// operator makes cannot be asked about, so its answer is true: the server
/// makes it when it is first addressed. Runs on a blocking thread.
fn database_exists(provision: &Provision, name: &str) -> Result<bool, String> {
    let response = match provision {
        Provision::Existing => return Ok(true),
        Provision::Turso { organization, platform_token_env, .. } => {
            let token = Config::secret(platform_token_env)?;
            ureq::get(&format!("https://api.turso.tech/v1/organizations/{organization}/databases/{name}"))
                .set("Authorization", &format!("Bearer {token}"))
                .timeout(Duration::from_secs(60))
                .call()
        }
        Provision::SqldAdmin { admin_url } => {
            ureq::get(&format!("{}/v1/namespaces/{name}/stats", admin_url.trim_end_matches('/')))
                .timeout(Duration::from_secs(60))
                .call()
        }
    };
    match response {
        Ok(_) => Ok(true),
        Err(ureq::Error::Status(404, _)) => Ok(false),
        Err(error) => Err(format!("the server did not say whether the database is there: {error}")),
    }
}

/// Delete one database the host provisioned. False when the operator made it,
/// so the host cannot. Runs on a blocking thread.
fn delete_database(provision: &Provision, name: &str) -> Result<bool, String> {
    match provision {
        Provision::Existing => Ok(false),
        Provision::Turso { organization, platform_token_env, .. } => {
            let token = Config::secret(platform_token_env)?;
            let response =
                ureq::delete(&format!("https://api.turso.tech/v1/organizations/{organization}/databases/{name}"))
                    .set("Authorization", &format!("Bearer {token}"))
                    .timeout(Duration::from_secs(60))
                    .call();
            match response {
                Ok(_) | Err(ureq::Error::Status(404, _)) => Ok(true),
                Err(error) => Err(format!("Turso did not delete the database: {error}")),
            }
        }
        Provision::SqldAdmin { admin_url } => {
            let response = ureq::delete(&format!("{}/v1/namespaces/{name}", admin_url.trim_end_matches('/')))
                .timeout(Duration::from_secs(60))
                .call();
            match response {
                Ok(_) | Err(ureq::Error::Status(404, _)) => Ok(true),
                Err(error) => Err(format!("the libSQL server did not delete the namespace: {error}")),
            }
        }
    }
}

/// Create one database on the server. Runs on a blocking thread.
fn provision_database(provision: &Provision, name: &str) -> Result<(), String> {
    match provision {
        Provision::Existing => Ok(()),
        Provision::Turso { organization, group, platform_token_env } => {
            let token = Config::secret(platform_token_env)?;
            let response = ureq::post(&format!("https://api.turso.tech/v1/organizations/{organization}/databases"))
                .set("Authorization", &format!("Bearer {token}"))
                .timeout(Duration::from_secs(60))
                .send_json(serde_json::json!({ "name": name, "group": group }));
            match response {
                Ok(_) | Err(ureq::Error::Status(409, _)) => Ok(()),
                Err(error) => Err(format!("Turso did not create the database: {error}")),
            }
        }
        Provision::SqldAdmin { admin_url } => {
            let response = ureq::post(&format!("{}/v1/namespaces/{name}/create", admin_url.trim_end_matches('/')))
                .timeout(Duration::from_secs(60))
                .send_json(serde_json::json!({}));
            match response {
                Ok(_) | Err(ureq::Error::Status(409, _)) => Ok(()),
                Err(error) => Err(format!("the libSQL server did not create the namespace: {error}")),
            }
        }
    }
}

fn file_names(folder: &Path) -> BTreeSet<String> {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().is_file())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Run plain work that gives an error as text on a blocking thread.
async fn blocking_plain<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ApiError::internal("a worker thread", error))?
        .map_err(|error| ApiError::internal("deleting a record", error))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> athleticstandard::Result<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ApiError::internal("a worker thread", error))?
        .map_err(ApiError::from)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};

    use super::*;

    /// A stand-in libSQL admin address that answers one request with
    /// `status`, and gives the request line it got.
    fn admin_answering(status: u16) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (asked, received) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap() <= 2 {
                    break;
                }
            }
            asked.send(line.trim().to_string()).unwrap();
            let answer = format!("HTTP/1.1 {status} Answer\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}");
            (&stream).write_all(answer.as_bytes()).unwrap();
        });
        (address, received)
    }

    /// The admin address says whether a database is there. Only a 404 means
    /// it is not; an error means the host does not know.
    #[test]
    fn the_admin_address_says_whether_a_database_is_there() {
        for (status, answer) in [(200, Some(true)), (404, Some(false)), (503, None)] {
            let (admin_url, asked) = admin_answering(status);
            let found = database_exists(&Provision::SqldAdmin { admin_url }, "ath-0123");
            assert_eq!(found.ok(), answer, "{status}");
            assert_eq!(asked.recv().unwrap(), "GET /v1/namespaces/ath-0123/stats HTTP/1.1");
        }
        assert_eq!(
            database_exists(&Provision::Existing, "ath-0123"),
            Ok(true),
            "the operator's database is not asked about"
        );
    }
}
