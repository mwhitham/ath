//! `ath host`: a local copy of a record on a host (D313).
//!
//! `connect` signs the owner in through the browser and downloads the record
//! into a new database. `sync` keeps it in step. Every other command works on
//! the local copy offline. The refresh token is kept in the password store;
//! `ATH_HOST_TOKEN`, an access token, takes its place for scripts.

use std::path::{Path, PathBuf};

use crate::cli::parse::Args;
use crate::cli::runtime::{refuse, CommandResult, Context, Failure};
use crate::json;
use crate::package::sync::Keep;
use crate::runtime::host_sync::{self, Host, HostConnection};
use crate::runtime::sign_in::{self, Provider};

/// An access token from the environment, for scripts. It wins over the
/// password store.
pub const HOST_TOKEN_VARIABLE: &str = "ATH_HOST_TOKEN";

fn database_for(context: &Context<'_>, args: &Args) -> Result<PathBuf, Failure> {
    context.find_database(args.value("file"))
}

/// When set, `ath` never opens a browser. It prints the address instead, for a
/// computer with no screen or a session over SSH.
pub const NO_BROWSER_VARIABLE: &str = "ATH_NO_BROWSER";

pub fn open_system_browser(address: &str) -> Result<(), String> {
    if std::env::var_os(NO_BROWSER_VARIABLE).is_some_and(|value| !value.is_empty()) {
        return Err(format!("{NO_BROWSER_VARIABLE} is set, so no browser was opened"));
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut command = std::process::Command::new("open");
        command.arg(address);
        command
    } else if cfg!(windows) {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", "", address]);
        command
    } else {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(address);
        command
    };
    // Some openers, such as xdg-open on a desktop it does not know, run the
    // browser in the foreground. So nothing waits for the opener to end.
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Sign in through the browser. Returns the tokens and the provider used.
fn browser_sign_in(
    context: &mut Context<'_>,
    host_url: &str,
    client_id: &str,
    issuer: Option<&str>,
) -> Result<(sign_in::Tokens, Provider), Failure> {
    let (resource, named) = sign_in::host_resource(host_url)?;
    let provider = sign_in::discover(issuer.unwrap_or(&named))?;
    let tokens = sign_in_with(context, &provider, client_id, &resource)?;
    Ok((tokens, provider))
}

/// Sign in through the browser with a provider already found, asking for
/// tokens for `resource`. Through the MCP connector, the chat app opens the
/// link (D386).
pub(crate) fn sign_in_with(
    context: &mut Context<'_>,
    provider: &Provider,
    client_id: &str,
    resource: &str,
) -> Result<sign_in::Tokens, Failure> {
    context.note("ath: opening your browser to sign in to the host.");
    let opener = context.services.open_browser;
    let person = context.services.person.clone();
    // Through the MCP connector, the chat app is given the link instead.
    let terminal = person.is_none();
    let mut show = |address: &str| {
        if terminal {
            context.note(&format!("ath: if the browser does not open, visit this address:\n{address}"));
        }
    };
    let mut open = move |address: &str| -> crate::Result<()> {
        if let Some(person) = &person {
            return person.open(address, "sign in to the host").map_err(crate::Error::refused);
        }
        let _ = opener(address);
        Ok(())
    };
    Ok(sign_in::sign_in_showing(provider, client_id, resource, &mut show, &mut open, sign_in::SIGN_IN_WAIT)?)
}

fn save_refresh_token(context: &mut Context<'_>, host_url: &str, athlete_id: &str, tokens: &sign_in::Tokens) {
    if let Some(refresh) = &tokens.refresh_token {
        let account = sign_in::account(host_url, athlete_id);
        if let Err(error) = context.secret_store().set(&account, refresh) {
            context.note(&format!(
                "ath: warning: the sign-in could not be saved in the password store ({}). Sign in again with ath host sign-in before the next sync",
                error.message
            ));
        }
    }
}

/// An access token for a connected database: the environment's, or a new one
/// from the saved refresh token.
pub(super) fn access_token(context: &mut Context<'_>, connection: &HostConnection) -> Result<String, Failure> {
    if let Some(token) = context.env(HOST_TOKEN_VARIABLE).filter(|token| !token.is_empty()) {
        return Ok(token.to_string());
    }
    let account = sign_in::account(&connection.host_url, &connection.athlete_id);
    let again = "Sign in again with ath host sign-in";
    let saved = context
        .secret_store()
        .get(&account)
        .ok_or_else(|| refuse(format!("No saved sign-in for this host. {again}")))?;
    let client_id =
        connection.client_id.as_deref().ok_or_else(|| refuse(format!("The connection names no app ID. {again}")))?;
    let (resource, named) = sign_in::host_resource(&connection.host_url)?;
    let provider = sign_in::discover(connection.issuer.as_deref().unwrap_or(&named))?;
    let tokens = sign_in::refresh(&provider, client_id, &resource, &saved)
        .map_err(|error| refuse(format!("{error}. {again}")))?;
    save_refresh_token(context, &connection.host_url, &connection.athlete_id, &tokens);
    Ok(tokens.access_token)
}

/// The host address a command was given, which a sign-in may go to: `https://`,
/// or plain `http://` only to exactly 127.0.0.1, localhost, or [::1].
/// `http://localhost.example.org` is a name on the internet.
fn checked_host_url(args: &Args) -> Result<String, Failure> {
    let host_url = args.argument("url").unwrap_or_default().trim_end_matches('/').to_string();
    if !crate::mcp::computer::allowed_address(&host_url) {
        return Err(refuse("A host address must start with https://, or name this computer for a test host"));
    }
    Ok(host_url)
}

/// `ath host connect <url>`.
pub fn connect(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let host_url = checked_host_url(args)?;
    let database = context.resolve(args.value("to").unwrap_or(crate::cli::runtime::DEFAULT_FILENAME));
    // Checked before the sign-in too, so nobody signs in only to be refused.
    if database.exists() {
        return Err(refuse(format!(
            "{} already exists. Connect to a new file, so no local record is replaced",
            database.display()
        )));
    }
    let issuer = args.value("issuer");
    let client_id = args.value("client_id");
    let (token, tokens, provider) = match context.env(HOST_TOKEN_VARIABLE).filter(|token| !token.is_empty()) {
        Some(token) => (token.to_string(), None, None),
        None => {
            let client_id = client_id
                .ok_or_else(|| refuse("Name the app ID the host's sign-in provider gave ath with --client-id"))?;
            let (tokens, provider) = browser_sign_in(context, &host_url, client_id, issuer)?;
            (tokens.access_token.clone(), Some(tokens), Some(provider))
        }
    };
    let connected = host_sync::connect(
        &Host::new(&host_url, &token),
        args.value("athlete"),
        &database,
        provider.as_ref().map(|provider| provider.issuer.as_str()).or(issuer),
        client_id,
    )?;
    if let Some(tokens) = &tokens {
        save_refresh_token(context, &host_url, &connected.athlete_id, tokens);
    }
    if args.flag("json") {
        return context.say_json(&json::to_value(&connected));
    }
    context.say(&format!(
        "connected {} to record {} on {host_url}\n{} records at database revision {}. Every ath command now works on this copy, offline too; run ath host sync to send and receive changes.",
        connected.database, connected.athlete_id, connected.record_count, connected.database_revision
    ))
}

/// `ath host test-kit <url>`: does the host let the owner take the complete
/// record away (D314)? Exits 1 when a required check fails.
pub fn test_kit(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let host_url = checked_host_url(args)?;
    let token = match context.env(HOST_TOKEN_VARIABLE).filter(|token| !token.is_empty()) {
        Some(token) => token.to_string(),
        None => {
            let client_id = args
                .value("client_id")
                .ok_or_else(|| refuse("Name the app ID the host's sign-in provider gave ath with --client-id"))?;
            browser_sign_in(context, &host_url, client_id, args.value("issuer"))?.0.access_token
        }
    };
    let host = Host::new(&host_url, &token);
    let athlete = host_sync::owned_record(&host, args.value("athlete"))?;
    let folder = std::env::temp_dir().join(format!("ath-host-test-kit-{}", uuid::Uuid::now_v7().simple()));
    crate::files::create_private_dir_all(&folder)?;
    let report = crate::runtime::host_kit::run(&host, &host_url, &athlete, args.flag("write"), &folder);
    let _ = std::fs::remove_dir_all(&folder);
    let report = report?;
    if args.flag("json") {
        context.say_json(&json::to_value(&report))?;
    } else {
        let mut lines = vec![format!("host test kit for record {athlete} on {host_url}")];
        for check in &report.checks {
            let mark = match (check.passed, check.required) {
                (true, _) => "pass",
                (false, true) => "FAIL",
                (false, false) => "not met (optional)",
            };
            lines.push(format!(
                "{mark}: {}
      {}",
                check.question, check.detail
            ));
        }
        lines.push(if report.passed {
            "The host passes: the owner can take the complete record away.".into()
        } else {
            "The host does not pass the test kit.".into()
        });
        context.say(&lines.join("\n"))?;
    }
    if report.passed {
        Ok(())
    } else {
        Err(Failure::Exit(1))
    }
}

/// `ath host sign-in`: sign in again for a connected database.
pub fn sign_in_again(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let database = database_for(context, args)?;
    let connection = host_sync::read_connection(&database)?;
    let client_id = connection
        .client_id
        .clone()
        .ok_or_else(|| refuse("The connection names no app ID; connect again with ath host connect --client-id"))?;
    let (tokens, _) = browser_sign_in(context, &connection.host_url, &client_id, connection.issuer.as_deref())?;
    save_refresh_token(context, &connection.host_url, &connection.athlete_id, &tokens);
    context.say(&format!("signed in to {} for record {}", connection.host_url, connection.athlete_id))
}

fn render_sync(report: &host_sync::SyncReport) -> String {
    let mut lines = vec![format!("received {} changed records; sent {}", report.received, report.sent)];
    if !report.deleted.is_empty() {
        lines.push(format!("deleted as on the host: {}", report.deleted.join(", ")));
    }
    if !report.erased.is_empty() {
        lines.push(format!("erased as on the host: {}", report.erased.join(", ")));
    }
    for id in &report.held {
        lines.push(format!(
            "record {id} changed here and on the host. It stays as it is here and is not sent. Choose with ath host resolve {id} --keep host, or --keep mine"
        ));
    }
    if report.host_moved_on {
        lines.push("the host changed again while this copy was sending; sync again to receive it".into());
    }
    lines.join("\n")
}

/// `ath host sync`.
pub fn sync(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let database = database_for(context, args)?;
    let connection = host_sync::read_connection(&database)?;
    let token = access_token(context, &connection)?;
    let report = host_sync::sync(&Host::new(&connection.host_url, &token), &database)?;
    if args.flag("json") {
        return context.say_json(&json::to_value(&report));
    }
    context.say(&render_sync(&report))
}

/// `ath host status`.
pub fn status(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let database = database_for(context, args)?;
    let status = host_sync::status(&database)?;
    if args.flag("json") {
        return context.say_json(&json::to_value(&status));
    }
    let mut lines = vec![
        format!("record {} on {}", status.athlete_id, status.host_url),
        format!("received up to host database revision {}", status.received_revision),
        format!("changed here and not sent yet: {} records", status.unsent),
    ];
    for id in &status.held {
        lines.push(format!("waiting for your choice: {id} (ath host resolve {id} --keep host|mine)"));
    }
    context.say(&lines.join("\n"))
}

/// `ath host resolve <record-id> --keep host|mine`.
pub fn resolve(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let database = database_for(context, args)?;
    let record_id = args.argument("record-id").unwrap_or_default().to_string();
    let keep = match args.value("keep") {
        Some("host") => Keep::Theirs,
        Some("mine") => Keep::Mine,
        _ => return Err(refuse("--keep must be host or mine")),
    };
    host_sync::resolve(&database, &record_id, keep)?;
    let message = match keep {
        Keep::Theirs => format!("record {record_id} now holds the host's version"),
        Keep::Mine => format!(
            "record {record_id} holds the host's history with your version on top; the next ath host sync sends it"
        ),
    };
    if args.flag("json") {
        return context.say_json(&serde_json::json!({ "record_id": record_id, "kept": args.value("keep") }));
    }
    context.say(&message)
}

/// `ath host disconnect`: forget the host. The local copy stays as it is.
pub fn disconnect(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let database = database_for(context, args)?;
    let connection = host_sync::read_connection(&database)?;
    if !connection.held.is_empty() && !args.flag("yes") {
        return Err(refuse(format!(
            "{} records are waiting for your choice. Resolve them first, or pass --yes to drop the host's versions of them",
            connection.held.iter().map(|held| held.records.len()).sum::<usize>()
        )));
    }
    context.secret_store().delete(&sign_in::account(&connection.host_url, &connection.athlete_id));
    let base = crate::files::durable::parent_of(&database);
    for held in &connection.held {
        if let Some(folder) = Path::new(&held.package).parent() {
            let _ = std::fs::remove_dir_all(base.join(folder));
        }
    }
    std::fs::remove_file(host_sync::connection_file(&database))?;
    if args.flag("json") {
        return context.say_json(
            &serde_json::json!({ "database": database.display().to_string(), "disconnected": connection.host_url }),
        );
    }
    context.say(&format!(
        "{} is no longer connected to {}. The local copy stays as it is.",
        database.display(),
        connection.host_url
    ))
}
