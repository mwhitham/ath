//! The host test kit (D314): does a host let the owner take the complete record
//! away, in the standard export format, at any time?
//!
//! Any host that says it stores Athletic Standard records must pass it, whoever
//! built the host. It talks to the host through the export route of host API
//! version 1 (`schema/3.0.0/host-api.json`) with the owner's access token, and
//! checks what it downloads with the same code `ath` uses to restore a package.
//! It reads only, unless `write` is set: then it writes one athlete report and
//! checks that the next export holds it. Use a test record for that.

use std::path::Path;

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::host_sync::Host;
use crate::error::{Error, Result};
use crate::package::{apply_package_import, load_package, preview_package_import, zipped, MANIFEST_DOCUMENT};
use crate::store::{CreateOptions, Store};

/// One check and what it found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KitCheck {
    pub name: &'static str,
    /// What the check asks, in a sentence.
    pub question: &'static str,
    pub passed: bool,
    /// False for a check D314 does not require, such as sync support.
    pub required: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KitReport {
    pub host_url: String,
    pub athlete_id: String,
    /// True when every required check passed.
    pub passed: bool,
    pub checks: Vec<KitCheck>,
}

struct Checks(Vec<KitCheck>);

impl Checks {
    fn record(&mut self, name: &'static str, question: &'static str, required: bool, outcome: Result<String>) -> bool {
        let (passed, detail) = match outcome {
            Ok(detail) => (true, detail),
            Err(error) => (false, error.to_string()),
        };
        self.0.push(KitCheck { name, question, passed, required, detail });
        passed
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A downloaded export, unpacked into `folder`.
struct Download {
    manifest_sha256: String,
    header_digest: Option<String>,
    content_type: Option<String>,
    package: std::path::PathBuf,
}

fn download(host: &Host, athlete: &str, folder: &Path, name: &str) -> Result<Download> {
    let (bytes, headers) =
        host.get_with_headers(&format!("/v1/athletes/{athlete}/export"), "downloading the export")?;
    let header = |name: &str| headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone());
    let package = folder.join(name);
    zipped::unpack(&bytes, &package)
        .map_err(|error| Error::refused(format!("The export is not a readable zip: {error}")))?;
    let manifest = std::fs::read(package.join(MANIFEST_DOCUMENT))
        .map_err(|_| Error::refused(format!("The export has no {MANIFEST_DOCUMENT}")))?;
    Ok(Download {
        manifest_sha256: hex(&Sha256::digest(&manifest)),
        header_digest: header("x-manifest-digest"),
        content_type: header("content-type"),
        package,
    })
}

/// Run the kit against one record.
pub fn run(host: &Host, host_url: &str, athlete: &str, write: bool, folder: &Path) -> Result<KitReport> {
    let mut checks = Checks(Vec::new());
    let required = true;

    let first = download(host, athlete, folder, "first");
    checks.record(
        "export_downloads",
        "Does the owner's export route answer with a zip?",
        required,
        first
            .as_ref()
            .map(|download| format!("content type {}", download.content_type.as_deref().unwrap_or("not given")))
            .map_err(clone_error),
    );
    let Ok(first) = first else {
        return Ok(finish(host_url, athlete, checks));
    };

    let loaded = load_package(&first.package);
    checks.record(
        "export_is_a_complete_package",
        "Is the export a complete Athletic Standard package that passes every check of the format?",
        required,
        loaded.as_ref().map_err(clone_error).and_then(|loaded| {
            if loaded.partial {
                Err(Error::refused("The export says it is partial; the owner's export must hold the whole record"))
            } else {
                Ok(format!(
                    "version {}, database {}, revision {}, {} records",
                    loaded.athleticstandard_version,
                    loaded.database_id,
                    loaded.database_revision,
                    loaded.records.len() as u64 + loaded.sample_count()
                ))
            }
        }),
    );
    checks.record(
        "manifest_digest",
        "Does the x-manifest-digest header name the SHA-256 of the export's manifest?",
        required,
        match &first.header_digest {
            Some(digest) if *digest == first.manifest_sha256 => Ok(digest.clone()),
            Some(digest) => Err(Error::refused(format!(
                "the header says {digest}; the manifest's SHA-256 is {}",
                first.manifest_sha256
            ))),
            None => Err(Error::refused("the answer has no x-manifest-digest header")),
        },
    );

    let database = folder.join("restored").join("athlete.ath.sqlite");
    let restored = (|| -> Result<(u64, bool)> {
        crate::files::create_private_dir_all(database.parent().expect("restore folder"))?;
        let mut store = Store::create(&database, CreateOptions::default())?;
        let preview = preview_package_import(&store, &first.package)?;
        if !preview.restore {
            return Err(Error::refused("the export could not fill an empty database"));
        }
        apply_package_import(&mut store, &preview, &[])?;
        drop(store);
        let store = Store::open(&database, Default::default())?;
        let report = crate::store::check::check_database(&store)?;
        Ok((preview.new_record_count, report.valid))
    })();
    let restored_ok = checks.record(
        "export_restores",
        "Does the export restore into an empty database that passes ath check?",
        required,
        restored.and_then(|(count, valid)| {
            if valid {
                Ok(format!("{count} records restored; the database check passed"))
            } else {
                Err(Error::refused("the restored database did not pass the database check"))
            }
        }),
    );

    if let Ok(loaded) = &loaded {
        let listed = (|| -> Result<String> {
            let changes = host.get_json(&format!("/v1/athletes/{athlete}/changes?since=0"), "listing changes")?;
            if changes["complete"].as_bool() != Some(true) {
                return Ok(
                    "the host's change list does not reach back to the start, so only the revision was compared".into(),
                );
            }
            let to = changes["to"].as_u64().unwrap_or(0);
            if loaded.database_revision < to {
                return Err(Error::refused(format!(
                    "the export is at database revision {}, older than the change list's {to}",
                    loaded.database_revision
                )));
            }
            if !restored_ok {
                return Err(Error::refused("the export did not restore, so its records could not be compared"));
            }
            // The restored database holds every record, samples from series
            // files included, and the markers of erased ones.
            let store =
                Store::open(&database, crate::store::OpenOptions { read_only: true, allow_outdated_schema: false })?;
            let mut statement = store.connection().prepare(
                "SELECT EXISTS (SELECT 1 FROM records WHERE record_id = ?1)
                     OR EXISTS (SELECT 1 FROM record_erasure_markers WHERE record_id = ?1)",
            )?;
            let mut missing = Vec::new();
            for id in
                changes["changes"].as_array().into_iter().flatten().filter_map(|change| change["record_id"].as_str())
            {
                let present: bool = statement.query_row([id], |row| row.get(0))?;
                if !present {
                    missing.push(id.to_string());
                }
            }
            if !missing.is_empty() {
                return Err(Error::refused(format!(
                    "{} records the change list names are not in the export, such as {}",
                    missing.len(),
                    missing[0]
                )));
            }
            Ok(format!("every record the change list names up to revision {to} is in the export"))
        })();
        checks.record(
            "export_holds_every_listed_record",
            "Does the export hold every record the host's change list names?",
            required,
            listed,
        );
    }

    let second = download(host, athlete, folder, "second");
    checks.record(
        "export_is_repeatable",
        "Does a second export of the same revision give the same manifest?",
        required,
        second.and_then(|second| {
            let revision = |download: &Download| load_package(&download.package).map(|loaded| loaded.database_revision);
            let (one, two) = (revision(&first)?, revision(&second)?);
            if one != two {
                Ok(format!(
                    "the record changed between the downloads ({one} to {two}), so the manifests were not compared"
                ))
            } else if second.manifest_sha256 == first.manifest_sha256 {
                Ok(format!("both manifests are {}", first.manifest_sha256))
            } else {
                Err(Error::refused("two exports of the same revision have different manifests"))
            }
        }),
    );

    if write {
        let written = (|| -> Result<String> {
            let note = format!("Written by the Athletic Standard host test kit at {}.", crate::model::time::now_utc());
            let data = serde_json::json!({
                "report_type": "note",
                "reported_at": crate::model::time::now_utc(),
                "input_reported_at": { "timestamp_missing_reason": "not_applicable", "utc_offset_missing_reason": "not_applicable" },
                "reported_via": "text",
                "note": note,
            });
            let answer = host.post_json(
                &format!("/v1/athletes/{athlete}/records"),
                &serde_json::json!({ "record_type": "athlete_report", "data": data }),
                &format!("test-kit-{}", uuid::Uuid::now_v7().simple()),
                "writing the test kit's note",
            )?;
            let record_id = answer["records"][0]["record_id"]
                .as_str()
                .ok_or_else(|| Error::refused("the write answer names no record"))?
                .to_string();
            let after = download(host, athlete, folder, "after-write")?;
            let loaded = load_package(&after.package)?;
            if loaded.records.iter().any(|record| record.record_id == record_id) {
                Ok(format!("record {record_id} was in the export made right after it was written"))
            } else {
                Err(Error::refused(format!("record {record_id} was written but is not in the next export")))
            }
        })();
        checks.record(
            "export_after_a_write",
            "Does an export made right after a write hold that write?",
            required,
            written,
        );
    }

    let partial = (|| -> Result<String> {
        let revision = load_package(&first.package)?.database_revision;
        let (bytes, _) =
            host.get_with_headers(&format!("/v1/athletes/{athlete}/export?since={revision}"), "downloading changes")?;
        let package = folder.join("partial");
        zipped::unpack(&bytes, &package).map_err(Error::other)?;
        if load_package(&package)?.partial {
            Ok("the host sends partial packages, so ath host sync works with it".into())
        } else {
            Err(Error::refused("the export with since is not marked partial"))
        }
    })();
    checks.record(
        "sync_support",
        "Optional: does the host send the partial packages ath host sync uses?",
        false,
        partial,
    );
    Ok(finish(host_url, athlete, checks))
}

fn clone_error(error: &Error) -> Error {
    Error::refused(error.to_string())
}

fn finish(host_url: &str, athlete: &str, checks: Checks) -> KitReport {
    let passed = checks.0.iter().all(|check| check.passed || !check.required);
    KitReport { host_url: host_url.to_string(), athlete_id: athlete.to_string(), passed, checks: checks.0 }
}
