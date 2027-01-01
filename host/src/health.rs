//! `/v1/health` and `/v1/ready`, for a service manager, a container platform, or
//! a load balancer (spec section 15.4).
//!
//! `/v1/health` says only that the process is up and answers. `/v1/ready` also
//! checks that the host can read its directory, can write where it keeps
//! records, and can read the sign-in provider's signing keys, and answers 503
//! when it cannot. With libSQL storage, the storage check shows that the
//! directory's libSQL server answers and that the host can write its working
//! copies. It does not reach each record's database or the bucket, because
//! that would name a record, or cost a write to the bucket on every check.
//! Neither route needs a sign-in, and neither names a path, an address, or a
//! record.

use std::path::Path;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::api::Shared;
use crate::config::StorageConfig;
use crate::shapes::{Health, Ready, ReadyCheck};

/// `GET /v1/health`: the process is up.
pub(crate) async fn health() -> Json<Health> {
    Json(Health { status: "ok".to_string(), version: crate::version().to_string() })
}

fn check(name: &str, outcome: Result<(), &str>) -> ReadyCheck {
    ReadyCheck { name: name.to_string(), ok: outcome.is_ok(), problem: outcome.err().map(str::to_string) }
}

/// The name of one check's file. Each check has its own, so two checks at
/// once never remove each other's file.
fn probe_name() -> String {
    format!(".ath-host-ready-{}", uuid::Uuid::new_v4().simple())
}

/// Write a small file in `folder` and remove it again. The file is removed
/// even when writing it failed partway.
fn write_and_remove(folder: &Path) -> std::io::Result<()> {
    let probe = folder.join(probe_name());
    let written = std::fs::write(&probe, b"ready");
    let removed = std::fs::remove_file(&probe);
    written.and(removed)
}

/// `GET /v1/ready`: the host can serve requests now. 503 with the same body
/// when a check fails.
pub(crate) async fn ready(State(state): State<Shared>) -> Response {
    let directory = state.directory.step().await.map(|_| ()).map_err(|_| "The host cannot read its directory.");
    let data = &state.config.data_directory;
    let storage = match &state.config.storage {
        // Each record is a file in the athletes folder.
        StorageConfig::Directory => {
            write_and_remove(&data.join("athletes")).map_err(|_| "The host cannot write to its data folder.")
        }
        // The libSQL server that holds the directory answers, and the host can
        // write the working copies. The host makes their folder as it needs it.
        StorageConfig::Libsql { .. } | StorageConfig::LocalServer { .. } => {
            directory.map_err(|_| "The host cannot reach its libSQL server.").and_then(|()| {
                let working = data.join("working");
                std::fs::create_dir_all(&working)
                    .and_then(|()| write_and_remove(&working))
                    .map_err(|_| "The host cannot write its working copies to its data folder.")
            })
        }
    };
    let sign_in =
        state.verifier.reachable().await.map_err(|_| "The host cannot read the sign-in provider's signing keys.");
    let checks = vec![check("directory", directory), check("storage", storage), check("sign_in", sign_in)];
    let ready = checks.iter().all(|check| check.ok);
    let status = if ready { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (status, Json(Ready { ready, checks })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_check_writes_a_file_of_its_own() {
        let names: std::collections::HashSet<String> = (0..100).map(|_| probe_name()).collect();
        assert_eq!(names.len(), 100);
        assert!(names.iter().all(|name| name.starts_with(".ath-host-ready-")));
    }
}
