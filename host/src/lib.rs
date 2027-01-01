//! `ath-host`: an optional program that serves many athletes' Athletic Standard records
//! over HTTPS (build-history/v2.1.3/spec.md). Every record operation goes through the
//! Athletic Standard library. The host adds sign-in, grants, receipts, and storage.

pub mod access_routes;
pub mod api;
pub mod auth;
pub mod backup;
pub mod config;
pub mod connector;
pub mod db;
pub mod description;
pub mod directory;
pub mod error;
pub mod health;
pub mod limits;
pub mod moves;
pub mod objects;
pub mod operations;
pub mod package_zip;
pub mod report;
pub mod shapes;
pub mod storage;

use std::sync::Arc;

use crate::api::AppState;
use crate::config::{Config, StorageConfig};
use crate::db::Db;
use crate::directory::Directory;

/// The software version `ath-host --version` prints. The record format
/// version is in `/v1/capabilities` (D366).
pub fn version() -> &'static str {
    athleticstandard::model::package::SOFTWARE_VERSION
}

/// Open the directory the configuration names.
pub async fn open_directory(config: &Config) -> Result<Directory, String> {
    std::fs::create_dir_all(&config.data_directory)
        .map_err(|error| format!("cannot create the data folder: {error}"))?;
    owner_only(&config.data_directory, 0o700)?;
    let db = match &config.storage {
        StorageConfig::Libsql { directory_url, token_env, .. } => {
            Db::open_remote(directory_url, &Config::secret(token_env)?).await.map_err(|error| error.to_string())?
        }
        StorageConfig::Directory => {
            let path = config.data_directory.join("host.sqlite");
            let db = Db::open_local(&path).map_err(|error| error.to_string())?;
            owner_only(&path, 0o600)?;
            db
        }
        // Host copies that share athletes' databases share the directory too.
        StorageConfig::LocalServer { directory, .. } => {
            std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
            Db::open_local(&directory.join("host-directory.sqlite")).map_err(|error| error.to_string())?
        }
    };
    Directory::open(db).await.map_err(|error| error.to_string())
}

/// Everything a running host needs.
pub async fn state(config: Config) -> Result<Arc<AppState>, String> {
    connector::check_config(&config)?;
    let directory = open_directory(&config).await?;
    directory.set_setting_once("receipt_key", &directory::new_code()).await.map_err(|error| error.to_string())?;
    let receipt_key = directory
        .setting("receipt_key")
        .await
        .map_err(|error| error.to_string())?
        .ok_or("the receipt key is missing")?;
    let storage = storage::Storage::new(&config)?;
    let verifier = auth::Verifier::new(config.sign_in.clone());
    Ok(Arc::new(AppState {
        config,
        directory,
        storage,
        verifier,
        receipt_key,
        connector: connector::Connector::new(),
        limiter: Default::default(),
    }))
}

/// The state of a host that is starting to serve: working copies and leftover
/// staging from the last process are removed, and unfinished erasures are
/// finished before it serves (D264, D268). With libSQL storage, an erasure
/// noted in the last half hour may belong to another host process that still
/// runs, so it is finished once that time has passed. The trial restores of a backup
/// that runs now stay (D421). Unfinished deletions are finished
/// in a task of their own, so the host serves at once, even when a bucket or
/// a libSQL server that a deletion needs does not answer (D401). Nobody can
/// read or change a record while its deletion is unfinished. A deletion that fails again is logged: the athlete
/// can finish it on the account page. Other commands use [`state`] and leave a
/// running host's files alone.
pub async fn start(config: Config) -> Result<Arc<AppState>, String> {
    let state = state(config).await?;
    state.storage.clear_at_start();
    let (finished, waiting) = backup::finish_free_erasures(&state).await.map_err(|error| error.to_string())?;
    if finished > 0 {
        eprintln!("ath-host: finished {finished} erasure(s) that an earlier run did not complete");
    }
    // With libSQL storage, another host process may still be making a young
    // erasure, so it is finished once its lease ends (D428).
    if let Some(wait) = waiting {
        tokio::spawn(backup::finish_erasures_later(state.clone(), wait));
    }
    let finishing = state.clone();
    tokio::spawn(async move {
        let (finished, left) = connector::account::finish_deletions(&finishing).await;
        if finished > 0 {
            eprintln!("ath-host: finished {finished} deletion(s) that an earlier run did not complete");
        }
        for deletion in left {
            eprintln!("ath-host: a deletion is still not finished ({deletion}); the host serves anyway, tries again when it next starts, and the athlete can finish it on the account page");
        }
    });
    Ok(state)
}

/// Give a file or folder owner-only permissions. The directory holds the receipt key,
/// and the data folder holds athletes' records.
fn owner_only(path: &std::path::Path, mode: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
            .map_err(|error| format!("cannot restrict {}: {error}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

/// How long a stop lets the chat tool calls that run finish before it ends
/// them. With [`LINK_WAIT`], it stays inside the 30 seconds the Compose file
/// gives the host to stop.
pub const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// How long a stop then waits for computer links to close.
pub const LINK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Serve the host on `listener` until `stop` resolves, then stop: take no new
/// connections, let the chat tool calls that run finish, end chat event streams
/// and computer links, wait for the links to close, and return.
pub async fn serve_until(
    listener: tokio::net::TcpListener,
    state: Arc<AppState>,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let (began, winding) = tokio::sync::oneshot::channel();
    let stopping = state.clone();
    let router = api::router(state.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            stop.await;
            // From here the host takes no new connections. A chat call waiting
            // on a computer needs its link, so the links close only after the
            // calls finish.
            let _ = began.send(tokio::spawn(async move { stopping.connector.wind_down(STOP_WAIT).await }));
        })
        .await?;
    if let Ok(winding) = winding.await {
        let _ = winding.await;
    }
    // The link tasks are not connections the server waits for, so the host
    // waits for them here: each sends its close and writes down when the
    // computer was last seen.
    state.connector.links.wait_closed(LINK_WAIT).await;
    Ok(())
}

/// Add an operator command to the audit log (spec section 15.4), with the
/// athlete it used. A command that copies or rewrites whole records names every
/// data category. It never names a value.
pub async fn audit_command(state: &AppState, command: &str, athlete_id: Option<&str>, whole_records: bool) {
    let owner = match athlete_id {
        Some(id) => state.directory.athlete(id).await.ok().flatten().map(|athlete| athlete.owner_principal_id),
        None => None,
    };
    let categories = if whole_records {
        athleticstandard::access::Category::ALL.iter().map(|category| category.as_str().to_string()).collect()
    } else {
        Vec::new()
    };
    let event = directory::AuditEvent {
        at: String::new(),
        actor: directory::Actor::Operator.as_str().to_string(),
        principal_id: owner,
        client_id: None,
        athlete_id: athlete_id.map(str::to_string),
        database_id: None,
        action: command.to_string(),
        tool: None,
        home: None,
        categories,
    };
    if let Err(error) = state.directory.audit(&event).await {
        crate::error::log("writing the audit log", error);
    }
}
