//! Approvals for a paired device. Credentials, grants and jobs stay outside
//! the athlete's record. A fresh sign-in always gets a fresh password slot.

use super::connect::{self, PasswordLogins, PullSettings};
use super::host_sync::{self, Host};
use super::keyring::{KeyRefusal, SecretStore};
use super::scheduler::{Entry, Scheduler};
use crate::store::Store;
use crate::{Error, Result};
use athleticstandard_connect::login::{Login, LoginStore};
use athleticstandard_connect::pace::Waiter;
use athleticstandard_connect::ProviderId;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use uuid::Uuid;

fn refused() -> Error {
    Error::refused("Check the destination, provider login, schedule and permission again")
}

fn hash(text: &[u8]) -> String {
    Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An isolated password store for a single sign-in. The normal CLI still
/// uses its own login. Two destinations can explicitly share this slot.
#[derive(Clone)]
pub struct Slot {
    store: Rc<dyn SecretStore>,
    id: String,
}

impl Slot {
    pub fn new(store: Rc<dyn SecretStore>) -> Self {
        Self { store, id: Uuid::new_v4().to_string() }
    }

    /// The device owner must choose this explicitly. Never read an environment key.
    pub fn computer(store: Rc<dyn SecretStore>) -> Self {
        Self { store, id: "computer".to_string() }
    }

    pub fn account(&self, provider: ProviderId) -> Result<Value> {
        let login = self.logins().load(provider).ok_or_else(refused)?;
        if self.id == "computer" && login.sign_in_id.is_none() && login.api_key.is_none() && login.user_id.is_none() {
            return Err(refused());
        }
        Ok(json!({"user":login.user_id,"connected_at":login.connected_at,"identity":stamp(&login)?}))
    }

    pub fn logins(&self) -> PasswordLogins<'_> {
        PasswordLogins { store: self, env: &[] }
    }

    fn key(&self, account: &str) -> String {
        if self.id == "computer" {
            return account.to_owned();
        }
        format!("paired:{}:{account}", self.id)
    }
}

impl SecretStore for Slot {
    fn get(&self, account: &str) -> Option<String> {
        self.store.get(&self.key(account))
    }
    fn set(&self, account: &str, secret: &str) -> std::result::Result<(), KeyRefusal> {
        self.store.set(&self.key(account), secret)
    }
    fn delete(&self, account: &str) {
        self.store.delete(&self.key(account));
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub connection: String,
    pub version: String,
    pub account: Option<String>,
    pub schedule_until: Option<i64>,
    slot: String,
    destination: String,
    stamp: String,
    owner_token_file: Option<PathBuf>,
}

// Refresh can rotate both tokens. It must not change the app, person, or
// original sign-in. The slot ID separates sign-ins even in the same second.
fn stamp(login: &Login) -> Result<String> {
    if !login.is_signed_in() || login.reconnect_needed {
        return Err(refused());
    }
    Ok(hash(
        json!([
            login.sign_in_id,
            login.user_id,
            login.client_id,
            login.client_secret,
            login.connected_at,
            login.api_key
        ])
        .to_string()
        .as_bytes(),
    ))
}

fn destination(path: &Path, store: &Store) -> Result<String> {
    if store.path() != path || path.canonicalize()? != path || !path.is_file() {
        return Err(refused());
    }
    let file = crate::files::identity(path)?;
    let created = path.metadata()?.created().ok();
    if !cfg!(unix) && created.is_none() {
        return Err(refused());
    }
    let host = if host_sync::connection_file(path).try_exists()? {
        let connection = host_sync::read_connection(path)?;
        if connection.database_id != store.metadata().database_id {
            return Err(refused());
        }
        Some((connection.host_url, connection.athlete_id, connection.client_id))
    } else {
        None
    };
    Ok(hash(format!("{path:?}/{file:?}/{created:?}/{host:?}/{}", store.metadata().database_id).as_bytes()))
}

/// One provider on one specific record on this computer.
pub struct Target<'a> {
    pub path: &'a Path,
    pub provider: ProviderId,
    pub secrets: Rc<dyn SecretStore>,
    pub scheduler: &'a Scheduler,
}

impl Target<'_> {
    // Keep all bindings for one provider in one protected value. A global
    // change can then enumerate the complete impact without guessing which
    // other record paths have a password-store entry.
    fn key(&self) -> String {
        format!("paired-links:{}", self.provider)
    }

    fn bindings(&self) -> Result<BTreeMap<PathBuf, Binding>> {
        match self.secrets.get(&self.key()) {
            Some(text) => serde_json::from_str(&text).map_err(|_| refused()),
            None => Ok(BTreeMap::new()),
        }
    }
    fn saved(&self) -> Result<Binding> {
        self.bindings()?.remove(self.path).ok_or_else(refused)
    }
    fn write_bindings(&self, bindings: &BTreeMap<PathBuf, Binding>) -> Result<()> {
        self.secrets
            .set(&self.key(), &serde_json::to_string(bindings).map_err(|_| refused())?)
            .map_err(|error| Error::refused(error.message))
    }
    fn put(&self, binding: &Binding) -> Result<()> {
        let mut bindings = self.bindings()?;
        bindings.insert(self.path.to_owned(), binding.clone());
        self.write_bindings(&bindings)
    }

    /// Only the trusted account screen receives the list of other records.
    pub fn impact(&self, store: &Store) -> Result<Value> {
        let (current, slot) = self.checked(store)?;
        let bindings = self.bindings()?;
        let jobs = self.scheduler.checked_entries()?;
        let mut affected = Vec::new();
        for (path, binding) in &bindings {
            if binding.slot != slot.id {
                continue;
            }
            let other = Store::open(path, crate::store::OpenOptions { read_only: true, ..Default::default() })?;
            if binding.destination != destination(path, &other)? || current.stamp != binding.stamp {
                return Err(refused());
            }
            let entry = Entry::new(self.provider.as_str(), path);
            let scheduled = jobs.contains(&entry);
            if scheduled != binding.schedule_until.is_some() {
                return Err(refused());
            }
            affected.push(json!({"destination":path,"connection":binding.connection,"version":binding.version,"scheduled":scheduled}));
        }
        if slot.id == "computer"
            && jobs.iter().any(|job| {
                job.provider == self.provider.as_str()
                    && bindings.get(Path::new(&job.database)).is_none_or(|b| b.schedule_until.is_none())
            })
        {
            return Err(refused());
        }
        Ok(
            json!({"provider":self.provider.as_str(),"account":current.account,"computer_login":slot.id=="computer","destinations":affected}),
        )
    }

    pub fn revoke_login(&self, store: &Store, approved: &Value, root: Option<&str>) -> Result<Value> {
        use athleticstandard_connect::{
            http::Client,
            oauth::{self, Revoked},
        };
        let _lock = connect::FileLock::acquire(self.provider).map_err(Error::refused)?;
        let (current, slot) = self.checked(store)?;
        let mut bindings = self.bindings()?;
        if self.impact(store)? != *approved {
            return Err(refused());
        }
        let login = slot.logins().load(self.provider).ok_or_else(refused)?;
        if stamp(&login)? != current.stamp {
            return Err(refused());
        }
        let cancellation = oauth::revoke(
            &Client::new(self.provider.label()),
            self.provider.connection(),
            &connect::endpoints(self.provider, root)?,
            &login,
        )
        .map_err(|_| refused())?;
        let mut jobs = Vec::new();
        bindings.retain(|path, binding| {
            if binding.slot != slot.id {
                return true;
            }
            if binding.schedule_until.is_some() {
                jobs.push(Entry::new(self.provider.as_str(), path));
            }
            false
        });
        self.write_bindings(&bindings)?;
        slot.logins().delete(self.provider);
        for job in &jobs {
            self.scheduler.remove(job)?;
        }
        Ok(json!({"unlinked":true,"cancelled_at_provider":matches!(cancellation,Revoked::Done)}))
    }

    pub fn entry(&self) -> Entry {
        Entry::new(self.provider.as_str(), self.path)
    }

    /// A schedule can be replaced without changing its file name or frequency.
    /// Show the owner which approval each installed job currently uses.
    fn job_review(&self, bindings: &BTreeMap<PathBuf, Binding>) -> Result<(Vec<Entry>, Value)> {
        let mut entries: Vec<_> = self
            .scheduler
            .checked_entries()?
            .into_iter()
            .filter(|entry| entry.provider == self.provider.as_str())
            .collect();
        entries.sort_by(|a, b| a.label.cmp(&b.label));
        let review = entries
            .iter()
            .map(|job| {
                let binding = bindings.get(Path::new(&job.database)).filter(|b| b.schedule_until.is_some());
                json!({"job": job, "connection": binding.map(|b| &b.connection),
                "version": binding.map(|b| &b.version), "until": binding.and_then(|b| b.schedule_until)})
            })
            .collect();
        Ok((entries, Value::Array(review)))
    }

    pub fn review_all_jobs(&self) -> Result<Value> {
        Ok(self.job_review(&self.bindings()?)?.1)
    }

    /// Stop only the reviewed jobs. Withdraw approval before removing them
    /// so a saved command cannot resume if the scheduler entry reappears.
    pub fn stop_reviewed_jobs(&self, approved: &Value) -> Result<()> {
        let _lock = connect::FileLock::acquire(self.provider).map_err(Error::refused)?;
        let mut bindings = self.bindings()?;
        let (jobs, review) = self.job_review(&bindings)?;
        if jobs.is_empty() || review != *approved {
            return Err(refused());
        }
        let mut changed = false;
        for job in &jobs {
            if let Some(binding) = bindings.get_mut(Path::new(&job.database)) {
                if binding.schedule_until.take().is_some() {
                    binding.version = Uuid::new_v4().to_string();
                    changed = true;
                }
            }
        }
        if changed {
            self.write_bindings(&bindings)?;
        }
        for job in &jobs {
            self.scheduler.remove(job)?;
        }
        Ok(())
    }

    pub fn link(&self, store: &Store, slot: &Slot, owner_token_file: Option<PathBuf>) -> Result<Binding> {
        let _lock = connect::FileLock::acquire(self.provider).map_err(Error::refused)?;
        if self.scheduler.checked_entries()?.contains(&self.entry()) {
            return Err(refused());
        }
        slot.account(self.provider)?;
        let login = slot.logins().load(self.provider).ok_or_else(refused)?;
        let binding = Binding {
            connection: Uuid::new_v4().to_string(),
            version: Uuid::new_v4().to_string(),
            slot: slot.id.clone(),
            destination: destination(self.path, store)?,
            stamp: stamp(&login)?,
            account: login.user_id,
            schedule_until: None,
            owner_token_file,
        };
        self.put(&binding)?;
        Ok(binding)
    }

    pub fn checked(&self, store: &Store) -> Result<(Binding, Slot)> {
        let binding = self.saved()?;
        if binding.destination != destination(self.path, store)? {
            return Err(refused());
        }
        let slot = Slot { store: self.secrets.clone(), id: binding.slot.clone() };
        let login = slot.logins().load(self.provider).ok_or_else(refused)?;
        if stamp(&login)? != binding.stamp {
            return Err(refused());
        }
        Ok((binding, slot))
    }

    fn check_host(&self, binding: &Binding, now: i64) -> Result<Option<Host>> {
        if !host_sync::connection_file(self.path).try_exists()? {
            return Ok(None);
        }
        let connection = host_sync::read_connection(self.path)?;
        let token = std::fs::read_to_string(binding.owner_token_file.as_ref().ok_or_else(refused)?)?;
        let host = Host::new(&connection.host_url, token.trim());
        let value = host
            .get_json(&format!("/v1/athletes/{}/service-grants", connection.athlete_id), "checking service grants")?;
        for grant in value["grants"].as_array().ok_or_else(refused)? {
            if !grant["providers"].as_array().is_some_and(|items| items.iter().all(Value::is_string)) {
                return Err(refused());
            }
            for field in ["ends_at", "revoked_at"] {
                if !grant[field].is_null() {
                    chrono::DateTime::parse_from_rfc3339(grant[field].as_str().ok_or_else(refused)?)
                        .map_err(|_| refused())?;
                }
            }
        }
        connect::refuse_if_service_fetches(self.provider, &connect::providers_from_grants(&value, now))?;
        Ok(Some(host))
    }

    pub fn enable(&self, store: &Store, until: i64, program: &Path) -> Result<()> {
        let _lock = connect::FileLock::acquire(self.provider).map_err(Error::refused)?;
        let (mut binding, _) = self.checked(store)?;
        let now = chrono::Utc::now().timestamp();
        if until <= now || self.scheduler.checked_entries()?.contains(&self.entry()) {
            return Err(refused());
        }
        self.check_host(&binding, now)?;
        binding.schedule_until = Some(until);
        binding.version = Uuid::new_v4().to_string();
        self.scheduler.install(&self.entry(), program)?;
        if let Err(error) = self.put(&binding) {
            self.scheduler.remove(&self.entry())?;
            return Err(error);
        }
        Ok(())
    }

    pub fn stop(&self, store: &Store, unlink: bool) -> Result<()> {
        let _lock = connect::FileLock::acquire(self.provider).map_err(Error::refused)?;
        let mut binding = self.saved()?;
        if binding.destination != destination(self.path, store)? {
            return Err(refused());
        }
        let entry = self.entry();
        if binding.schedule_until.is_some() {
            binding.schedule_until = None;
            binding.version = Uuid::new_v4().to_string();
            self.put(&binding)?;
            if self.scheduler.checked_entries()?.contains(&entry) {
                self.scheduler.remove(&entry)?;
            }
        }
        if unlink {
            let mut bindings = self.bindings()?;
            bindings.remove(self.path);
            self.write_bindings(&bindings)?;
            if binding.slot != "computer" && !bindings.values().any(|other| other.slot == binding.slot) {
                Slot { store: self.secrets.clone(), id: binding.slot }.logins().delete(self.provider);
            }
        }
        Ok(())
    }

    /// Check the approval before any provider request and at every page.
    pub fn pull(&self, store: &mut Store, run: Run<'_>) -> Result<Value> {
        let (binding, slot) = self.checked(store)?;
        let check = |store: &Store| -> Result<()> {
            let now = chrono::Utc::now().timestamp();
            if self.checked(store)?.0 != binding {
                return Err(refused());
            }
            if run.scheduled
                && (binding.schedule_until.is_none_or(|until| until <= now)
                    || !self.scheduler.checked_entries()?.contains(&self.entry()))
            {
                return Err(refused());
            }
            self.check_host(&binding, now)?;
            Ok(())
        };
        check(store)?;
        let mut pages = Vec::new();
        let mut review = |key: String| -> Result<()> {
            if let Some(expected) = run.approved {
                if expected.get(pages.len()) != Some(&key) {
                    return Err(refused());
                }
            }
            pages.push(key);
            Ok(())
        };
        let write = run.scheduled || run.approved.is_some();
        let login = CheckedLogin { target: self, binding: &binding, slot };
        let report = if let Some(date) = run.garmin_date {
            if self.provider != ProviderId::Garmin || run.from.is_some() || run.to.is_some() {
                return Err(refused());
            }
            let key = login.load(self.provider).and_then(|login| login.api_key).ok_or_else(refused)?;
            let day = super::garmin_pull::fetch_day(
                run.root.unwrap_or(super::garmin_pull::PERSONAL_API_BASE),
                &key,
                &date.to_string(),
            )?;
            review(hash(json!([day.date, day.activities, day.hrv]).to_string().as_bytes()))?;
            let preview = crate::import::preview_pull(store, day, &Default::default())?;
            check(store)?;
            if write {
                preview.apply(store)?;
            }
            preview.report_value(write)?
        } else {
            let settings = PullSettings {
                provider: self.provider,
                endpoints: connect::endpoints(self.provider, run.root)?,
                logins: &login,
                waiter: run.waiter,
                now_seconds: run.now.timestamp(),
                today: run.now.date_naive(),
                from: run.from,
                to: run.to,
                write,
                options: Default::default(),
            };
            let (report, secrets) = connect::pull_with_review(store, &settings, |store, page| {
                check(store)?;
                if let Some(page) = page {
                    let files: Vec<_> = page.files.iter().map(|file| (&file.item_id, hash(&file.bytes))).collect();
                    review(hash(json!([page.kind, page.window.texts(), page.items, files]).to_string().as_bytes()))?;
                }
                Ok(())
            })?;
            let report = json!(report);
            let text = report.to_string();
            if secrets.iter().any(|s| s.len() >= 4 && text.contains(s)) {
                return Err(refused());
            }
            report
        };
        if run.approved.is_some_and(|expected| expected != pages) {
            return Err(refused());
        }
        check(store)?;
        Ok(json!({"report":report,"pages":pages,"version":binding.version}))
    }

    pub fn publish_to_host(&self, store: &Store) -> Result<()> {
        let (binding, _) = self.checked(store)?;
        if let Some(host) = self.check_host(&binding, chrono::Utc::now().timestamp())? {
            let report = host_sync::sync(&host, self.path)?;
            if report.host_moved_on || !report.held.is_empty() {
                return Err(refused());
            }
        }
        Ok(())
    }
}

pub struct Run<'a> {
    pub scheduled: bool,
    pub approved: Option<&'a [String]>,
    pub waiter: &'a dyn Waiter,
    pub now: chrono::DateTime<chrono::Utc>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub garmin_date: Option<NaiveDate>,
    pub root: Option<&'a str>,
}

struct CheckedLogin<'a> {
    target: &'a Target<'a>,
    binding: &'a Binding,
    slot: Slot,
}
impl LoginStore for CheckedLogin<'_> {
    fn load(&self, provider: ProviderId) -> Option<Login> {
        if provider != self.target.provider || self.target.saved().ok()?.version != self.binding.version {
            return None;
        }
        self.slot.logins().load(provider).filter(|login| stamp(login).ok().as_ref() == Some(&self.binding.stamp))
    }
    fn save(&self, provider: ProviderId, login: &Login) -> std::result::Result<(), String> {
        if self.load(provider).is_none()
            || stamp(&Login { reconnect_needed: false, ..login.clone() }).ok().as_ref() != Some(&self.binding.stamp)
        {
            return Err("The login changed. Sign in again.".into());
        }
        self.slot.logins().save(provider, login)
    }
    fn lock(&self, provider: ProviderId) -> std::result::Result<Box<dyn std::any::Any>, String> {
        self.slot.logins().lock(provider)
    }
}

/// Run the arguments installed in the scheduler. Tests use the same path
/// with an isolated password store, scheduler folder, clock, and provider.
pub fn run_job(
    argv: &[String],
    scheduler: &Scheduler,
    secrets: Rc<dyn SecretStore>,
    waiter: &dyn Waiter,
    now: chrono::DateTime<chrono::Utc>,
    root: Option<&str>,
) -> Result<Value> {
    let [pull, name, yes, file, path] = argv else {
        return Err(refused());
    };
    if pull != "pull" || yes != "--yes" || file != "--file" {
        return Err(refused());
    }
    let path = Path::new(path);
    let mut store = Store::open(path, Default::default())?;
    let target = Target { path, provider: ProviderId::from_name(name).ok_or_else(refused)?, scheduler, secrets };
    let result = target.pull(
        &mut store,
        Run { scheduled: true, approved: None, waiter, now, from: None, to: None, garmin_date: None, root },
    )?;
    target.publish_to_host(&store)?;
    Ok(result)
}
