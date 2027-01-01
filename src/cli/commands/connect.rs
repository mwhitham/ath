//! `ath connect`, `ath disconnect`, `ath pull`, and `ath sync` (spec 3.2.0
//! section 6.4; D352–D357).
//!
//! - `ath connect <provider>` saves the athlete's own credentials in the
//!   password store and signs in. It reads no data.
//! - `ath connect list` prints the sync table; `ath connect status` each
//!   connection's state. Neither prints a secret.
//! - `ath disconnect <provider>` cancels the login at the provider, then
//!   deletes it here. Records already pulled stay.
//! - `ath pull <provider>` previews new data and writes it with `--yes`;
//!   `ath pull garmin --date` keeps its 2.1.0 behaviour.
//! - `ath sync on | off | status` manages scheduled pulls (D356).

use std::rc::Rc;

use athleticstandard_connect::http::Client;
use athleticstandard_connect::login::{Login, LoginStore};
use athleticstandard_connect::oauth::{self, Credentials, Pkce, Revoked};
use athleticstandard_connect::pace::{RealWaiter, Waiter};
use athleticstandard_connect::providers::{Redirect, SignIn, CALLBACK_PORT};
use athleticstandard_connect::{sync_table, ProviderId};
use chrono::NaiveDate;

use super::shared::{object, with_store_at, CommandEnvironment, Open};
use crate::cli::parse::Args;
use crate::cli::runtime::{refuse, CommandResult, Confirm, Context, Failure};
use crate::import::ImportOptions;
use crate::json::{self, Value};
use crate::runtime::connect::{self as runtime, PasswordLogins, PullReport, PullSettings};
use crate::runtime::host_sync::{self, Host};
use crate::runtime::scheduler::{Entry, Scheduler};

const PROVIDER_NAMES: &str = "garmin, polar, whoop, withings, ultrahuman, or google";

fn provider_named(name: &str) -> Result<ProviderId, Failure> {
    ProviderId::from_name(name).ok_or_else(|| {
        refuse(format!(
            "{name} is not a provider ath connects to. Name one of {PROVIDER_NAMES}, or see ath connect list"
        ))
    })
}

fn now_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Now for provider connections: the injected time, or the clock.
fn connect_now(context: &Context<'_>) -> i64 {
    context.services.connect_now.unwrap_or_else(now_seconds)
}

/// The provider addresses, published or on a test server.
fn endpoints(context: &Context<'_>, provider: ProviderId) -> Result<oauth::Endpoints, Failure> {
    let root = context.connect_root()?;
    Ok(runtime::endpoints(provider, root.as_deref())?)
}

fn waiter(context: &Context<'_>) -> Rc<dyn Waiter> {
    context.services.connect_waiter.clone().unwrap_or_else(|| Rc::new(RealWaiter::default()))
}

/// Run `body` with the logins in the password store.
fn with_logins<T>(context: &mut Context<'_>, body: impl FnOnce(&PasswordLogins<'_>) -> T) -> T {
    let store = context.secret_store();
    let env = context.io.env.clone();
    let environment = CommandEnvironment(&env);
    let logins = PasswordLogins { store: &*store, env: &environment };
    body(&logins)
}

// ---- ath connect -----------------------------------------------------------

/// `ath connect <provider>`.
pub fn connect(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let provider = provider_named(args.path.get(1).copied().unwrap_or_default())?;
    let connection = provider.connection();
    let json = args.flag("json");
    for note in connection.notes {
        context.note(&format!("ath: {note}"));
    }
    match connection.sign_in {
        SignIn::PersonalKey { .. } => connect_garmin(context, json),
        SignIn::OAuth(_) => connect_oauth(context, args, provider, json),
    }
}

fn connect_garmin(context: &mut Context<'_>, json: bool) -> CommandResult {
    let provider = ProviderId::Garmin;
    let key =
        match context.env(crate::runtime::keyring::GARMIN_KEY_VARIABLE).map(str::trim).filter(|key| !key.is_empty()) {
            Some(key) => key.to_string(),
            None => {
                let prompt = crate::runtime::keyring::KeyAccount::Garmin.prompt();
                context.ask_secret(&prompt).map_err(|refusal| refuse(refusal.message))?.trim().to_string()
            }
        };
    if key.is_empty() {
        return Err(refuse("no key was entered, so nothing was saved."));
    }
    let endpoints = endpoints(context, provider)?;
    let client = Client::new(provider.label());
    let now = connect_now(context);
    athleticstandard_connect::garmin_key::exchange(&client, &endpoints.token, &key)
        .map_err(|error| refuse(format!("Garmin did not accept the key, so nothing was saved: {error}")))?;
    with_logins(context, |logins| -> Result<(), Failure> {
        logins.store.set(crate::runtime::keyring::GARMIN_ACCOUNT, &key).map_err(|refusal| refuse(refusal.message))?;
        let state = Login { connected_at: Some(now), ..Login::default() };
        logins.save(provider, &state).map_err(refuse)
    })?;
    finish_connect(context, provider, json)
}

fn finish_connect(context: &mut Context<'_>, provider: ProviderId, json: bool) -> CommandResult {
    if json {
        return context.say_json(&object(vec![
            ("provider", Value::String(provider.as_str().into())),
            ("connected", Value::Bool(true)),
            ("sync_on", Value::Bool(false)),
        ]));
    }
    context.say(&format!(
        "connected {}. Nothing was read yet: run ath pull {provider}. Scheduled pulls stay off until you run ath sync on {provider}.",
        provider.label()
    ))
}

fn connect_oauth(context: &mut Context<'_>, args: &Args, provider: ProviderId, json: bool) -> CommandResult {
    let connection = provider.connection();
    let oauth = *connection.oauth().expect("an OAuth provider");
    let saved = with_logins(context, |logins| logins.load(provider)).unwrap_or_default();
    let client_id = match args.value("client_id").map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => id.to_string(),
        None => saved
            .client_id
            .clone()
            .ok_or_else(|| refuse(format!("name your own {} app's client ID with --client-id", connection.label)))?,
    };
    let secret = match (&saved.client_id, &saved.client_secret) {
        (Some(id), Some(secret)) if *id == client_id => secret.clone(),
        _ => {
            let prompt = crate::runtime::keyring::KeyAccount::Provider(provider).prompt();
            context.ask_secret(&prompt).map_err(|refusal| refuse(refusal.message))?.trim().to_string()
        }
    };
    if secret.is_empty() {
        return Err(refuse("no client secret was entered, so nothing was saved."));
    }
    let endpoints = endpoints(context, provider)?;
    let state = oauth::random_text();
    let pkce = oauth.pkce.then(Pkce::new);
    let opener = context.services.open_browser;
    let person = context.services.person.clone();
    let purpose = format!("sign in to {} and let ath read your data", connection.label);
    let (code, redirect_uri) = match oauth.redirect {
        Redirect::Loopback => {
            let port = context.services.connect_callback_port.unwrap_or(CALLBACK_PORT);
            let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|_| {
                refuse(format!("port {port} on this computer is in use, so ath cannot wait for the browser. Close what uses it and try again"))
            })?;
            let redirect =
                oauth::loopback_redirect(listener.local_addr().map(|address| address.port()).unwrap_or(port));
            let address = oauth::authorize_address(&oauth, &endpoints, &client_id, &redirect, &state, pkce.as_ref());
            context.note(&format!("ath: opening your browser to sign in to {}.", connection.label));
            context.note(&format!("ath: if the browser does not open, visit this address:\n{address}"));
            // Through the MCP connector, the chat app opens the link, and a
            // declined link ends the wait at once.
            let mut open = move || match &person {
                Some(person) => person.open(&address, &purpose),
                None => {
                    let _ = opener(&address);
                    Ok(())
                }
            };
            let code = oauth::wait_for_code(listener, &state, oauth::SIGN_IN_WAIT, &mut open)?;
            (code, redirect)
        }
        Redirect::PasteBack => {
            let redirect = args
                .value("redirect_uri")
                .map(str::to_string)
                .or_else(|| saved.redirect_uri.clone())
                .ok_or_else(|| {
                    refuse(format!(
                        "{} refuses local addresses. Register an HTTPS address you control with your app and name it with --redirect-uri",
                        connection.label
                    ))
                })?;
            if !redirect.starts_with("https://") {
                return Err(refuse("the redirect address must start with https://"));
            }
            let address = oauth::authorize_address(&oauth, &endpoints, &client_id, &redirect, &state, pkce.as_ref());
            context.note(&format!("ath: opening your browser to sign in to {}.", connection.label));
            context.note(&format!("ath: if the browser does not open, visit this address:\n{address}"));
            let question = "Paste the address the browser landed on: ";
            let pasted = match &person {
                // The address holds a one-time code, so a page takes it, not the chat.
                Some(person) => {
                    person.open(&address, &purpose).map_err(refuse)?;
                    Some(person.paste(question).map_err(refuse)?)
                }
                None => {
                    let _ = opener(&address);
                    context.ask(question)
                }
            }
            .filter(|text| !text.is_empty())
            .ok_or_else(|| refuse("no address was pasted, so nothing was saved"))?;
            (oauth::code_from_address(&pasted, &state)?, redirect)
        }
    };
    let client = Client::new(connection.label);
    let credentials = Credentials { client_id: &client_id, client_secret: &secret };
    let answer = oauth::exchange_code(&client, &oauth, &endpoints, credentials, &code, &redirect_uri, pkce.as_ref())?;
    if oauth.register_user {
        let member = format!("ath-{}", &oauth::random_text()[..16]);
        oauth::register_user(&client, &endpoints, &answer.access_token, &member)?;
    }
    let now = connect_now(context);
    let mut login = Login {
        client_id: Some(client_id),
        client_secret: Some(secret),
        redirect_uri: (oauth.redirect == Redirect::PasteBack).then_some(redirect_uri),
        connected_at: Some(now),
        ..Login::default()
    };
    login.absorb(answer, now);
    with_logins(context, |logins| logins.save(provider, &login)).map_err(refuse)?;
    finish_connect(context, provider, json)
}

/// `ath connect list`.
pub fn list(context: &mut Context<'_>, args: &Args) -> CommandResult {
    if args.flag("json") {
        return context.say_json(&sync_table::rows_json());
    }
    context.say(&sync_table::text())
}

/// `ath connect status`.
pub fn status(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let env = context.io.env.clone();
    let entries = Scheduler::for_this_computer(&CommandEnvironment(&env)).and_then(|scheduler| scheduler.list());
    let entries = entries.unwrap_or_default();
    let now = connect_now(context);
    let mut rows = Vec::new();
    for provider in ProviderId::ALL {
        let login = with_logins(context, |logins| logins.load(provider));
        let scheduled: Vec<Value> = entries
            .iter()
            .filter(|entry| entry.provider == provider.as_str())
            .map(|entry| Value::String(entry.database.clone()))
            .collect();
        let state = match &login {
            None => "not connected",
            Some(login) if login.reconnect_needed => "sign in again",
            Some(login) if login.is_signed_in() => "connected",
            Some(_) => "not connected",
        };
        let expires = login
            .as_ref()
            .and_then(|login| login.expires_at)
            .map(|at| chrono::DateTime::from_timestamp(at, 0).map(|time| time.to_rfc3339()).unwrap_or_default());
        let token_expired = login.as_ref().and_then(|login| login.expires_at).is_some_and(|at| at <= now);
        rows.push(object(vec![
            ("provider", Value::String(provider.as_str().into())),
            ("state", Value::String(state.into())),
            ("token_expires_at", expires.map(Value::String).unwrap_or(Value::Null)),
            ("token_expired", Value::Bool(token_expired)),
            ("scheduled_pulls", Value::Array(scheduled)),
        ]));
    }
    if args.flag("json") {
        return context.say_json(&Value::Array(rows));
    }
    for row in &rows {
        let provider = row["provider"].as_str().unwrap_or_default();
        let mut line = format!("{provider:<11} {}", row["state"].as_str().unwrap_or_default());
        let pulls = row["scheduled_pulls"].as_array().map_or(0, Vec::len);
        if pulls > 0 {
            line.push_str(&format!("; scheduled pulls: {pulls} (ath sync off {provider})"));
        }
        if row["state"] == "sign in again" {
            line.push_str(&format!(": run ath connect {provider}"));
        }
        context.say(&line)?;
    }
    context.say("No key, token, or secret is printed.")
}

// ---- ath disconnect --------------------------------------------------------

/// `ath disconnect <provider>`.
pub fn disconnect(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let provider = provider_named(args.argument("provider").unwrap_or_default())?;
    let connection = provider.connection();
    let login = with_logins(context, |logins| logins.load(provider));
    let mut lines = Vec::new();
    let mut cancelled = "not_connected";
    if let Some(login) = &login {
        let endpoints = endpoints(context, provider)?;
        let client = Client::new(connection.label);
        match oauth::revoke(&client, connection, &endpoints, login) {
            Ok(Revoked::Done) => {
                cancelled = "cancelled";
                lines.push(format!("cancelled the {} login at {}.", connection.label, connection.label));
            }
            Ok(Revoked::NotOffered) => {
                cancelled = "not_offered";
                lines.push(format!(
                    "{} gives no way for an app to cancel a login. Remove it in your {} account settings.",
                    connection.label, connection.label
                ));
            }
            Err(error) => {
                cancelled = "failed";
                lines.push(format!(
                    "the login was not cancelled at {} ({error}). Remove it in your {} account settings.",
                    connection.label, connection.label
                ));
            }
        }
    }
    with_logins(context, |logins| logins.delete(provider));
    lines.push(format!("deleted the {} login from the password store. Records already pulled stay.", connection.label));
    let env = context.io.env.clone();
    let mut removed = Vec::new();
    if let Ok(scheduler) = Scheduler::for_this_computer(&CommandEnvironment(&env)) {
        for entry in
            scheduler.list().unwrap_or_default().into_iter().filter(|entry| entry.provider == provider.as_str())
        {
            scheduler.remove(&entry)?;
            removed.push(entry.database);
        }
    }
    if !removed.is_empty() {
        lines.push(format!("switched off {} scheduled pull(s) of {}.", removed.len(), connection.label));
    }
    if args.flag("json") {
        return context.say_json(&object(vec![
            ("provider", Value::String(provider.as_str().into())),
            ("cancelled_at_provider", Value::String(cancelled.into())),
            ("deleted", Value::Bool(true)),
            ("scheduled_pulls_removed", Value::Array(removed.into_iter().map(Value::String).collect())),
        ]));
    }
    context.say(&lines.join("\n"))
}

// ---- ath pull --------------------------------------------------------------

fn day(args: &Args, name: &str) -> Result<Option<NaiveDate>, Failure> {
    match args.value(name) {
        None => Ok(None),
        Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map(Some)
            .map_err(|_| refuse(format!("--{name} must be a day such as 2026-01-31, not {text}"))),
    }
}

/// `ath pull [provider] [--all] [--from] [--to] [--yes] [--json]`.
pub fn pull(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let named = args.argument("provider");
    if args.value("date").is_some() {
        if args.flag("all") || args.value("from").is_some() || args.value("to").is_some() {
            return Err(refuse("--date reads one Garmin day; it is not used with --all, --from, or --to"));
        }
        if named != Some("garmin") {
            // The 2.1.0 words: --date reads Garmin's personal connection only.
            return Err(refuse("pull currently reads garmin"));
        }
        return super::routes::pull_one_day(context, args);
    }
    let providers: Vec<ProviderId> = match (named, args.flag("all")) {
        (Some(_), true) => return Err(refuse("name one provider or pass --all, not both")),
        (Some(name), false) => vec![provider_named(name)?],
        (None, true) => {
            let connected: Vec<ProviderId> = ProviderId::ALL
                .into_iter()
                .filter(|provider| with_logins(context, |logins| logins.is_connected(*provider)))
                .collect();
            if connected.is_empty() {
                return Err(refuse("no provider is connected. See ath connect list"));
            }
            connected
        }
        (None, false) => return Err(refuse(format!("name a provider ({PROVIDER_NAMES}) or pass --all"))),
    };
    let (from, to) = (day(args, "from")?, day(args, "to")?);
    if let (Some(from), Some(to)) = (from, to) {
        if from > to {
            return Err(refuse("--from is after --to, so there is nothing to read"));
        }
    }
    let write = args.flag("yes");
    let json = args.flag("json");
    let now = connect_now(context);
    let today = chrono::DateTime::from_timestamp(now, 0).map(|time| time.date_naive()).unwrap_or_default();
    let path = context.find_database(args.value("file"))?;
    let waiter = waiter(context);
    let mut plans = Vec::new();
    for provider in &providers {
        plans.push((*provider, endpoints(context, *provider)?));
    }
    let store_handle = context.secret_store();
    let env = context.io.env.clone();
    with_store_at(context, &path, json, Open::Write, |context, store, _| {
        let environment = CommandEnvironment(&env);
        let logins = PasswordLogins { store: &*store_handle, env: &environment };
        let mut reports = Vec::new();
        let mut secrets: Vec<String> = Vec::new();
        for (provider, endpoints) in plans {
            let settings = PullSettings {
                provider,
                endpoints,
                logins: &logins,
                waiter: &*waiter,
                now_seconds: now,
                today,
                from,
                to,
                write,
                options: ImportOptions::default(),
            };
            let (report, used) = runtime::pull(store, &settings)?;
            secrets.extend(used);
            if let Some(login) = logins.load(provider) {
                secrets.extend(login.secrets().into_iter().map(str::to_string));
            }
            reports.push(report);
        }
        let failed = reports.iter().any(|report| report.stopped.is_some() || !report.errors.is_empty());
        let output = if json {
            json::to_pretty(&object(vec![
                ("providers", json::to_value(&reports)),
                ("write_confirmed", Value::Bool(write)),
            ]))
        } else {
            render_pull(&reports, write)
        };
        if secrets.iter().filter(|secret| secret.len() >= 4).any(|secret| output.contains(secret.as_str())) {
            return Err(refuse("refusing to print a result that holds a key or token"));
        }
        context.say(&output)?;
        if failed {
            return Err(Failure::Exit(1));
        }
        Ok(())
    })
}

fn render_pull(reports: &[PullReport], written: bool) -> String {
    let mut lines = Vec::new();
    for report in reports {
        lines.push(format!("{} pull", report.provider));
        for kind in &report.kinds {
            lines.push(format!(
                "  {} {} to {}: {} new, {} changed, {} unchanged",
                kind.kind, kind.from, kind.to, kind.new, kind.changed, kind.unchanged
            ));
            if kind.capped {
                lines.push(format!(
                    "    the provider keeps no older {} data, so the pull starts on {}",
                    kind.kind, kind.from
                ));
            }
            for line in &kind.left_out {
                lines.push(format!("    left out: {line}"));
            }
            for failed in &kind.failed_days {
                lines.push(format!(
                    "    not read: {failed}, because the provider answered with an error; the next pull tries again"
                ));
            }
        }
        for error in &report.errors {
            lines.push(format!("  not read: {error}"));
        }
        if let Some(stopped) = &report.stopped {
            lines.push(format!("  stopped: {stopped}"));
        }
    }
    lines.push(if written { "written".to_string() } else { super::routes::NOTHING_WRITTEN.to_string() });
    lines.join("\n")
}

// ---- ath sync --------------------------------------------------------------

/// The providers a sync service fetches for this record, when the database
/// is a local copy of a record on a host.
fn services_fetching(context: &mut Context<'_>, database: &std::path::Path) -> Result<Vec<String>, Failure> {
    if !host_sync::connection_file(database).exists() {
        return Ok(Vec::new());
    }
    let connection = host_sync::read_connection(database)?;
    let token = super::host::access_token(context, &connection)?;
    let host = Host::new(&connection.host_url, &token);
    let path = format!("/v1/athletes/{}/service-grants", connection.athlete_id);
    let grants = host.get_json(&path, "reading the sync services").map_err(|error| {
        refuse(format!(
            "ath could not check whether a sync service fetches this provider ({error}), so scheduled pulls stay off"
        ))
    })?;
    Ok(runtime::providers_from_grants(&grants, connect_now(context)))
}

fn scheduler(context: &Context<'_>) -> Result<Scheduler, Failure> {
    let env = context.io.env.clone();
    Ok(Scheduler::for_this_computer(&CommandEnvironment(&env))?)
}

/// `ath sync on <provider>`.
pub fn sync_on(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let provider = provider_named(args.argument("provider").unwrap_or_default())?;
    let database = context.find_database(args.value("file"))?;
    if !with_logins(context, |logins| logins.is_connected(provider)) {
        return Err(refuse(format!("{} is not connected. Run ath connect {provider} first", provider.label())));
    }
    runtime::refuse_if_service_fetches(provider, &services_fetching(context, &database)?)?;
    let scheduler = scheduler(context)?;
    let entry = Entry::new(provider.as_str(), &database);
    let json = args.flag("json");
    let yes = args.flag("yes");
    if scheduler.list()?.iter().any(|known| known.label == entry.label) {
        if json {
            return context.say_json(&sync_on_value(provider, &entry, &scheduler, true, ("already_on", true)));
        }
        return context.say(&format!(
            "scheduled pulls of {} are already on for {}. Switch them off with ath sync off {provider}",
            provider.label(),
            entry.database
        ));
    }
    if !json {
        context.say(&format!(
            "This adds an entry to {}. Every {} hours it runs:\n  {}\nIt reads your {} data while nobody watches, and writes it into {}.\nSwitch it off at any time with ath sync off {provider}.",
            scheduler.name(),
            entry.every_hours,
            entry.command(),
            provider.label(),
            entry.database
        ))?;
    }
    // `--json` alone is a preview, as rule S18 makes it. With `--yes` too, the
    // athlete asked to switch it on, as `ath pull --json --yes` writes (D358).
    // The MCP connector saves this way (D406).
    if !context.confirm(
        Confirm { yes, dry_run: false, json: json && !yes },
        &format!("Switch on scheduled pulls of {}?", provider.label()),
    )? {
        if json {
            return context.say_json(&sync_on_value(provider, &entry, &scheduler, false, ("write_confirmed", false)));
        }
        return context.say("nothing changed");
    }
    let program = std::env::current_exe().map_err(|_| refuse("the path of this ath program is not known"))?;
    scheduler.install(&entry, &program)?;
    if json {
        return context.say_json(&sync_on_value(provider, &entry, &scheduler, true, ("write_confirmed", true)));
    }
    context.say(&format!(
        "scheduled pulls of {} are on, every {} hours through {}. Switch them off with ath sync off {provider}",
        provider.label(),
        entry.every_hours,
        scheduler.name()
    ))
}

/// What `ath sync on --json` prints: whether scheduled pulls are on, the entry
/// the scheduler holds or would hold, and one more flag. A preview shows the
/// same entry its save adds (spec section 12.4).
fn sync_on_value(provider: ProviderId, entry: &Entry, scheduler: &Scheduler, on: bool, flag: (&str, bool)) -> Value {
    object(vec![
        ("provider", Value::String(provider.as_str().into())),
        ("sync_on", Value::Bool(on)),
        ("database", Value::String(entry.database.clone())),
        ("every_hours", Value::from(entry.every_hours)),
        ("scheduler", Value::String(scheduler.name().into())),
        ("command", Value::String(entry.command())),
        (flag.0, Value::Bool(flag.1)),
    ])
}

/// `ath sync off <provider>`.
pub fn sync_off(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let provider = provider_named(args.argument("provider").unwrap_or_default())?;
    let scheduler = scheduler(context)?;
    let mut removed = Vec::new();
    for entry in scheduler.list()?.into_iter().filter(|entry| entry.provider == provider.as_str()) {
        scheduler.remove(&entry)?;
        removed.push(entry.database);
    }
    if args.flag("json") {
        return context.say_json(&object(vec![
            ("provider", Value::String(provider.as_str().into())),
            ("removed", Value::Array(removed.into_iter().map(Value::String).collect())),
        ]));
    }
    if removed.is_empty() {
        return context.say(&format!("no scheduled pull of {} was on.", provider.label()));
    }
    context.say(&format!("switched off scheduled pulls of {} for:\n  {}", provider.label(), removed.join("\n  ")))
}

/// `ath sync status`.
pub fn sync_status(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let scheduler = scheduler(context)?;
    let entries = scheduler.list()?;
    if args.flag("json") {
        return context.say_json(&object(vec![
            ("scheduler", Value::String(scheduler.name().into())),
            ("entries", json::to_value(&entries)),
        ]));
    }
    if entries.is_empty() {
        return context.say("No scheduled pulls. They stay off until you run ath sync on <provider>.");
    }
    let mut lines = vec![format!("Scheduled pulls through {}:", scheduler.name())];
    for entry in &entries {
        lines.push(format!(
            "  {} every {} hours into {}. Off: ath sync off {}",
            entry.provider, entry.every_hours, entry.database, entry.provider
        ));
    }
    context.say(&lines.join("\n"))
}
