//! This computer's link to a hosted connector (spec section 15.2): `ath mcp
//! link`, `ath mcp unlink`, and the link's part of `ath mcp status`.
//!
//! `ath mcp link <address>` reads the host's `/v1/capabilities` for its link
//! address and its public client for computers, signs the computer in through
//! the browser with that client, and checks that the host accepts the link.
//! Only then does it save the sign-in in the password store, the link in
//! `mcp.json`, and a login item that starts `ath mcp link --run` ([`relay`])
//! whenever the athlete logs in. Run again for the same host, it uses the saved
//! sign-in when the provider still accepts it, and starts the link again.
//!
//! Each run of `ath mcp link` makes a new link identity for this computer and
//! saves it with the link (D407). Its check tells the host that this computer
//! takes the record's link, so the computer that last ran `ath mcp link` keeps
//! the link, and an old computer with a copy of the record is refused when it
//! wakes. `ath mcp unlink` says goodbye with that identity, so the host forgets
//! only this computer's link.
//!
//! [`relay`]: super::relay

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::cli::parse::Args;
use crate::cli::runtime::{refuse, CommandResult, Context, Failure, VERSION};
use crate::json::Value;
use crate::runtime::scheduler::{LoginItem, Scheduler};
use crate::runtime::{sign_in, Environment};

use super::install::{self, Program};
use super::link::{CLOSE_REPLACED, CLOSE_UNLINKED, PROTOCOL};
use super::relay::{self, OpenError, Phase, CONNECT_WAIT};
use super::settings::{self, LinkSettings};

/// The login item's name in the scheduler. A computer has one link.
pub const LOGIN_ITEM: &str = "org.athleticstandard.mcp-link";

/// The login item that starts `ath mcp link --run`.
pub fn login_item(env: &BTreeMap<String, String>) -> LoginItem {
    let mut environment = Vec::new();
    // A systemd user service is not given the terminal's settings folder.
    if let Some(config) = env.get("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        environment.push(("XDG_CONFIG_HOME".to_string(), config.clone()));
    }
    LoginItem {
        label: LOGIN_ITEM.to_string(),
        arguments: vec!["mcp".into(), "link".into(), relay::RUN.into()],
        description: "keep this computer linked to a hosted connector".to_string(),
        remove_with: "ath mcp unlink".to_string(),
        environment,
    }
}

struct Env<'a>(&'a BTreeMap<String, String>);

impl Environment for Env<'_> {
    fn var(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
    }
}

fn scheduler(env: &BTreeMap<String, String>) -> Result<Scheduler, Failure> {
    Ok(Scheduler::for_this_computer(&Env(env))?)
}

/// The host name in an address such as `https://host.example:8443/path`, with
/// the brackets of an IPv6 address.
fn host_name(address: &str) -> String {
    let rest = address.split_once("://").map(|(_, rest)| rest).unwrap_or(address);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // A name before an `@` is a user name; the host comes after it.
    let authority = authority.rsplit('@').next().unwrap_or_default();
    if authority.starts_with('[') {
        authority.split(']').next().map(|name| format!("{name}]")).unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default().to_string()
    }
}

/// True for a host address `ath` may send a sign-in to: `https://` with a host
/// name, or plain `http://` only to exactly 127.0.0.1, localhost, or [::1], for
/// a test host on this computer.
pub fn allowed_address(address: &str) -> bool {
    if address.starts_with("https://") {
        !host_name(address).is_empty()
    } else {
        address.starts_with("http://") && relay::is_loopback(&host_name(address))
    }
}

/// The host's public address from what the athlete typed: the host itself,
/// or its `/mcp` address, which is what a chat app is given.
pub fn host_address(given: &str) -> Result<String, Failure> {
    let mut host = given.trim().trim_end_matches('/').to_string();
    if let Some(base) = host.strip_suffix("/mcp") {
        host = base.trim_end_matches('/').to_string();
    }
    if !allowed_address(&host) {
        return Err(refuse(
            "A host address must start with https://, or name this computer for a test host; nothing was changed",
        ));
    }
    Ok(host)
}

/// What the host offers a computer, from `/v1/capabilities`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    /// The WebSocket address a computer keeps open.
    pub links: String,
    /// The host's public client for computers.
    pub client_id: String,
    /// The athlete's account page.
    pub account: Option<String>,
}

/// Read and check what the host offers a computer.
pub fn offered(host: &str) -> Result<Offered, Failure> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build();
    let address = format!("{host}/v1/capabilities");
    let value: Value = agent
        .get(&address)
        .call()
        .map_err(|error| refuse(format!("Could not read the host's capabilities at {address}: {error}")))?
        .into_json()
        .map_err(|error| refuse(format!("The host's capabilities at {address} are not JSON: {error}")))?;
    let connector = value
        .get("connector")
        .filter(|connector| connector.is_object())
        .ok_or_else(|| refuse(format!("{host} runs no hosted connector, so there is nothing to link to")))?;
    let protocol = connector["link_protocol"].as_u64().unwrap_or(0);
    if protocol != u64::from(PROTOCOL) {
        return Err(refuse(format!(
            "{host} speaks link protocol {protocol}, and this ath speaks {PROTOCOL}. Update ath with ath --update, or ask the host's operator to update ath-host; nothing was changed"
        )));
    }
    let links = connector["links"]
        .as_str()
        .ok_or_else(|| refuse(format!("{host} names no link address for computers")))?
        .to_string();
    let (link_host, _) = relay::link_host(&links).map_err(refuse)?;
    if !link_host.eq_ignore_ascii_case(&host_name(host)) {
        return Err(refuse(format!(
            "{host} names a link address on another host, {links}, so this computer's sign-in is not sent there"
        )));
    }
    let client_id = connector["computer_client_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            refuse(format!(
                "{host} names no app for computers to sign in with, so this computer cannot link. Ask the host's operator to set connector.computer_client_id"
            ))
        })?
        .to_string();
    Ok(Offered { links, client_id, account: connector["account"].as_str().map(str::to_string) })
}

/// The `ath` program the login item starts: never a copy in npm's cache,
/// which npm can clear (spec section 14.3).
fn login_program(context: &mut Context<'_>) -> Result<LoginProgram, Failure> {
    let env = context.io.env.clone();
    match install::program_for(&env).map_err(refuse)? {
        Program::Ready { path, note } => {
            if let Some(note) = note {
                context.note(&format!("ath: note: {note}"));
            }
            Ok(LoginProgram::Ready(path))
        }
        Program::Fetched(manager) => {
            let words = install::install_words(manager).join(" ");
            // Installing needs the athlete's yes (spec section 14.3), and there
            // is no terminal to ask on.
            if !context.is_interactive() {
                return Err(refuse(format!(
                    "this ath was started from npm's cache, which npm can clear, so the link would stop starting when you log in. Install ath first with {words}, then run ath mcp link again; nothing was changed"
                )));
            }
            context.say(&format!(
                "This ath was started from npm's cache, which npm can clear. So the link keeps starting when you log in, ath will install ath {VERSION} for you, once the host accepts the link, with:\n  {words}"
            ))?;
            let answer = context.ask("Go ahead? [y] yes  [n] no ").unwrap_or_default();
            if !(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes")) {
                return Err(refuse("nothing was changed. Install ath, then run ath mcp link again"));
            }
            Ok(LoginProgram::Install(manager))
        }
    }
}

/// The program the login item will start: one that is installed, or one to
/// install after the link check works.
enum LoginProgram {
    Ready(PathBuf),
    Install(crate::runtime::update::PackageManager),
}

/// On Windows, stop a running link before an update installs. The link runs
/// the installed `ath.exe` in its window (D396), and Windows cannot replace a
/// program that is running. The run after the install starts it again.
/// Returns the line to show, or `None` when no link runs here.
pub fn stop_for_update(env: &BTreeMap<String, String>) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let link = settings::load(env).ok()?.link?;
    if relay::read_state(env).is_some_and(|state| state.phase == relay::Phase::Stopped) {
        return None;
    }
    scheduler(env).ok()?.stop_login_item(LOGIN_ITEM).ok()?;
    Some(format!(
        "ath: the link to {host} stops while the update installs, because Windows cannot replace a program that is running. It starts again when the update is done, or at your next login if the update fails. If it does not start, run ath mcp link {host} in your record's folder.",
        host = link.host
    ))
}

/// On Windows, a line for an install that `ath --update` only explains, such
/// as one made with Cargo or from a release archive: the link runs the
/// program the athlete is told to replace, so its window closes first.
/// `None` when no link runs here.
pub fn holds_program_note(env: &BTreeMap<String, String>) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let link = settings::load(env).ok()?.link?;
    if relay::read_state(env).is_some_and(|state| state.phase == relay::Phase::Stopped) {
        return None;
    }
    Some(format!(
        "ath: the link to {} runs this ath.exe, so close its \"Athletic Standard link\" window before you replace it. Then run ath --update to start it again.",
        link.host
    ))
}

/// A failure's message, for a line that goes on.
fn failure_text(failure: Failure) -> String {
    match failure {
        Failure::Refused(message) | Failure::NotConnected(message) => message,
        Failure::Exit(status) => format!("it ended with exit status {status}"),
    }
}

/// The message for a step of `ath mcp link` that fails after the host welcomed
/// its check. By then the host counts this computer, under its new identity,
/// as the one linked to the record, and has closed any other computer's link
/// of it (D407). So the message says so, not that nothing was changed.
/// `earlier_kept_old_identity` is true when the earlier link of the same
/// record kept its old identity, after a new browser sign-in: the host may
/// then refuse it until `ath mcp link` runs again.
fn after_the_check(error: &str, earlier_kept_old_identity: bool) -> String {
    let earlier = if earlier_kept_old_identity { EARLIER_MAY_BE_REFUSED } else { "" };
    // A password store's refusal ends with its own period.
    let error = error.trim_end_matches('.');
    format!(
        "{error}. The host already counts this computer as the one linked to this record, and disconnected any other computer that held the link. Fix the problem, then run ath mcp link again{earlier}"
    )
}

/// The message for a check of `ath mcp link` that fails after its hello was
/// sent, when the host did not answer in time or the connection ended. The
/// host may have acted on the hello already (D407), so the message does not
/// say that nothing was changed. `earlier_of_this_record` is true when the
/// earlier link on this computer is of the same record: it keeps its old
/// identity, which the host may refuse now.
fn after_the_hello(error: &str, earlier_of_this_record: bool) -> String {
    let earlier = if earlier_of_this_record { EARLIER_MAY_BE_REFUSED } else { "" };
    format!(
        "{error}. The host may already count this computer as the one linked to this record, and may have disconnected another computer that held the link. Run ath mcp link again{earlier}"
    )
}

/// What a failed `ath mcp link` adds when the earlier link of the same record
/// kept an identity the host may no longer hold.
const EARLIER_MAY_BE_REFUSED: &str =
    ". Until then, the earlier link on this computer may be refused, because the host may count it as another computer";

fn now_utc() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// `ath mcp link <address>`.
pub fn link(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let json = args.flag("json");
    let host = host_address(args.argument("address").unwrap_or_default())?;
    let record = context.find_database(args.value("file"))?;
    let database_id = relay::database_id(&record).map_err(refuse)?;
    let env = context.io.env.clone();
    let store = context.secret_store();
    // A computer that cannot keep the link's sign-in stops before the
    // sign-in, and before the host's check, which would take the record's
    // link from another computer (D425).
    if let Err(missing) = store.can_save() {
        return Err(refuse(format!(
            "the link's sign-in cannot be kept: {missing}, then run ath mcp link again. Nothing was changed"
        )));
    }
    // Only the link is read now. Each save below changes the settings as they
    // are on disk then, so another command's change made while the browser
    // was open is kept.
    let previous = settings::load(&env).map_err(refuse)?.link;
    let offered = offered(&host)?;
    let (resource, issuer) = sign_in::host_resource(&host)?;
    let provider = sign_in::discover(&issuer)?;
    let wanted = login_program(context)?;
    let scheduler = scheduler(&env)?;
    let account = relay::account(&host);
    // A link that is running stops first, so two processes never use one
    // sign-in at the same time. Its login item stays until the new link
    // works, so a command that is interrupted, as with Ctrl-C during the
    // sign-in, leaves it to start at the next login. If this command fails,
    // the earlier link starts again now.
    if previous.is_some() {
        let _ = scheduler.stop_login_item(LOGIN_ITEM);
    }
    let restore = |context: &mut Context<'_>, failure: Failure| -> Failure {
        if previous.is_some() {
            if let Err(error) = scheduler.start_login_item(LOGIN_ITEM) {
                context.note(&format!("ath: warning: the earlier link could not be started again: {error}"));
            }
        }
        failure
    };
    let same_app = previous
        .as_ref()
        .is_some_and(|link| link.host == host && link.client_id == offered.client_id && link.issuer == issuer);
    let kept = if same_app { store.get(&account) } else { None };
    let refreshed =
        kept.as_ref().and_then(|saved| sign_in::refresh(&provider, &offered.client_id, &resource, saved).ok());
    // A provider may end the old refresh token when it gives a new one, so the
    // new one is saved at once: the earlier link needs it if this one fails.
    if let Some(next) = refreshed.as_ref().and_then(|tokens| tokens.refresh_token.as_deref()) {
        if let Err(error) = store.set(&account, next) {
            context.note(&format!("ath: warning: the new sign-in could not be saved in the password store: {error}"));
        }
    }
    let (tokens, signed_in) = match refreshed {
        Some(tokens) => (tokens, false),
        None => match crate::cli::commands::sign_in_with(context, &provider, &offered.client_id, &resource) {
            Ok(tokens) => (tokens, true),
            Err(failure) => return Err(restore(context, failure)),
        },
    };
    let Some(refresh_token) = tokens.refresh_token.clone().or(if signed_in { None } else { kept }) else {
        return Err(restore(
            context,
            refuse("The sign-in provider gave no refresh token, so this computer could not stay signed in. Ask the host's operator to let the computer app ask for offline_access; nothing was changed"),
        ));
    };
    // A new identity each time, so a computer that got a copy of this one's
    // settings folder does not count as this computer from now on.
    let computer_id = uuid::Uuid::new_v4().simple().to_string();
    let check = relay::hello(&database_id, Some(&computer_id), true);
    let same_record =
        |link: &LinkSettings| link.host == host && relay::database_id(&link.record).is_ok_and(|id| id == database_id);
    let earlier_of_this_record = previous.as_ref().is_some_and(same_record);
    match relay::open(&offered.links, &tokens.access_token, &check, CONNECT_WAIT) {
        Ok((socket, _)) => socket.close("checked"),
        Err(OpenError::Closed(code, reason)) => {
            let message =
                relay::stop_for(code, &reason, &host).unwrap_or_else(|| OpenError::Closed(code, reason).to_string());
            return Err(restore(context, refuse(format!("{message} Nothing was changed"))));
        }
        // The earlier link keeps its old identity: whether the host saved the
        // new one is not known.
        Err(OpenError::Unanswered(error)) => {
            return Err(restore(context, refuse(after_the_hello(&error, earlier_of_this_record))));
        }
        Err(error) => return Err(restore(context, refuse(format!("{error}; nothing was changed")))),
    }
    // The host welcomed the check, so its row for this record now names the
    // new identity. When the earlier link is of the same record, with the
    // sign-in the check used, it takes the new identity now, before any step
    // below can fail. Then the earlier link starts again as the computer the
    // host knows, not as another computer. After a new browser sign-in the
    // person may differ, and their row kept the old identity.
    // A step below that fails says what the host changed (D407).
    let earlier_kept_old_identity = signed_in && earlier_of_this_record;
    if !signed_in && earlier_of_this_record {
        let kept = settings::update(&env, |settings| {
            if let Some(link) = settings.link.as_mut().filter(|link| same_record(link)) {
                link.computer_id = computer_id.clone();
            }
            Ok(())
        });
        if let Err(error) = kept {
            context.note(&format!(
                "ath: warning: the new link identity could not be saved: {error}. If the link stops, run ath mcp link again."
            ));
        }
    }
    // The host accepts the link, so the program the athlete agreed to install
    // is installed now; a refused link installs nothing.
    let program = match wanted {
        LoginProgram::Ready(path) => path,
        LoginProgram::Install(manager) => match install::install_globally(&env, manager) {
            Ok(path) => path,
            Err(error) => return Err(restore(context, refuse(after_the_check(&error, earlier_kept_old_identity)))),
        },
    };
    if let Err(error) = store.set(&account, &refresh_token) {
        let error = format!("the sign-in could not be saved: {error}");
        return Err(restore(context, refuse(after_the_check(&error, earlier_kept_old_identity))));
    }
    if let Some(previous) = previous.as_ref().filter(|previous| previous.host != host) {
        store.delete(&relay::account(&previous.host));
    }
    let linked = LinkSettings {
        host: host.clone(),
        links: offered.links.clone(),
        record: record.clone(),
        issuer,
        client_id: offered.client_id.clone(),
        resource,
        program: program.clone(),
        linked_at: now_utc(),
        computer_id,
    };
    let saved = settings::update(&env, |settings| {
        settings.link = Some(linked.clone());
        Ok(())
    });
    // From here a failure deletes the sign-in and does not start the earlier
    // link again, so the message does not say that link may be refused.
    if let Err(error) = saved {
        store.delete(&account);
        return Err(refuse(after_the_check(&format!("{error}; nothing is linked on this computer now"), false)));
    }
    relay::clear_state(&env);
    let item = login_item(&env);
    let added: Result<(), Failure> = scheduler.add_login_item(&item, &program).map_err(Failure::from);
    if let Err(failure) = added {
        let error = failure_text(failure);
        store.delete(&account);
        let _ = settings::update(&env, |settings| {
            settings.link = None;
            Ok(())
        });
        let error = format!("the login item could not be added ({error}); nothing is linked on this computer now");
        return Err(refuse(after_the_check(&error, false)));
    }
    let replaced = previous.as_ref().filter(|previous| previous.host != host).map(|previous| previous.host.clone());
    let value = serde_json::json!({
        "host": host,
        "record": record.display().to_string(),
        "database_id": database_id,
        "links": offered.links,
        "login_item":{ "label": item.label, "kind": scheduler.login_item_name() },
        "program": program.display().to_string(),
        "signed_in": signed_in,
        "replaced": replaced,
        "account_page": offered.account.clone(),
    });
    context.report(value.clone());
    if json {
        return context.say_json(&value);
    }
    let mut lines = vec![format!("linked this computer to {host} for {}.", record.display())];
    if !signed_in {
        lines.push("It used the sign-in this computer already had.".to_string());
    }
    if let Some(replaced) = &replaced {
        lines.push(format!("This replaced the link to {replaced}."));
    }
    lines.push(format!(
        "A login item ({}) starts the link whenever you log in, and starts it again if it fails.",
        scheduler.login_item_name()
    ));
    let page = offered.account.map(|page| format!(" ({page})")).unwrap_or_default();
    lines.push(format!(
        "Chat apps you approve on the host's account page{page} can use this record while this computer is on. They cannot name files on it or ask for secrets."
    ));
    lines.push("Unlink it with ath mcp unlink.".to_string());
    context.say(&lines.join("\n"))
}

/// `ath mcp unlink`.
pub fn unlink(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let json = args.flag("json");
    let env = context.io.env.clone();
    let scheduler = scheduler(&env)?;
    let had_item = scheduler.has_login_item(LOGIN_ITEM);
    let link = settings::load(&env).map_err(refuse)?.link;
    if link.is_none() && !had_item {
        return Err(refuse("this computer is not linked to a hosted connector, so nothing was changed"));
    }
    // Another computer took this record's link, so the host has no link of
    // this computer to forget.
    let replaced = relay::read_state(&env).is_some_and(|state| state.close_code == Some(CLOSE_REPLACED));
    // The link leaves the settings first, so a running link process that the
    // login item's removal stops says goodbye, and the host forgets the link.
    if link.is_some() {
        settings::update(&env, |settings| {
            settings.link = None;
            Ok(())
        })
        .map_err(refuse)?;
    }
    let removed = if had_item { scheduler.remove_login_item(LOGIN_ITEM) } else { Ok(()) };
    let store = context.secret_store();
    // On Windows the task ends with no chance to say goodbye, and a process
    // that was not connected could not, so this command says it too, with the
    // sign-in, before it removes the sign-in.
    let told = link.as_ref().filter(|_| !replaced).map(|link| say_goodbye(link, &*store));
    let sign_in_kept = link.as_ref().is_some_and(|link| {
        let account = relay::account(&link.host);
        store.delete(&account);
        store.get(&account).is_some()
    });
    relay::clear_state(&env);
    let host = link.as_ref().map(|link| link.host.clone());
    let value = serde_json::json!({
        "host": host,
        "record": link.as_ref().map(|link| link.record.display().to_string()),
        "login_item_removed": had_item && removed.is_ok(),
        "sign_in_removed": link.is_some() && !sign_in_kept,
        "host_told": told.as_ref().map(Result::is_ok),
        "host_said": told.as_ref().and_then(|told| told.as_ref().ok()),
    });
    context.report(value.clone());
    if json {
        context.say_json(&value)?;
    } else {
        let mut lines = vec![match &host {
            Some(host) => {
                format!("unlinked this computer from {host}. Chat apps on the host can no longer reach this record.")
            }
            None => "removed a login item that started a link with no settings.".to_string(),
        }];
        match &told {
            Some(Ok(said)) if said.is_empty() => lines.push("The host was told to forget this computer.".to_string()),
            Some(Ok(said)) => lines.push(said.clone()),
            Some(Err(error)) => lines.push(format!(
                "The host could not be told ({error}), so its account page still lists this computer. Unlink it there too to take it off the list."
            )),
            None if replaced => lines.push(
                "Another computer took this record's link on the host before, so the host had no link of this computer to forget."
                    .to_string(),
            ),
            None => {}
        }
        context.say(&lines.join("\n"))?;
    }
    let mut failed = false;
    if let (true, Some(link)) = (sign_in_kept, &link) {
        context.note(&format!(
            "ath: the password store did not remove the sign-in, so it is still on this computer. Remove it with {}.",
            remove_sign_in_by_hand(&relay::account(&link.host))
        ));
        failed = true;
    }
    if let Err(error) = removed {
        context.note(&format!(
            "ath: the login item could not be removed: {error}. The link ends by itself within a minute, because its settings are gone. Remove the login item {LOGIN_ITEM} with the system's own tools."
        ));
        failed = true;
    }
    if failed {
        return Err(Failure::Exit(1));
    }
    Ok(())
}

/// Tell the host to forget this computer's link, with the saved sign-in and a
/// goodbye that names this computer's link identity. A goodbye never ends
/// another computer's link. Returns what the host said it did.
fn say_goodbye(link: &LinkSettings, store: &dyn crate::runtime::keyring::SecretStore) -> Result<String, String> {
    let saved = store.get(&relay::account(&link.host)).ok_or("there is no saved sign-in")?;
    let provider = sign_in::discover(&link.issuer).map_err(|error| error.to_string())?;
    let tokens =
        sign_in::refresh(&provider, &link.client_id, &link.resource, &saved).map_err(|error| error.to_string())?;
    let database_id = relay::database_id(&link.record)?;
    match relay::goodbye(&link.links, &tokens.access_token, &database_id, relay::computer_id(link), CONNECT_WAIT) {
        Ok(said) => Ok(said),
        // The host refuses this computer because it is unlinked already, so
        // there is no link to forget.
        Err(OpenError::Closed(CLOSE_UNLINKED, _)) => Ok(
            "This computer was already unlinked on the host's account page. The host keeps it unlinked until you choose Allow again there."
                .to_string(),
        ),
        Err(error) => Err(error.to_string()),
    }
}

/// How the athlete removes the sign-in `account` from the password store with
/// the system's own tools.
fn remove_sign_in_by_hand(account: &str) -> String {
    let service = crate::runtime::keyring::KEYRING_SERVICE;
    if cfg!(target_os = "macos") {
        format!("Keychain Access, or: security delete-generic-password -s {service} -a '{account}'")
    } else if cfg!(windows) {
        format!("Credential Manager: the generic credential {service}/{account}")
    } else {
        format!("your keyring app, or: secret-tool clear service {service} account '{account}'")
    }
}

/// After `ath --update`: when the link's login item starts a program that is
/// gone, point it at `program`, which starts the link again (spec section
/// 14.3). When the link's process runs another version, start it again, so
/// it runs the program the update put in place. Returns a line when it changed
/// something.
pub fn refresh(env: &BTreeMap<String, String>, program: &std::path::Path) -> Option<String> {
    let link = settings::load(env).ok()?.link?;
    if link.program.is_file() {
        return start_new_version(env, &link.host);
    }
    let host = link.host.clone();
    let added = scheduler(env).and_then(|scheduler| Ok(scheduler.add_login_item(&login_item(env), program)?));
    Some(match added {
        Ok(()) => {
            let saved = settings::update(env, |settings| {
                if let Some(link) = settings.link.as_mut() {
                    link.program = program.to_path_buf();
                }
                Ok(())
            });
            match saved {
                Ok(_) => format!("pointed the link to {host} at {}", program.display()),
                Err(error) => {
                    format!("ath: warning: the link to {host} was pointed at {}, but {error}", program.display())
                }
            }
        }
        Err(Failure::Refused(error) | Failure::NotConnected(error)) => {
            format!("ath: warning: the link to {host} still starts a missing program: {error}")
        }
        Err(Failure::Exit(_)) => format!("ath: warning: the link to {host} still starts a missing program"),
    })
}

/// Start the link again when its process runs another version than this one,
/// or is not running. A stop the athlete must act on stays, except a stop
/// because the host needed another version, which this update may answer.
fn start_new_version(env: &BTreeMap<String, String>, host: &str) -> Option<String> {
    let state = relay::read_state(env);
    if let Some(state) = &state {
        let asked_for_update = state.close_code == Some(super::link::CLOSE_UPDATE);
        if state.phase == Phase::Stopped && state.lasting && !asked_for_update {
            return None;
        }
        let current =
            state.version == VERSION && state.phase != Phase::Stopped && running(state.process) != Some(false);
        if current {
            return None;
        }
        if asked_for_update {
            relay::clear_state(env);
        }
    }
    let scheduler = scheduler(env).ok()?;
    let restarted = scheduler.restart_login_item(LOGIN_ITEM);
    Some(match restarted {
        Ok(()) => format!("started the link to {host} again, so it runs ath {VERSION}"),
        Err(error) => format!(
            "ath: warning: the link to {host} could not be started again: {error}. It runs ath {VERSION} from the next login."
        ),
    })
}

/// True when the process with this ID is running. `None` when this system
/// cannot tell.
fn running(process: u32) -> Option<bool> {
    #[cfg(unix)]
    {
        let id = libc::pid_t::try_from(process).ok()?;
        // SAFETY: signal 0 only checks that the process exists.
        let alive =
            unsafe { libc::kill(id, 0) } == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
        Some(alive)
    }
    #[cfg(windows)]
    {
        type Handle = *mut core::ffi::c_void;
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, process: u32) -> Handle;
            fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
            fn CloseHandle(handle: Handle) -> i32;
        }
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const STILL_ACTIVE: u32 = 259;
        // SAFETY: the handle is checked for null, used for one query, and closed.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            if handle.is_null() {
                return Some(false);
            }
            let mut code = 0u32;
            let read = GetExitCodeProcess(handle, &mut code);
            CloseHandle(handle);
            Some(read != 0 && code == STILL_ACTIVE)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = process;
        None
    }
}

/// The link's part of `ath mcp status`: `null` when this computer has none.
pub fn status_value(env: &BTreeMap<String, String>) -> Value {
    let Ok(Some(link)) = settings::load(env).map(|settings| settings.link) else {
        return Value::Null;
    };
    let login_item = scheduler(env).is_ok_and(|scheduler| scheduler.has_login_item(LOGIN_ITEM));
    let state = relay::read_state(env);
    let running = state.as_ref().and_then(|state| running(state.process));
    serde_json::json!({
        "host": link.host,
        "record": link.record.display().to_string(),
        "linked_at": link.linked_at,
        "program": link.program.display().to_string(),
        "login_item": login_item,
        "phase": state.as_ref().map(|state| state.phase),
        "since": state.as_ref().map(|state| state.since.clone()),
        "detail": state.as_ref().map(|state| state.detail.clone()),
        "running": running,
    })
}

/// The lines `ath mcp status` prints about the link.
pub fn status_lines(value: &Value) -> Vec<String> {
    if value.is_null() {
        return vec!["Hosted link: none. Link this computer with ath mcp link <address>.".to_string()];
    }
    let host = value["host"].as_str().unwrap_or_default();
    let mut lines = vec![format!("Hosted link: {host}, with {}.", value["record"].as_str().unwrap_or_default())];
    let phase: Option<Phase> = serde_json::from_value(value["phase"].clone()).ok();
    let detail = value["detail"].as_str().unwrap_or_default();
    let since = value["since"].as_str().unwrap_or_default();
    match phase {
        Some(Phase::Stopped) => lines.push(format!("  Stopped since {since}: {detail}")),
        Some(_) if value["running"] == Value::Bool(false) => lines.push(format!(
            "  The link is not running. It starts when you next log in, or run ath mcp link {host} to start it now."
        )),
        Some(Phase::Connected) => lines.push(format!("  Connected since {since}.")),
        Some(Phase::Connecting) => lines.push(format!("  Linking since {since}.")),
        Some(Phase::Waiting) => lines.push(format!("  Not connected since {since}: {detail}")),
        None => lines.push("  The link has not started yet.".to_string()),
    }
    if value["login_item"] == Value::Bool(false) {
        lines.push(format!(
            "  Its login item is missing, so the link does not start when you log in. Run ath mcp link {host} to add it again."
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_address_is_the_host_or_its_mcp_address() {
        assert_eq!(host_address("https://host.example/").unwrap(), "https://host.example");
        assert_eq!(host_address("https://host.example/mcp").unwrap(), "https://host.example");
        assert_eq!(host_address(" https://host.example/athletes/mcp/ ").unwrap(), "https://host.example/athletes");
        assert_eq!(host_address("http://127.0.0.1:8080/mcp").unwrap(), "http://127.0.0.1:8080");
        assert_eq!(host_address("http://[::1]:8080").unwrap(), "http://[::1]:8080");
        for refused in
            ["http://host.example", "http://localhost.example.com", "host.example", "ftp://host.example", "https://"]
        {
            assert!(host_address(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn plain_http_goes_only_to_exactly_this_computer() {
        for allowed in ["http://127.0.0.1:8080", "http://localhost", "http://[::1]:9000/base", "https://host.example"] {
            assert!(allowed_address(allowed), "{allowed}");
        }
        // Each is a name on the internet; a name before an `@` is a user name.
        for refused in [
            "http://localhost.evil.example",
            "http://127.0.0.1.evil.example",
            "http://localhost@evil.example",
            "http://127.0.0.1:8080@evil.example",
            "http://evil.example",
        ] {
            assert!(!allowed_address(refused), "{refused}");
        }
    }

    #[test]
    fn the_login_item_starts_the_hidden_run_mode_and_keeps_the_settings_folder() {
        let mut env = BTreeMap::new();
        let item = login_item(&env);
        assert_eq!(item.arguments, ["mcp", "link", "--run"]);
        assert!(item.environment.is_empty());
        env.insert("XDG_CONFIG_HOME".to_string(), "/home/someone/settings".to_string());
        assert_eq!(
            login_item(&env).environment,
            [("XDG_CONFIG_HOME".to_string(), "/home/someone/settings".to_string())]
        );
    }

    #[test]
    fn status_says_why_a_link_is_down() {
        assert!(status_lines(&Value::Null)[0].contains("none"));
        let mut value = serde_json::json!({
            "host": "https://host.example", "record": "/athlete/athlete.ath.sqlite", "login_item": true,
            "phase": "stopped", "since": "2026-12-26T10:00:00Z", "detail": "This computer was unlinked on the host's account page.", "running": false,
        });
        let lines = status_lines(&value);
        assert!(lines[1].contains("Stopped since 2026-12-26T10:00:00Z: This computer was unlinked"), "{lines:?}");
        value["phase"] = "connected".into();
        assert!(status_lines(&value)[1].contains("not running"), "a connected state from a process that ended");
        value["running"] = Value::Bool(true);
        value["login_item"] = Value::Bool(false);
        let lines = status_lines(&value);
        assert!(lines[1].contains("Connected since"), "{lines:?}");
        assert!(lines[2].contains("login item is missing"), "{lines:?}");
    }

    #[test]
    fn this_system_can_tell_whether_a_link_process_runs() {
        // Windows too, so a "connected" state from a process that ended is not
        // shown as connected.
        assert_eq!(running(std::process::id()), Some(true));
        let mut ended = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let id = ended.id();
        ended.wait().unwrap();
        assert_eq!(running(id), Some(false));
    }
}
