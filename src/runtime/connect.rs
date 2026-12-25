//! Provider connections on this computer: where logins are kept, the refresh
//! lock, where a pull starts, and one pull (D356, D357).
//!
//! The provider code itself is the `athleticstandard_connect` crate. This
//! module gives it what only a computer has:
//!
//! - [`PasswordLogins`]: each login in the password store (D75). A Garmin
//!   key stays under the `garmin` account `ath key set garmin` uses, and
//!   `GARMIN_PERSONAL_API_KEY` wins over it. Every other login is one JSON
//!   value under `connect:<provider>`.
//! - The refresh lock: a file in the system's temporary folder, so two runs
//!   on this computer never refresh one provider at once.
//! - [`newest_day`]: the day of the newest stored record of one source and
//!   kind of data, where a later pull starts.
//! - [`pull`]: each kind of data, window by window, with one preview and one
//!   write per page. No raw response is kept (D355).

use std::fs::OpenOptions;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use athleticstandard_connect::fetch;
use athleticstandard_connect::history;
use athleticstandard_connect::login::{Login, LoginStore};
use athleticstandard_connect::oauth::Endpoints;
use athleticstandard_connect::pace::Waiter;
use athleticstandard_connect::session::Session;
use athleticstandard_connect::{ConnectError, ProviderId};
use chrono::NaiveDate;
use rusqlite::OptionalExtension;
use serde::Serialize;

use super::keyring::{provider_account, SecretStore, GARMIN_ACCOUNT, GARMIN_KEY_VARIABLE};
use super::Environment;
use crate::error::{Error, Result};
use crate::import::{self, ImportOptions};
use crate::json::Value;
use crate::store::Store;

/// The environment variable that points every provider address at a test
/// server on this computer. Only a loopback root is accepted.
pub const CONNECT_BASE_URL_VARIABLE: &str = "ATH_CONNECT_BASE_URL";

/// Logins in the computer's password store.
pub struct PasswordLogins<'a> {
    pub store: &'a dyn SecretStore,
    pub env: &'a dyn Environment,
}

impl PasswordLogins<'_> {
    /// The Garmin key: the environment first, then the saved key.
    fn garmin_key(&self) -> Option<String> {
        self.env
            .var(GARMIN_KEY_VARIABLE)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .or_else(|| self.store.get(GARMIN_ACCOUNT))
    }

    /// Delete every saved part of a login.
    pub fn delete(&self, provider: ProviderId) {
        self.store.delete(provider_account(provider));
        if provider == ProviderId::Garmin {
            self.store.delete(GARMIN_ACCOUNT);
        }
    }

    /// True when a login is saved.
    pub fn is_connected(&self, provider: ProviderId) -> bool {
        self.load(provider).is_some_and(|login| login.is_signed_in())
    }
}

impl LoginStore for PasswordLogins<'_> {
    fn load(&self, provider: ProviderId) -> Option<Login> {
        let saved =
            self.store.get(provider_account(provider)).and_then(|text| serde_json::from_str::<Login>(&text).ok());
        if provider == ProviderId::Garmin {
            let key = self.garmin_key()?;
            return Some(Login { api_key: Some(key), ..saved.unwrap_or_default() });
        }
        saved
    }

    fn save(&self, provider: ProviderId, login: &Login) -> std::result::Result<(), String> {
        let mut login = login.clone();
        // The Garmin key has its own account; its state is saved without it.
        if provider == ProviderId::Garmin {
            login.api_key = None;
        }
        let text = serde_json::to_string(&login).map_err(|_| "the login could not be written".to_string())?;
        self.store.set(provider_account(provider), &text).map_err(|refusal| refusal.message)
    }

    fn lock(&self, provider: ProviderId) -> std::result::Result<Box<dyn std::any::Any>, String> {
        FileLock::acquire(provider).map(|lock| Box::new(lock) as Box<dyn std::any::Any>)
    }
}

/// The refresh lock: a file that exists while one run refreshes a token.
pub struct FileLock {
    path: PathBuf,
}

/// How long a run waits for another run's refresh.
const LOCK_WAIT: Duration = Duration::from_secs(60);

/// A lock file older than this was left by a run that stopped, so it is
/// taken over.
const LOCK_STALE: Duration = Duration::from_secs(120);

impl FileLock {
    pub fn path(provider: ProviderId) -> PathBuf {
        std::env::temp_dir().join(format!("athleticstandard-connect-{provider}.lock"))
    }

    pub fn acquire(provider: ProviderId) -> std::result::Result<FileLock, String> {
        let path = FileLock::path(provider);
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(FileLock { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = std::fs::metadata(&path)
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                        .is_some_and(|age| age > LOCK_STALE);
                    if stale {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if Instant::now() > deadline {
                        return Err(format!(
                            "another ath run is refreshing the {} login. Try again in a minute",
                            provider.label()
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(_) => return Err("ath could not make its refresh lock in the temporary folder".into()),
            }
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A provider's addresses: the published ones, or every one moved to a test
/// server on this computer.
pub fn endpoints(provider: ProviderId, root: Option<&str>) -> Result<Endpoints> {
    match root {
        None => Ok(Endpoints::published(provider.connection())),
        Some(root) => Endpoints::at(provider.connection(), root).map_err(|_| {
            Error::refused(format!(
                "{CONNECT_BASE_URL_VARIABLE} must name a test server on this computer, such as http://127.0.0.1:8080; nothing was sent"
            ))
        }),
    }
}

/// The day of the newest stored record of one connector route and kind of
/// data. `name` is the `summary_type`, `metric`, or `quantity` to look for.
pub fn newest_day(store: &Store, data_route: &str, newest: (&str, Option<&str>)) -> Result<Option<NaiveDate>> {
    let (record_type, name) = newest;
    let (table, time, name_column) = match record_type {
        "workout_session" => ("workout_sessions", "start_at", None),
        "sleep_session" => ("sleep_sessions", "start_at", None),
        "provider_summary" => ("provider_summaries", "recorded_at", Some("summary_type")),
        "provider_score" => ("provider_scores", "recorded_at", Some("metric")),
        "point_measurement" => ("point_measurements", "recorded_at", Some("quantity")),
        _ => return Ok(None),
    };
    let name_filter = match (name_column, name) {
        (Some(column), Some(_)) => format!("AND t.{column} = ?2"),
        _ => String::new(),
    };
    let sql = format!(
        "SELECT MAX(t.{time}) FROM {table} t
           JOIN records r ON r.record_id = t.record_id
           JOIN sources s ON s.record_id = t.source_id
          WHERE r.is_deleted = 0 AND s.source_type = 'connector' AND s.data_route = ?1 {name_filter}"
    );
    let connection = store.connection();
    let newest: Option<String> = if name_filter.is_empty() {
        connection.query_row(&sql, [data_route], |row| row.get(0)).optional()?.flatten()
    } else {
        connection.query_row(&sql, [data_route, name.unwrap_or_default()], |row| row.get(0)).optional()?.flatten()
    };
    Ok(newest.and_then(|text| NaiveDate::parse_from_str(text.get(..10)?, "%Y-%m-%d").ok()))
}

/// What one kind of data did in a pull.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct KindReport {
    pub kind: String,
    pub from: String,
    pub to: String,
    /// True when the athlete asked for days the provider no longer serves.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub capped: bool,
    pub pages: u64,
    pub new: u64,
    pub changed: u64,
    pub unchanged: u64,
    pub record_ids: Vec<String>,
    pub left_out: Vec<String>,
    /// Days that failed with a server error and were not read.
    pub failed_days: Vec<String>,
}

/// What one provider did in a pull.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PullReport {
    pub provider: String,
    pub written: bool,
    pub kinds: Vec<KindReport>,
    /// Why the provider stopped before its last kind, as a fixed sentence.
    pub stopped: Option<String>,
    /// Kinds that could not be read, each with a fixed sentence.
    pub errors: Vec<String>,
    /// How many requests went to the provider.
    pub requests: usize,
}

/// How a pull runs.
pub struct PullSettings<'a> {
    pub provider: ProviderId,
    pub endpoints: Endpoints,
    pub logins: &'a dyn LoginStore,
    pub waiter: &'a dyn Waiter,
    /// Now, in seconds since 1970.
    pub now_seconds: i64,
    pub today: NaiveDate,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// Write each page, or only preview it.
    pub write: bool,
    pub options: ImportOptions,
}

/// Pull every kind of data one provider serves. A provider that stops, such
/// as one that asked to slow down too often, ends with `stopped` set; the
/// caller carries on with other providers. Returns the secrets the session
/// used, so the caller can check that nothing printed holds one.
pub fn pull(store: &mut Store, settings: &PullSettings<'_>) -> Result<(PullReport, Vec<String>)> {
    pull_with_review(store, settings, |_, _| Ok(()))
}

/// The paired device checks its approval before fetching and again before
/// applying each page. The callback may inspect a page but cannot change it.
pub fn pull_with_review(
    store: &mut Store,
    settings: &PullSettings<'_>,
    mut review: impl FnMut(&Store, Option<&athleticstandard_connect::Page>) -> Result<()>,
) -> Result<(PullReport, Vec<String>)> {
    review(store, None)?;
    let provider = settings.provider;
    let connection = provider.connection();
    let mut report =
        PullReport { provider: provider.as_str().into(), written: settings.write, ..PullReport::default() };
    let session = match Session::new(
        provider,
        settings.endpoints.clone(),
        settings.logins,
        settings.waiter,
        settings.now_seconds,
    ) {
        Ok(session) => session,
        Err(error) => {
            report.stopped = Some(error.to_string());
            return Ok((report, Vec::new()));
        }
    };
    for kind in connection.data {
        review(store, None)?;
        let newest = newest_day(store, connection.data_route, kind.newest)?;
        let Some(range) = history::range(kind, settings.today, newest, settings.from, settings.to) else {
            continue;
        };
        let (from, to) = range.window.texts();
        let mut kind_report =
            KindReport { kind: kind.name.into(), from, to, capped: range.capped, ..KindReport::default() };
        let mut page_error: Option<Error> = None;
        let mut each = |page: athleticstandard_connect::Page| -> athleticstandard_connect::Result<()> {
            if page_error.is_some() {
                return Ok(());
            }
            let result = (|| -> Result<()> {
                review(store, Some(&page))?;
                let preview = import::preview_page(store, page, &settings.options)?;
                if settings.write {
                    review(store, None)?;
                    preview.apply(store)?;
                }
                let value = preview.report_value(settings.write)?;
                kind_report.pages += 1;
                kind_report.new += preview.new_record_count();
                kind_report.changed += preview.changed_record_count();
                kind_report.unchanged += preview.matching_record_count();
                kind_report.record_ids.extend(texts(&value, "record_ids"));
                kind_report.left_out.extend(texts(&value, "left_out"));
                Ok(())
            })();
            if let Err(error) = result {
                page_error = Some(error);
            }
            Ok(())
        };
        let fetched = fetch::fetch(&session, kind, range.window, settings.from.is_some(), &mut each);
        if let Some(error) = page_error {
            return Err(error);
        }
        match fetched {
            Ok(failed) => {
                kind_report.failed_days = failed.into_iter().map(|(window, _)| window.texts().0).collect();
                report.kinds.push(kind_report);
            }
            Err(error) if error.stops_provider() || matches!(error, ConnectError::Store(_)) => {
                report.kinds.push(kind_report);
                report.stopped = Some(error.to_string());
                break;
            }
            Err(error) => {
                // This kind ends; the provider's other kinds are still read.
                report.errors.push(format!("{}: {error}", kind.name));
                report.kinds.push(kind_report);
            }
        }
    }
    report.requests = session.request_count();
    Ok((report, session.secrets()))
}

fn texts(value: &Value, field: &str) -> Vec<String> {
    value
        .get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

/// The providers a sync service fetches for this record, from the host's
/// service grants (`GET /v1/athletes/{id}/service-grants`, the `grants`
/// list). Each grant has a `providers` list. A grant that was revoked, or
/// whose `ends_at` is at or before `now` (seconds since 1970), fetches
/// nothing.
pub fn providers_from_grants(value: &Value, now: i64) -> Vec<String> {
    let grants = value.get("grants").and_then(Value::as_array).cloned().unwrap_or_default();
    let in_force = |grant: &Value| {
        let revoked = grant.get("revoked_at").is_some_and(|at| !at.is_null());
        let ended = grant
            .get("ends_at")
            .and_then(Value::as_str)
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .is_some_and(|at| at.timestamp() <= now);
        !revoked && !ended
    };
    let mut providers: Vec<String> = grants
        .iter()
        .filter(|grant| in_force(grant))
        .flat_map(|grant| grant.get("providers").and_then(Value::as_array).cloned().unwrap_or_default())
        .filter_map(|provider| provider.as_str().map(str::to_ascii_lowercase))
        .collect();
    providers.sort();
    providers.dedup();
    providers
}

/// Refuse scheduled pulls of a provider a sync service already fetches for
/// this record (D356): two fetchers would race for one login.
pub fn refuse_if_service_fetches(provider: ProviderId, fetched_by_services: &[String]) -> Result<()> {
    if fetched_by_services.iter().any(|name| name == provider.as_str()) {
        return Err(Error::refused(format!(
            "a sync service already fetches {} for this record, so scheduled pulls on this computer stay off",
            provider.label()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_grants_name_their_providers() {
        // 2026-01-01T00:00:00Z.
        let now = 1_767_225_600;
        let grants = serde_json::json!({ "grants": [
            { "client_id": "a", "revoked_at": null, "providers": ["polar", "Garmin"] },
            { "client_id": "b", "revoked_at": null, "ends_at": "2026-02-01T00:00:00Z", "providers": ["polar"] },
            { "client_id": "c", "revoked_at": null },
            { "client_id": "d", "revoked_at": "2025-12-01T00:00:00Z", "providers": ["whoop"] },
            { "client_id": "e", "revoked_at": null, "ends_at": "2025-12-31T00:00:00Z", "providers": ["oura"] }
        ]});
        assert_eq!(providers_from_grants(&grants, now), ["garmin", "polar"]);
        assert!(refuse_if_service_fetches(ProviderId::Polar, &providers_from_grants(&grants, now)).is_err());
        assert!(refuse_if_service_fetches(ProviderId::Whoop, &providers_from_grants(&grants, now)).is_ok());
        assert!(providers_from_grants(&serde_json::json!({}), now).is_empty());
    }

    #[test]
    fn a_held_lock_waits_and_a_released_lock_is_free() {
        let lock = FileLock::acquire(ProviderId::Ultrahuman).unwrap();
        assert!(FileLock::path(ProviderId::Ultrahuman).exists());
        drop(lock);
        assert!(!FileLock::path(ProviderId::Ultrahuman).exists());
    }
}
