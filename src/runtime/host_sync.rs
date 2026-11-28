//! A local copy of a record on a host (D313).
//!
//! `connect` downloads the complete record into a new local database. `sync`
//! then keeps it in step: it asks the host what changed, merges those records,
//! and sends the records changed here, all as partial packages
//! (`package::sync`). Between syncs the local copy is an ordinary database, so
//! every `ath` command works on it offline.
//!
//! What the copy needs to know about the host is in `<database>.host.json`
//! beside it: the host's address, the athlete ID, the database ID, and the two
//! revisions the last sync reached. It holds no secret; the caller passes the
//! access token. A record changed on both copies is held until the person
//! chooses with `resolve`; its package waits in `held/` beside the database.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::package::sync::{merge_changes, records_changed_since, resolve_held, Keep, OnConflict};
use crate::package::{apply_package_import, export_package, preview_package_import, zipped, ExportOptions};
use crate::store::{CreateOptions, OpenOptions, Store};

/// What the local copy knows about its host. Saved beside the database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostConnection {
    pub host_url: String,
    pub athlete_id: String,
    /// The database ID of the record, so the copy is recognised as the same
    /// record wherever it moves (D256).
    pub database_id: String,
    /// The host's database revision the copy last received.
    pub received_revision: u64,
    /// The local database revision at the end of the last sync. Local changes
    /// after it have not been sent.
    pub local_revision: u64,
    /// The sign-in provider and app this connection used, for the next sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Packages holding records changed on both copies, waiting for a choice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<HeldPackage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeldPackage {
    /// The package folder, relative to the database's folder.
    pub package: String,
    pub records: Vec<String>,
}

/// The file that holds a database's host connection.
pub fn connection_file(database: &Path) -> PathBuf {
    PathBuf::from(format!("{}.host.json", database.display()))
}

pub fn read_connection(database: &Path) -> Result<HostConnection> {
    let path = connection_file(database);
    let text = std::fs::read_to_string(&path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Error::refused(format!(
            "{} is not connected to a host. Connect it with ath host connect",
            database.display()
        )),
        _ => error.into(),
    })?;
    serde_json::from_str(&text).map_err(|error| Error::other(format!("{} is not readable: {error}", path.display())))
}

fn write_connection(database: &Path, connection: &HostConnection) -> Result<()> {
    let text = serde_json::to_string_pretty(connection).map_err(|error| Error::other(error.to_string()))?;
    crate::files::durable::write_owner_only_durable(&connection_file(database), format!("{text}\n").as_bytes())?;
    Ok(())
}

/// Response headers as lowercase names and their values.
pub(crate) type Headers = Vec<(String, String)>;

/// A host client with one access token.
pub struct Host {
    agent: ureq::Agent,
    base: String,
    token: String,
}

fn host_error(error: ureq::Error, what: &str) -> Error {
    match error {
        ureq::Error::Status(401, _) => Error::refused(format!(
            "The host did not accept the sign-in while {what}. Sign in again with ath host connect"
        )),
        ureq::Error::Status(status, response) => {
            let body = response.into_string().unwrap_or_default();
            let message = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|value| value["error"]["message"].as_str().map(str::to_string))
                .unwrap_or(body);
            let message = format!("The host refused {what} ({status}): {message}");
            if status == 409 {
                Error::stale(message)
            } else {
                Error::refused(message)
            }
        }
        ureq::Error::Transport(transport) => Error::other(format!(
            "Could not reach the host while {what}: {transport}. The local copy still works offline"
        )),
    }
}

impl Host {
    pub fn new(base: &str, token: &str) -> Host {
        Host {
            agent: ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(20)).build(),
            base: base.trim_end_matches('/').to_string(),
            token: token.to_string(),
        }
    }

    fn get(&self, path: &str, what: &str) -> Result<ureq::Response> {
        self.agent
            .get(&format!("{}{path}", self.base))
            .set("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|error| host_error(error, what))
    }

    /// The body and headers of a GET, for the test kit.
    pub(crate) fn get_with_headers(&self, path: &str, what: &str) -> Result<(Vec<u8>, Headers)> {
        let response = self.get(path, what)?;
        let headers = response
            .headers_names()
            .into_iter()
            .filter_map(|name| response.header(&name).map(|value| (name.to_ascii_lowercase(), value.to_string())))
            .collect();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes)?;
        Ok((bytes, headers))
    }

    pub(crate) fn post_json(
        &self,
        path: &str,
        body: &serde_json::Value,
        key: &str,
        what: &str,
    ) -> Result<serde_json::Value> {
        self.agent
            .post(&format!("{}{path}", self.base))
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Idempotency-Key", key)
            .send_json(body.clone())
            .map_err(|error| host_error(error, what))?
            .into_json()
            .map_err(|error| Error::other(format!("The host's answer is not JSON: {error}")))
    }

    pub(crate) fn get_json(&self, path: &str, what: &str) -> Result<serde_json::Value> {
        self.get(path, what)?
            .into_json()
            .map_err(|error| Error::other(format!("The host's answer is not JSON: {error}")))
    }

    pub(crate) fn get_bytes(&self, path: &str, what: &str) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut self.get(path, what)?.into_reader(), &mut bytes)?;
        Ok(bytes)
    }

    fn post_zip(&self, path: &str, bytes: &[u8], what: &str) -> Result<serde_json::Value> {
        self.agent
            .post(&format!("{}{path}", self.base))
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Content-Type", "application/zip")
            .send_bytes(bytes)
            .map_err(|error| host_error(error, what))?
            .into_json()
            .map_err(|error| Error::other(format!("The host's answer is not JSON: {error}")))
    }
}

/// A private folder beside the database for one download or upload.
fn work_folder(database: &Path, name: &str) -> Result<PathBuf> {
    let folder =
        crate::files::durable::parent_of(database).join(format!(".ath-host-{name}-{}", uuid::Uuid::now_v7().simple()));
    crate::files::create_private_dir_all(&folder)?;
    Ok(folder)
}

/// The record to use: the one named, which the person must own, or the only
/// one they own.
pub fn owned_record(host: &Host, athlete_id: Option<&str>) -> Result<String> {
    let me = host.get_json("/v1/me", "reading who you are")?;
    let owned: Vec<String> = me["athletes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|athlete| athlete.as_str().map(str::to_string))
        .collect();
    Ok(match athlete_id {
        Some(id) if owned.iter().any(|owned| owned == id) => id.to_string(),
        Some(id) => return Err(Error::refused(format!("You do not own record {id} on this host"))),
        None if owned.len() == 1 => owned[0].clone(),
        None if owned.is_empty() => return Err(Error::refused("You own no record on this host")),
        None => {
            return Err(Error::refused(format!(
                "You own {} records on this host. Name one with --athlete: {}",
                owned.len(),
                owned.join(", ")
            )))
        }
    })
}

/// What `connect` did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Connected {
    pub database: String,
    pub athlete_id: String,
    pub database_id: String,
    pub database_revision: u64,
    pub record_count: u64,
}

/// Download the complete record into a new local database at `database`.
/// `athlete_id` may be left out when the person owns exactly one record.
pub fn connect(
    host: &Host,
    athlete_id: Option<&str>,
    database: &Path,
    issuer: Option<&str>,
    client_id: Option<&str>,
) -> Result<Connected> {
    if database.exists() {
        return Err(Error::refused(format!(
            "{} already exists. Connect to a new file, so no local record is replaced",
            database.display()
        )));
    }
    let athlete_id = owned_record(host, athlete_id)?;
    let zip = host.get_bytes(&format!("/v1/athletes/{athlete_id}/export"), "downloading the record")?;
    let folder = work_folder(database, "download")?;
    let result = (|| {
        zipped::unpack(&zip, &folder.join("package")).map_err(Error::other)?;
        if let Some(parent) = database.parent() {
            crate::files::create_private_dir_all(parent)?;
        }
        let mut store = Store::create(database, CreateOptions::default())?;
        let preview = preview_package_import(&store, &folder.join("package"))?;
        apply_package_import(&mut store, &preview, &[])?;
        drop(store);
        let store = Store::open(database, OpenOptions::default())?;
        let connection = HostConnection {
            host_url: host.base.clone(),
            athlete_id: athlete_id.clone(),
            database_id: store.metadata().database_id.clone(),
            received_revision: preview.source_database_revision,
            local_revision: store.database_revision()?,
            issuer: issuer.map(str::to_string),
            client_id: client_id.map(str::to_string),
            held: Vec::new(),
        };
        write_connection(database, &connection)?;
        Ok(Connected {
            database: database.display().to_string(),
            athlete_id: athlete_id.clone(),
            database_id: connection.database_id,
            database_revision: connection.local_revision,
            record_count: preview.new_record_count,
        })
    })();
    let _ = std::fs::remove_dir_all(&folder);
    result
}

/// What `sync` did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SyncReport {
    /// Records the host had changed that the copy took.
    pub received: u64,
    /// Records sent to the host.
    pub sent: u64,
    pub deleted: Vec<String>,
    pub erased: Vec<String>,
    /// Records changed on both copies, waiting for `ath host resolve`.
    pub held: Vec<String>,
    /// True when the host had changed again while the copy was sending, so the
    /// next sync receives those changes.
    pub host_moved_on: bool,
}

fn open(database: &Path) -> Result<Store> {
    Store::open(database, OpenOptions::default())
}

/// Receive the host's changes, then send this copy's.
pub fn sync(host: &Host, database: &Path) -> Result<SyncReport> {
    let mut connection = read_connection(database)?;
    let mut store = open(database)?;
    if store.metadata().database_id != connection.database_id {
        return Err(Error::refused("This database is not the record the host connection names"));
    }
    let held: BTreeSet<String> = connection.held.iter().flat_map(|held| held.records.iter().cloned()).collect();
    // What changed here since the last sync, before anything is received.
    let unsent = match records_changed_since(&store, connection.local_revision)? {
        Some(records) => records,
        // The log no longer reaches back: send every record. The host keeps
        // what it already has.
        None => {
            let mut statement = store
                .connection()
                .prepare("SELECT record_id FROM records UNION SELECT record_id FROM record_erasure_markers")?;
            let ids = statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<BTreeSet<String>>>()?;
            ids
        }
    };
    let mut report = SyncReport::default();
    let athlete = connection.athlete_id.clone();

    // 1. Receive.
    let since = connection.received_revision;
    let changes = host.get_json(&format!("/v1/athletes/{athlete}/changes?since={since}"), "listing changes")?;
    let to = changes["to"].as_u64().ok_or_else(|| Error::other("The host's change list has no `to`"))?;
    let complete = changes["complete"].as_bool().unwrap_or(false);
    let any = changes["changes"].as_array().is_some_and(|changes| !changes.is_empty());
    if any || !complete {
        let path = if complete {
            format!("/v1/athletes/{athlete}/export?since={since}")
        } else {
            format!("/v1/athletes/{athlete}/export")
        };
        let zip = host.get_bytes(&path, "downloading changes")?;
        let folder = work_folder(database, "received")?;
        let package = folder.join("package");
        let merged = zipped::unpack(&zip, &package)
            .map_err(Error::other)
            .and_then(|_| merge_changes(&mut store, &package, &OnConflict::Hold));
        let merged = match merged {
            Ok(merged) => merged,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(error);
            }
        };
        report.received = merged.added + merged.changed + merged.deleted.len() as u64 + merged.erased.len() as u64;
        report.deleted.extend(merged.deleted);
        report.erased.extend(merged.erased);
        if merged.conflicts.is_empty() {
            let _ = std::fs::remove_dir_all(&folder);
        } else {
            // Keep the package until the person chooses.
            let base = crate::files::durable::parent_of(database);
            let kept = base.join("held").join(uuid::Uuid::now_v7().simple().to_string());
            crate::files::create_private_dir_all(kept.parent().expect("held folder"))?;
            std::fs::rename(&folder, &kept)?;
            let relative = kept.strip_prefix(&base).unwrap_or(&kept).join("package");
            connection
                .held
                .push(HeldPackage { package: relative.display().to_string(), records: merged.conflicts.clone() });
            report.held.extend(merged.conflicts);
        }
    }
    connection.received_revision = to;

    // 2. Send what changed here, except records waiting for a choice.
    let held_now: BTreeSet<String> =
        held.into_iter().chain(connection.held.iter().flat_map(|held| held.records.iter().cloned())).collect();
    let to_send: BTreeSet<String> = unsent.difference(&held_now).cloned().collect();
    if !to_send.is_empty() {
        let folder = work_folder(database, "send")?;
        let sent = (|| {
            export_package(
                &store,
                &folder.join("package"),
                &ExportOptions { records: Some(to_send.clone()), ..Default::default() },
            )?;
            let zip = zipped::pack(&folder.join("package")).map_err(Error::other)?;
            host.post_zip(&format!("/v1/athletes/{athlete}/merge"), &zip, "taking this copy's changes")
        })();
        let _ = std::fs::remove_dir_all(&folder);
        let result = sent?;
        report.sent = to_send.len() as u64;
        let from = result["from_revision"].as_u64();
        let after = result["database_revision"].as_u64();
        match (from, after) {
            (Some(from), Some(after)) if from == connection.received_revision => connection.received_revision = after,
            _ => report.host_moved_on = true,
        }
    }
    connection.local_revision = store.database_revision()?;
    write_connection(database, &connection)?;
    Ok(report)
}

/// Settle a record held by `sync`: keep the host's version, or keep the host's
/// history with this copy's version on top. The next sync sends the result.
pub fn resolve(database: &Path, record_id: &str, keep: Keep) -> Result<()> {
    let mut connection = read_connection(database)?;
    let position = connection
        .held
        .iter()
        .position(|held| held.records.iter().any(|id| id == record_id))
        .ok_or_else(|| Error::refused(format!("Record {record_id} is not waiting for a choice")))?;
    let base = crate::files::durable::parent_of(database);
    let package = base.join(&connection.held[position].package);
    let mut store = open(database)?;
    resolve_held(&mut store, &package, record_id, keep)?;
    let held = &mut connection.held[position];
    held.records.retain(|id| id != record_id);
    if held.records.is_empty() {
        let folder = package.parent().map(Path::to_path_buf).unwrap_or(package.clone());
        connection.held.remove(position);
        let _ = std::fs::remove_dir_all(folder);
    }
    write_connection(database, &connection)
}

/// The connection and what waits to be sent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HostStatus {
    pub host_url: String,
    pub athlete_id: String,
    pub database_id: String,
    pub received_revision: u64,
    /// Records changed here since the last sync.
    pub unsent: u64,
    pub held: Vec<String>,
}

pub fn status(database: &Path) -> Result<HostStatus> {
    let connection = read_connection(database)?;
    let store = Store::open(database, OpenOptions { read_only: true, allow_outdated_schema: false })?;
    let unsent = records_changed_since(&store, connection.local_revision)?.map_or(0, |records| records.len() as u64);
    Ok(HostStatus {
        host_url: connection.host_url.clone(),
        athlete_id: connection.athlete_id.clone(),
        database_id: connection.database_id.clone(),
        received_revision: connection.received_revision,
        unsent,
        held: connection.held.iter().flat_map(|held| held.records.iter().cloned()).collect(),
    })
}
