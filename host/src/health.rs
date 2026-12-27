//! `/v1/health` and `/v1/ready`, for a service manager, a container platform, or
//! a load balancer (spec section 15.4).
//!
//! `/v1/health` says only that the process is up and answers. `/v1/ready` also
//! checks that the host can reach its directory and storage and the sign-in
//! provider's signing keys, and answers 503 when it cannot. Neither needs a
//! sign-in, and neither names a path, an address, or a record.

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

/// `GET /v1/ready`: the host can serve requests now. 503 with the same body
/// when a check fails.
pub(crate) async fn ready(State(state): State<Shared>) -> Response {
    let directory = state.directory.step().await.map(|_| ()).map_err(|_| "The host cannot read its directory.");
    let storage = match &state.config.storage {
        // A record file is written beside the others.
        StorageConfig::Directory => {
            let probe = state.config.data_directory.join(".ath-host-ready");
            std::fs::write(&probe, b"ready")
                .and_then(|()| std::fs::remove_file(&probe))
                .map_err(|_| "The host cannot write to its data folder.")
        }
        // The records live on the same libSQL server as the directory.
        StorageConfig::Libsql { .. } | StorageConfig::LocalServer { .. } => {
            directory.map_err(|_| "The host cannot reach its libSQL server.")
        }
    };
    let sign_in =
        state.verifier.reachable().await.map_err(|_| "The host cannot read the sign-in provider's signing keys.");
    let checks = vec![check("directory", directory), check("storage", storage), check("sign_in", sign_in)];
    let ready = checks.iter().all(|check| check.ok);
    let status = if ready { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (status, Json(Ready { ready, checks })).into_response()
}
