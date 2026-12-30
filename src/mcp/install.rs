//! `ath mcp install`, `ath mcp status`, and `ath mcp remove` (spec section 14).
//!
//! `install` asks which AI apps get the connector, what they may see, and which
//! record they use. At a terminal it asks there. When an agent runs it, with no
//! terminal, a page on this computer asks instead: a second `ath` process serves
//! the page, so the agent's command ends at once and the agent can pass the
//! page's address to the athlete. With `--yes`, it asks nothing.
//!
//! Every app starts the installed `ath` program. A copy that `npx` fetched sits
//! in npm's cache, which npm can clear, so `install` first installs the same
//! version for the user and registers that program instead (spec section 14.3).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::access::category_info;
use crate::cli::parse::{Args, Parsed};
use crate::cli::runtime::{refuse, CommandResult, Context, Failure, DEFAULT_FILENAME, FILE_SUFFIX, VERSION};
use crate::json::Value;
use crate::runtime::update::{self, InstallContext, InstallKind, PackageManager};
use crate::runtime::Environment;

use super::apps::{self, App, Found, APPS};
use super::commands::{access_from_options, ask_access};
use super::page::{self, escape, Form, Page};
use super::settings::{self, Access, AppSettings};

/// Set for the `ath` process that serves the install page. Its value is the
/// file that process writes the page's address to.
pub const PAGE_VARIABLE: &str = "ATH_MCP_INSTALL_PAGE";

struct Env<'a>(&'a BTreeMap<String, String>);

impl Environment for Env<'_> {
    fn var(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
    }
}

/// The folder in the npm package that holds this computer's program.
pub fn native_target() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "darwin-arm64"
    } else if cfg!(target_os = "macos") {
        "darwin-x64"
    } else if cfg!(windows) {
        "win32-x64"
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux-x64"
    }
}

fn native_name() -> &'static str {
    if cfg!(windows) {
        "ath.exe"
    } else {
        "ath"
    }
}

/// The `ath` program the apps will start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// This installed program. `note` warns when it is not an installed copy.
    Ready { path: PathBuf, note: Option<String> },
    /// A copy fetched for this run: install this version with the manager first.
    Fetched(PackageManager),
}

/// The program for this run, from how it was installed.
pub fn program_for(env: &BTreeMap<String, String>) -> Result<Program, String> {
    let context = InstallContext::from_environment(&Env(env));
    let installation = update::classify_installation(&context);
    let current = context
        .executable
        .clone()
        .map(|path| crate::files::simplified(std::fs::canonicalize(&path).unwrap_or(path)))
        .ok_or("the path of this ath program is not known")?;
    Ok(match installation.kind {
        InstallKind::Npx => Program::Fetched(PackageManager::Npm),
        InstallKind::PnpmDlx => Program::Fetched(PackageManager::Pnpm),
        InstallKind::Bunx => Program::Fetched(PackageManager::Bun),
        InstallKind::Npm | InstallKind::Pnpm | InstallKind::Bun => {
            // The launcher's path keeps the link pnpm and bun leave, which an
            // update does not move.
            let kept = context
                .launcher_paths
                .iter()
                .filter_map(|path| update::find_package_root(path))
                .map(|root| root.join("native").join(native_target()).join(native_name()))
                .find(|path| path.is_file());
            Program::Ready { path: kept.unwrap_or(current), note: None }
        }
        InstallKind::Cargo | InstallKind::NativeArchive => {
            Program::Ready { path: installation.executable.map(crate::files::simplified).unwrap_or(current), note: None }
        }
        InstallKind::Local => Program::Ready {
            note: Some(format!(
                "this ath is not an installed copy, so the apps will start it from {}. Keep it there, or install ath and run ath mcp install again.",
                current.display()
            )),
            path: current,
        },
    })
}

/// The command that installs this version with `manager`.
pub(crate) fn install_words(manager: PackageManager) -> Vec<String> {
    let verb = if manager == PackageManager::Npm { "install" } else { "add" };
    vec![manager.program().to_string(), verb.to_string(), "-g".to_string(), format!("athleticstandard@{VERSION}")]
}

fn run(env: &BTreeMap<String, String>, words: &[String]) -> Result<String, String> {
    let program = apps::find_program(&words[0], env)
        .ok_or_else(|| format!("{} is not on PATH, so ath cannot install itself with it", words[0]))?;
    let mut command = Command::new(&program);
    command.args(&words[1..]).env_clear().envs(env).stdin(Stdio::null());
    apps::no_window(&mut command);
    let output = command.output().map_err(|error| format!("cannot run {}: {error}", program.display()))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let tail: Vec<&str> = said.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
    Err(format!("{} failed:\n{}", words.join(" "), tail.join("\n")))
}

/// Install this version for the user, and return the program it put in place.
pub(crate) fn install_globally(env: &BTreeMap<String, String>, manager: PackageManager) -> Result<PathBuf, String> {
    run(env, &install_words(manager))?;
    let root = match manager {
        PackageManager::Npm | PackageManager::Pnpm => {
            PathBuf::from(run(env, &[manager.program().to_string(), "root".into(), "-g".into()])?)
        }
        PackageManager::Bun => env
            .get("BUN_INSTALL")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| apps::home(env).map(|home| home.join(".bun")))
            .ok_or("bun's folder is not known, because HOME is not set")?
            .join("install/global/node_modules"),
    };
    let program = root.join("athleticstandard").join("native").join(native_target()).join(native_name());
    if !program.is_file() {
        return Err(format!(
            "{} finished, but {} is not there, so no app was changed",
            install_words(manager).join(" "),
            program.display()
        ));
    }
    Ok(program)
}

/// The record the apps use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Record {
    /// A record that exists.
    Use(PathBuf),
    /// A new record that `ath init` makes.
    Create(PathBuf),
}

impl Record {
    fn path(&self) -> &Path {
        match self {
            Record::Use(path) | Record::Create(path) => path,
        }
    }
}

/// An existing record at `path`, checked as every command checks one, and
/// opened to read, so a file that is not a record is refused now, not in every
/// later chat.
pub(super) fn existing(cwd: &Path, path: &str) -> Result<Record, String> {
    let path = crate::cli::runtime::find_database(cwd, Some(path))?;
    crate::store::Store::open(&path, crate::store::OpenOptions { read_only: true, allow_outdated_schema: true })
        .map_err(|error| format!("{} is not a record ath can open: {error}", path.display()))?;
    Ok(Record::Use(path))
}

/// Everything the install needs to know.
#[derive(Debug, Clone)]
struct Choices {
    apps: Vec<&'static App>,
    access: Access,
    record: Record,
    /// Apps whose entry named `ath` starts another program, which the athlete
    /// agreed to replace.
    replace: Vec<&'static str>,
}

/// One app as this computer has it.
struct Seen {
    app: &'static App,
    found: bool,
    entry: Result<Found, String>,
    settings: Option<AppSettings>,
    /// The entry starts Athletic Standard's connector.
    ours: bool,
}

impl Seen {
    /// The entry named `ath` when it starts another program.
    fn foreign(&self) -> Option<String> {
        match &self.entry {
            Ok(Found::Entry(entry)) if !self.ours => Some(entry.shown()),
            Ok(Found::Other) => Some(OTHER_SERVER.to_string()),
            _ => None,
        }
    }
}

const OTHER_SERVER: &str = "a server that is not a program on this computer";

/// This program, with links resolved.
fn this_program() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|path| crate::files::simplified(std::fs::canonicalize(&path).unwrap_or(path)))
}

fn look(env: &BTreeMap<String, String>) -> Result<Vec<Seen>, String> {
    let settings = settings::load(env)?;
    let me = this_program();
    Ok(APPS
        .iter()
        .map(|app| {
            let entry = apps::read(app, env);
            let ours = matches!(&entry, Ok(Found::Entry(entry)) if entry.is_ours_for(me.as_deref(), env));
            Seen { app, found: apps::found(app, env), entry, settings: settings.apps.get(app.id).cloned(), ours }
        })
        .collect())
}

fn named_apps(args: &Args) -> Result<Vec<&'static App>, Failure> {
    named_apps_in(&args.arguments("app"))
}

fn named_apps_in(ids: &[String]) -> Result<Vec<&'static App>, Failure> {
    let mut named = Vec::new();
    for id in ids {
        let app = apps::find(id)
            .ok_or_else(|| refuse(format!("{id} is not an app ath can set up; the apps are {}", apps::ids())))?;
        if !named.contains(&app) {
            named.push(app);
        }
    }
    Ok(named)
}

/// What happened to one app.
#[derive(Debug, Clone)]
struct Outcome {
    app: &'static App,
    /// `added`, `updated`, `replaced`, `left`, or `failed`.
    result: &'static str,
    /// The file changed or the command run, or why nothing was changed.
    detail: String,
}

struct Report {
    program: PathBuf,
    note: Option<String>,
    installed: Option<PackageManager>,
    record: PathBuf,
    created: bool,
    access: Access,
    outcomes: Vec<Outcome>,
}

impl Report {
    fn value(&self) -> Value {
        let apps: Vec<Value> = self
            .outcomes
            .iter()
            .map(|outcome| {
                serde_json::json!({
                    "app": outcome.app.id,
                    "name": outcome.app.name,
                    "result": outcome.result,
                    "detail": outcome.detail,
                })
            })
            .collect();
        serde_json::json!({
            "program": self.program.display().to_string(),
            "installed": self.installed.map(|manager| serde_json::json!({
                "command": install_words(manager).join(" "),
                "version": VERSION,
            })),
            "record": self.record.display().to_string(),
            "created_record": self.created,
            "access": serde_json::to_value(&self.access).unwrap_or(Value::Null),
            "apps": apps,
            "note": self.note,
        })
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.installed.is_some() {
            lines.push(format!("Installed ath {VERSION} at {}.", self.program.display()));
        }
        let set_up: Vec<&str> =
            self.outcomes.iter().filter(|outcome| is_set_up(outcome)).map(|outcome| outcome.app.name).collect();
        lines.push(if set_up.is_empty() {
            "No app was set up.".to_string()
        } else {
            format!("Set up the connector in {}.", join_names(&set_up))
        });
        for outcome in &self.outcomes {
            lines.push(match outcome.result {
                "added" => format!("  {}: added, in {}", outcome.app.name, outcome.detail),
                "updated" => format!("  {}: updated, in {}", outcome.app.name, outcome.detail),
                "replaced" => {
                    format!("  {}: replaced the old entry named ath, in {}", outcome.app.name, outcome.detail)
                }
                "left" => format!(
                    "  {}: left alone, because its entry named ath starts {}. Run ath mcp install {} to replace it.",
                    outcome.app.name, outcome.detail, outcome.app.id
                ),
                _ => format!("  {}: not set up: {}", outcome.app.name, outcome.detail),
            });
        }
        if !set_up.is_empty() {
            lines.push(format!("They use {}, with {}.", self.record.display(), self.access.describe()));
            let restart =
                if self.outcomes.iter().any(|outcome| is_set_up(outcome) && outcome.app.id == "claude-desktop") {
                    " Quit Claude Desktop and open it again first."
                } else {
                    ""
                };
            lines.push(format!("Start a new chat in each app to use it.{restart}"));
        }
        if let Some(note) = &self.note {
            lines.push(format!("Note: {note}"));
        }
        lines
    }

    fn failed(&self) -> bool {
        self.outcomes.iter().any(|outcome| outcome.result == "failed")
    }
}

fn is_set_up(outcome: &Outcome) -> bool {
    matches!(outcome.result, "added" | "updated" | "replaced")
}

fn join_names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => only.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The apps an install will write, and the outcomes of those it will not: an
/// app whose settings cannot be read, or whose entry named `ath` starts another
/// program the athlete did not agree to replace.
fn plan(env: &BTreeMap<String, String>, choices: &Choices) -> (Vec<(&'static App, Found)>, Vec<Outcome>) {
    let me = this_program();
    let mut writes = Vec::new();
    let mut outcomes = Vec::new();
    for app in &choices.apps {
        match apps::read(app, env) {
            Err(error) => outcomes.push(Outcome { app, result: "failed", detail: error }),
            Ok(found) => {
                let foreign = match &found {
                    Found::Entry(entry) if !entry.is_ours_for(me.as_deref(), env) => Some(entry.shown()),
                    Found::Other => Some(OTHER_SERVER.to_string()),
                    _ => None,
                };
                match foreign {
                    Some(shown) if !choices.replace.contains(&app.id) => {
                        outcomes.push(Outcome { app, result: "left", detail: shown })
                    }
                    _ => writes.push((*app, found)),
                }
            }
        }
    }
    (writes, outcomes)
}

/// Why nothing would be set up, from the outcomes of a plan with no writes.
fn nothing_to_do(outcomes: &[Outcome]) -> String {
    let reasons: Vec<String> = outcomes
        .iter()
        .map(|outcome| match outcome.result {
            "left" => format!("{}'s entry named ath starts {}", outcome.app.name, outcome.detail),
            _ => format!("{}: {}", outcome.app.name, outcome.detail),
        })
        .collect();
    format!("no app can be set up, so nothing was changed: {}", reasons.join("; "))
}

/// Make the change: install `ath` when needed, make the record when asked, save
/// each app's access, and then write each app's entry.
///
/// The access is saved before any entry exists, because an app with an entry and
/// no settings has full access (section 11).
fn execute(
    context: &mut Context<'_>,
    program: &Program,
    choices: &Choices,
    ask_profile: bool,
) -> Result<Report, Failure> {
    let env = context.io.env.clone();
    let (writes, mut outcomes) = plan(&env, choices);
    if writes.is_empty() {
        return Err(refuse(nothing_to_do(&outcomes)));
    }
    let (path, note, installed) = match program {
        Program::Ready { path, note } => (path.clone(), note.clone(), None),
        Program::Fetched(manager) => (install_globally(&env, *manager).map_err(refuse)?, None, Some(*manager)),
    };
    let created = matches!(choices.record, Record::Create(_));
    if let Record::Create(record) = &choices.record {
        create_record(context, record, ask_profile)?;
    }
    let record = choices.record.path().to_path_buf();
    // Saved on the file as it is now, so another command's change stays. Each
    // app's earlier settings are kept, to put back if its entry cannot be written,
    // and whether ath mcp remove had marked it removed.
    let before: BTreeMap<String, (Option<AppSettings>, bool)> = settings::update(&env, |fresh| {
        let mut before = BTreeMap::new();
        for (app, _) in &writes {
            before.insert(app.id.to_string(), (fresh.apps.get(app.id).cloned(), fresh.removed.contains(app.id)));
            fresh
                .apps
                .insert(app.id.to_string(), AppSettings { record: record.clone(), access: choices.access.clone() });
        }
        Ok(before)
    })
    .map_err(refuse)?;
    let mut put_back: Vec<&'static str> = Vec::new();
    let mut set_up_again: Vec<&'static str> = Vec::new();
    let me = this_program();
    let mut failed = false;
    for (app, found) in writes {
        match apps::write(app, &env, &path) {
            Ok(changed) => {
                let result = match &found {
                    Found::Missing => "added",
                    Found::Entry(entry)
                        if entry.is_ours_for(Some(&path), &env) || entry.is_ours_for(me.as_deref(), &env) =>
                    {
                        "updated"
                    }
                    _ => "replaced",
                };
                if before.get(app.id).is_some_and(|(_, removed)| *removed) {
                    set_up_again.push(app.id);
                }
                outcomes.push(Outcome { app, result, detail: changed });
            }
            Err(error) => {
                // The app keeps its old access, and stays marked removed if it
                // was. Its entry stays as it was, or for Claude Code is put back;
                // the message says when it could not be.
                put_back.push(app.id);
                failed = true;
                outcomes.push(Outcome { app, result: "failed", detail: error });
            }
        }
    }
    // An app whose entry was written is set up again, so the mark that ath mcp
    // remove left comes off now, and not before: with no settings and no mark,
    // an app has full access.
    if failed || !set_up_again.is_empty() {
        settings::update(&env, |fresh| {
            for id in &put_back {
                match before.get(*id).and_then(|(old, _)| old.clone()) {
                    Some(old) => fresh.apps.insert(id.to_string(), old),
                    None => fresh.apps.remove(*id),
                };
            }
            for id in &set_up_again {
                fresh.removed.remove(*id);
            }
            Ok(())
        })
        .map_err(refuse)?;
    }
    let order = |outcome: &Outcome| choices.apps.iter().position(|app| *app == outcome.app).unwrap_or(usize::MAX);
    outcomes.sort_by_key(order);
    Ok(Report { program: path, note, installed, record, created, access: choices.access.clone(), outcomes })
}

/// Make a new record with `ath init`. At a terminal it asks the profile
/// questions; otherwise it takes the defaults.
fn create_record(context: &mut Context<'_>, path: &Path, ask_profile: bool) -> CommandResult {
    let mut argv = vec!["init".to_string(), "--file".to_string(), path.display().to_string(), "--no-skill".to_string()];
    if !ask_profile {
        argv.push("--yes".to_string());
    }
    let Parsed::Run(parsed) = crate::cli::parse::parse(&argv) else {
        return Err(refuse("ath init could not be started"));
    };
    crate::cli::commands::handler(&parsed.path)(context, &parsed)
}

/// `ath mcp install [app...]`.
pub fn install(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let json = args.flag("json");
    let named = named_apps(args)?;
    let access = access_from_options(args)?;
    let file = args.value("file").map(str::to_string);
    let env = context.io.env.clone();
    let program = program_for(&env).map_err(refuse)?;
    if let Some(handoff) = env.get(PAGE_VARIABLE).filter(|value| !value.is_empty()) {
        return serve_page(context, Path::new(handoff), &named, access, file, &program);
    }
    let seen = look(&env).map_err(refuse)?;
    let (choices, at_terminal) = if args.flag("yes") {
        (from_options(context, &seen, &named, access, file.as_deref())?, false)
    } else if context.is_interactive() && !json {
        (ask_at_terminal(context, &seen, &named, access, file.as_deref(), &program)?, true)
    } else {
        return start_page(context, args, json);
    };
    let ask_profile = at_terminal && context.io.terminal.stdin;
    let report = execute(context, &program, &choices, ask_profile)?;
    if json {
        context.say_json(&report.value())?;
    } else {
        for line in report.lines() {
            context.say(&line)?;
        }
    }
    context.report(report.value());
    if report.failed() {
        return Err(Failure::Exit(1));
    }
    Ok(())
}

/// The choices from the options alone, for `--yes`.
fn from_options(
    context: &Context<'_>,
    seen: &[Seen],
    named: &[&'static App],
    access: Option<Access>,
    file: Option<&str>,
) -> Result<Choices, Failure> {
    let apps: Vec<&'static App> = if named.is_empty() {
        seen.iter().filter(|seen| seen.found).map(|seen| seen.app).collect()
    } else {
        named.to_vec()
    };
    if apps.is_empty() {
        return Err(refuse(format!(
            "no AI app was found on this computer; name one, such as ath mcp install codex. The apps are {}",
            apps::ids()
        )));
    }
    let access = access.ok_or_else(|| refuse("--yes needs --access full, read-only, or choose"))?;
    let record = match file {
        Some(file) => existing(&context.io.cwd, file).map_err(refuse)?,
        None => {
            let here = context.io.cwd.join(DEFAULT_FILENAME);
            if !here.exists() {
                return Err(refuse(format!(
                    "there is no {DEFAULT_FILENAME} in this folder; give the record with --file, or make one with ath init first"
                )));
            }
            existing(&context.io.cwd, DEFAULT_FILENAME).map_err(refuse)?
        }
    };
    Ok(Choices { apps, access, record, replace: Vec::new() })
}

fn yes(answer: Option<String>) -> bool {
    answer.is_some_and(|answer| answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
}

/// Ask at the terminal.
fn ask_at_terminal(
    context: &mut Context<'_>,
    seen: &[Seen],
    named: &[&'static App],
    access: Option<Access>,
    file: Option<&str>,
    program: &Program,
) -> Result<Choices, Failure> {
    if let Program::Fetched(manager) = program {
        context.say(&format!(
            "This ath was started from npm's cache, which npm can clear. So the apps keep working, ath will first install ath {VERSION} for you with:\n  {}",
            install_words(*manager).join(" ")
        ))?;
        if !yes(context.ask("Go ahead? [y] yes  [n] no ")) {
            return Err(refuse("nothing was changed. Install ath, then run ath mcp install again"));
        }
    }
    let apps = if named.is_empty() { ask_apps(context, seen)? } else { named.to_vec() };
    let mut replace = Vec::new();
    for app in &apps {
        let Some(shown) = seen.iter().find(|seen| seen.app == *app).and_then(Seen::foreign) else { continue };
        context.say(&format!("{} already has an entry named ath, which starts {shown}.", app.name))?;
        if yes(context.ask("Replace it with Athletic Standard's connector? [y] yes  [n] no ")) {
            replace.push(app.id);
        }
    }
    let writable = apps.iter().any(|app| {
        seen.iter()
            .find(|seen| seen.app == *app)
            .is_some_and(|seen| seen.entry.is_ok() && (seen.foreign().is_none() || replace.contains(&app.id)))
    });
    if !writable {
        return Err(refuse("no app can be set up, so nothing was changed"));
    }
    let access = match access {
        Some(access) => access,
        None => ask_access(context)?,
    };
    let record = match file {
        Some(file) => existing(&context.io.cwd, file).map_err(refuse)?,
        None => ask_record(context)?,
    };
    Ok(Choices { apps, access, record, replace })
}

fn ask_apps(context: &mut Context<'_>, seen: &[Seen]) -> Result<Vec<&'static App>, Failure> {
    let mut chosen: Vec<bool> = seen.iter().map(|seen| seen.found).collect();
    context.say("Which AI apps should use your record? The apps found on this computer are selected.")?;
    for _ in 0..100 {
        for (index, seen) in seen.iter().enumerate() {
            let mark = if chosen[index] { "[x]" } else { "[ ]" };
            let found = if seen.found { "" } else { " (not found on this computer)" };
            context.say(&format!("  {mark} {}. {}{found}", index + 1, seen.app.name))?;
        }
        let answer = context
            .ask("Type numbers to select or unselect apps, or press Enter when you are done: ")
            .ok_or_else(|| refuse("no answer was given, so nothing was changed"))?;
        if answer.trim().is_empty() {
            let apps: Vec<&'static App> =
                seen.iter().zip(&chosen).filter(|(_, chosen)| **chosen).map(|(seen, _)| seen.app).collect();
            if apps.is_empty() {
                return Err(refuse("no app was chosen, so nothing was changed"));
            }
            return Ok(apps);
        }
        for word in answer.split([' ', ',']).filter(|word| !word.is_empty()) {
            match word.parse::<usize>().ok().filter(|number| (1..=seen.len()).contains(number)) {
                Some(number) => chosen[number - 1] = !chosen[number - 1],
                None => context.say(&format!("{word} is not one of the numbers."))?,
            }
        }
    }
    Err(refuse("no app was chosen, so nothing was changed"))
}

fn ask_record(context: &mut Context<'_>) -> Result<Record, Failure> {
    let here = context.io.cwd.join(DEFAULT_FILENAME);
    context.say("Which record should the apps use?")?;
    if here.exists() {
        context.say(&format!("  1. {}, in this folder", here.display()))?;
    } else {
        context.say(&format!("  1. A new record in this folder, {}, made with ath init", here.display()))?;
    }
    context.say("  2. Another record: you type its path")?;
    match context.ask("Choose 1 or 2: ").unwrap_or_default().as_str() {
        "1" if here.exists() => existing(&context.io.cwd, DEFAULT_FILENAME).map_err(refuse),
        "1" => Ok(Record::Create(here)),
        "2" => {
            let path = context.ask("The record's path: ").unwrap_or_default();
            if path.trim().is_empty() {
                return Err(refuse("nothing was changed: type the record's path"));
            }
            existing(&context.io.cwd, path.trim()).map_err(refuse)
        }
        _ => Err(refuse("nothing was changed: choose 1 or 2")),
    }
}

/// The arguments for the page's own `ath` process: the same command and
/// options, without `--json`.
fn page_argv(args: &Args) -> Vec<String> {
    let mut argv = vec!["mcp".to_string(), "install".to_string()];
    argv.extend(args.arguments("app"));
    if let Some(file) = args.value("file") {
        argv.extend(["--file".to_string(), file.to_string()]);
    }
    if let Some(level) = args.value("access") {
        argv.extend(["--access".to_string(), level.to_string()]);
    }
    for category in args.values("share") {
        argv.extend(["--share".to_string(), category]);
    }
    if args.flag("changes") {
        argv.push("--changes".to_string());
    }
    argv
}

/// The private file that sends the browser on to the page, so the page's
/// address is never on the browser's command line, where other users of the
/// computer can read it.
fn redirect_file(handoff: &Path) -> PathBuf {
    PathBuf::from(format!("{}.html", handoff.display()))
}

/// With no terminal: start the page in a second `ath` process, print its
/// address, and end.
fn start_page(context: &mut Context<'_>, args: &Args, json: bool) -> CommandResult {
    let folder = settings::folder(&context.io.env).map_err(refuse)?;
    std::fs::create_dir_all(&folder).map_err(|error| refuse(format!("cannot make {}: {error}", folder.display())))?;
    let handoff = folder.join(format!(".install-page-{}", uuid::Uuid::new_v4().simple()));
    let program = std::env::current_exe().map_err(|error| refuse(error.to_string()))?;
    let mut command = Command::new(program);
    command
        .args(page_argv(args))
        .current_dir(&context.io.cwd)
        .env_clear()
        .envs(&context.io.env)
        .env(PAGE_VARIABLE, &handoff)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut command);
    let mut child = command.spawn().map_err(|error| refuse(format!("cannot start the setup page: {error}")))?;
    let deadline = Instant::now() + Duration::from_secs(15);
    let line = loop {
        if let Ok(text) = std::fs::read_to_string(&handoff) {
            if text.ends_with('\n') {
                break text.trim().to_string();
            }
        }
        if let Ok(Some(_)) = child.try_wait() {
            break "error: the setup page stopped before it opened".to_string();
        }
        if Instant::now() > deadline {
            break "error: the setup page did not open in time".to_string();
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    if let Some(error) = line.strip_prefix("error: ") {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(&handoff);
        return Err(refuse(format!("{error}, so nothing was changed")));
    }
    let _ = std::fs::remove_file(&handoff);
    let minutes = page::WAIT.as_secs() / 60;
    context.report(serde_json::json!({ "page": line, "minutes": minutes }));
    // The address is printed before the browser opens, because some browsers
    // keep the opener waiting until they close.
    if json {
        context.say_json(&serde_json::json!({ "page": line, "minutes": minutes }))?;
    } else {
        context.say("Open this page to choose the AI apps, what they may see, and the record they use:")?;
        context.say(&format!("  {line}"))?;
        context.say(&format!(
            "The page works on this computer only, and stays open for {minutes} minutes. After you send it, it shows what was set up. ath mcp status shows it too."
        ))?;
    }
    let redirect = redirect_file(&handoff);
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"0;url={0}\"><title>Athletic Standard</title><p><a href=\"{0}\">Open the setup page</a></p>\n",
        escape(&line)
    );
    if write_private(&redirect, &html).is_ok() {
        let _ = (context.services.open_browser)(&redirect.display().to_string());
    }
    Ok(())
}

#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// On Windows a child gets every handle of this process that may be inherited,
/// whatever its own standard streams are. This process's output can be a pipe an
/// agent reads to its end, and the page process would hold it open for 10
/// minutes. So this process's standard handles are kept from the child first;
/// this process ends right after it starts the page.
#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    type Handle = *mut core::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> Handle;
        fn SetHandleInformation(handle: Handle, mask: u32, flags: u32) -> i32;
    }
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle takes one of the three constants, and
        // SetHandleInformation only changes a flag on a handle it is given; a
        // null or invalid handle is skipped.
        unsafe {
            let handle = GetStdHandle(which);
            if !handle.is_null() && handle as isize != -1 {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn detach(_: &mut Command) {}

/// Write a new file only its owner can read.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    options.open(path)?.write_all(text.as_bytes())
}

fn write_handoff(path: &Path, line: &str) -> Result<(), String> {
    write_private(path, &format!("{line}\n")).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// The page's own process: serve the page, and make the change it sends.
fn serve_page(
    context: &mut Context<'_>,
    handoff: &Path,
    named: &[&'static App],
    access: Option<Access>,
    file: Option<String>,
    program: &Program,
) -> CommandResult {
    let env = context.io.env.clone();
    let page = match Page::open() {
        Ok(page) => page,
        Err(error) => {
            let _ = write_handoff(handoff, &format!("error: {error}"));
            return Err(refuse(error));
        }
    };
    let seen = match look(&env) {
        Ok(seen) => seen,
        Err(error) => {
            let _ = write_handoff(handoff, &format!("error: {error}"));
            return Err(refuse(error));
        }
    };
    // With nowhere to say where the page is, there is no page.
    write_handoff(handoff, &page.address()).map_err(refuse)?;
    let redirect = redirect_file(handoff);
    let cwd = context.io.cwd.clone();
    let form = FormView::new(&page, &seen, named, access, file, program, &cwd);
    let apps_seen: Vec<(&'static App, Option<String>)> = seen.iter().map(|seen| (seen.app, seen.foreign())).collect();
    let served = page.serve(
        page::WAIT,
        |error| {
            // The browser is here, so the file that sent it is no longer needed.
            let _ = std::fs::remove_file(&redirect);
            form.render(error)
        },
        |submitted| {
            let choices = read_form(submitted, &apps_seen, &cwd, program)?;
            let report = execute(context, program, &choices, false).map_err(|failure| match failure {
                Failure::Refused(message) | Failure::NotConnected(message) => message,
                Failure::Exit(status) => format!("ath stopped with status {status}"),
            })?;
            let done = done_page(&report);
            Ok((report, done))
        },
    );
    let _ = std::fs::remove_file(&redirect);
    served.map(|_| ()).map_err(refuse)
}

/// The install page's form.
struct FormView {
    nonce: String,
    apps: Vec<(&'static App, bool, bool, Option<String>)>,
    access: Option<Access>,
    record: (&'static str, String),
    here: PathBuf,
    here_exists: bool,
    install: Option<String>,
}

impl FormView {
    fn new(
        page: &Page,
        seen: &[Seen],
        named: &[&'static App],
        access: Option<Access>,
        file: Option<String>,
        program: &Program,
        cwd: &Path,
    ) -> FormView {
        let here = cwd.join(DEFAULT_FILENAME);
        let here_exists = here.exists();
        let apps = seen
            .iter()
            .map(|seen| {
                let selected = if named.is_empty() { seen.found } else { named.contains(&seen.app) };
                (seen.app, seen.found, selected, seen.foreign())
            })
            .collect();
        // The access the selected apps already have, when every one of them has
        // the same. Another app's access is never offered for these.
        let selected: Vec<&Seen> =
            seen.iter().filter(|seen| if named.is_empty() { seen.found } else { named.contains(&seen.app) }).collect();
        let current: Option<Vec<&Access>> =
            selected.iter().map(|seen| seen.settings.as_ref().map(|settings| &settings.access)).collect();
        let access = access.or_else(|| match current.as_deref() {
            Some([first, rest @ ..]) if rest.iter().all(|access| access == first) => Some((*first).clone()),
            _ => None,
        });
        let record = match file {
            Some(file) => ("path", file),
            None if here_exists => ("here", String::new()),
            None => ("new", String::new()),
        };
        let install = match program {
            Program::Fetched(manager) => Some(install_words(*manager).join(" ")),
            Program::Ready { .. } => None,
        };
        FormView { nonce: page.nonce_field(), apps, access, record, here, here_exists, install }
    }

    fn render(&self, error: Option<&str>) -> String {
        let mut body = String::from("<h1>Set up Athletic Standard in your AI apps</h1>");
        body.push_str(
            "<p>Choose the AI apps that get the connector, what they may see and do, and the record they use. Each app can then use every ath command you allow, from a chat.</p>",
        );
        if let Some(error) = error {
            body.push_str(&format!("<p class=\"error\" role=\"alert\">{}</p>", escape(error)));
        }
        body.push_str("<form method=\"post\">");
        body.push_str(&self.nonce);
        body.push_str(
            "<fieldset><legend>AI apps</legend><p class=\"note\">The apps found on this computer are selected.</p>",
        );
        for (app, found, selected, _) in &self.apps {
            body.push_str(&format!(
                "<label><input type=\"checkbox\" name=\"app\" value=\"{}\"{}> {}{}</label>",
                app.id,
                if *selected { " checked" } else { "" },
                escape(app.name),
                if *found { "" } else { " <span class=\"note\">(not found on this computer)</span>" }
            ));
        }
        for (app, _, _, foreign) in &self.apps {
            if let Some(shown) = foreign {
                body.push_str(&format!(
                    "<label><input type=\"checkbox\" name=\"replace\" value=\"{}\"> Replace {}'s entry named ath, which starts {}</label>",
                    app.id,
                    escape(app.name),
                    escape(shown)
                ));
            }
        }
        body.push_str("</fieldset>");
        let level = self.access.as_ref().map(Access::name);
        let radio = |value: &str, text: &str| {
            format!(
                "<label><input type=\"radio\" name=\"access\" value=\"{value}\" required{}> {text}</label>",
                if level == Some(value) { " checked" } else { "" }
            )
        };
        body.push_str("<fieldset><legend>What may these apps see and do?</legend>");
        body.push_str(&radio("full", "<strong>Full access</strong>: every ath command, with your whole record"));
        body.push_str(&radio("read-only", "<strong>Read only</strong>: every command that only reads, and no changes"));
        body.push_str(&radio("choose", "<strong>Choose what to share</strong>: only the kinds of data you tick below"));
        let (shared, changes) = match &self.access {
            Some(Access::Choose { categories, changes }) => (categories.clone(), *changes),
            _ => (Vec::new(), false),
        };
        for category in settings::shareable() {
            body.push_str(&format!(
                "<label><input type=\"checkbox\" name=\"share\" value=\"{0}\"{1}> {0}: <span class=\"note\">{2}</span></label>",
                category.as_str(),
                if shared.iter().any(|name| name == category.as_str()) { " checked" } else { "" },
                escape(category_info(category).covers)
            ));
        }
        body.push_str(&format!(
            "<label><input type=\"checkbox\" name=\"changes\" value=\"yes\"{}> With Choose what to share: the apps may also add, change, and delete records of these kinds</label>",
            if changes { " checked" } else { "" }
        ));
        body.push_str("</fieldset><fieldset><legend>Which record?</legend>");
        let record = |value: &str, text: String| {
            format!(
                "<label><input type=\"radio\" name=\"record\" value=\"{value}\" required{}> {text}</label>",
                if self.record.0 == value { " checked" } else { "" }
            )
        };
        if self.here_exists {
            body.push_str(&record("here", format!("{}, in this folder", escape(&self.here.display().to_string()))));
        } else {
            body.push_str(&record(
                "new",
                format!("A new record in this folder: {}", escape(&self.here.display().to_string())),
            ));
        }
        body.push_str(&record("path", "Another record:".to_string()));
        body.push_str(&format!(
            "<input type=\"text\" name=\"path\" value=\"{}\" placeholder=\"/path/to/athlete.ath.sqlite\" aria-label=\"The record's path\">",
            escape(&self.record.1)
        ));
        body.push_str("</fieldset>");
        if let Some(command) = &self.install {
            body.push_str(&format!(
                "<fieldset><legend>Install ath</legend><p>This ath was started from npm's cache, which npm can clear. So the apps keep working, ath first installs ath {VERSION} for you with <code>{}</code>.</p>\
                 <label><input type=\"checkbox\" name=\"install\" value=\"yes\" required> Install ath {VERSION}</label></fieldset>",
                escape(command)
            ));
        }
        body.push_str("<button type=\"submit\">Set up</button></form>");
        page::document("Set up Athletic Standard", &body)
    }
}

fn read_form(
    form: &Form,
    seen: &[(&'static App, Option<String>)],
    cwd: &Path,
    program: &Program,
) -> Result<Choices, String> {
    let mut apps = Vec::new();
    for id in form.all("app") {
        apps.push(apps::find(&id).ok_or_else(|| format!("{id} is not an app ath can set up"))?);
    }
    if apps.is_empty() {
        return Err("Choose at least one app.".to_string());
    }
    let replace = seen
        .iter()
        .filter(|(app, foreign)| foreign.is_some() && form.all("replace").iter().any(|id| id == app.id))
        .map(|(app, _)| app.id)
        .collect();
    let access = match form.get("access") {
        Some("choose") => Access::parse("choose", &form.all("share"), form.get("changes") == Some("yes"))
            .map_err(|_| "With Choose what to share, tick at least one kind of data.".to_string())?,
        Some(level @ ("full" | "read-only")) => Access::parse(level, &[], false)?,
        _ => return Err("Choose what the apps may see and do.".to_string()),
    };
    let here = cwd.join(DEFAULT_FILENAME);
    let typed = form.get("path").map(str::trim).unwrap_or_default();
    if !typed.is_empty() && form.get("record") != Some("path") {
        return Err(
            "You typed a record's path but chose another record. Choose Another record to use that path, or clear it."
                .to_string(),
        );
    }
    let record = match form.get("record") {
        Some("here") if here.exists() => existing(cwd, DEFAULT_FILENAME)?,
        Some("new") if !here.exists() => Record::Create(here),
        Some("path") => {
            let path = form.get("path").unwrap_or_default().trim();
            if path.is_empty() {
                return Err("Type the record's path, or choose the record in this folder.".to_string());
            }
            if !path.ends_with(FILE_SUFFIX) {
                return Err(format!("A record's name ends in {FILE_SUFFIX}."));
            }
            existing(cwd, path)?
        }
        _ => return Err("Choose the record the apps use.".to_string()),
    };
    if matches!(program, Program::Fetched(_)) && form.get("install") != Some("yes") {
        return Err("Tick Install ath, so the apps keep working after npm clears its cache.".to_string());
    }
    Ok(Choices { apps, access, record, replace })
}

fn done_page(report: &Report) -> String {
    let set_up = report.outcomes.iter().filter(|outcome| is_set_up(outcome)).count();
    let (title, heading) = if set_up == 0 {
        ("Nothing was set up", "Nothing was set up")
    } else if set_up < report.outcomes.len() {
        ("Some apps were not set up", "Some apps were not set up")
    } else {
        ("Athletic Standard is set up", "Done")
    };
    let mut body = format!("<h1>{heading}</h1>");
    for line in report.lines() {
        body.push_str(&format!("<p>{}</p>", escape(line.trim())));
    }
    body.push_str("<p>You can close this page.</p>");
    page::document(title, &body)
}

/// One app's state, for `ath mcp status`.
fn status_value(seen: &Seen, current: Option<&Path>, env: &BTreeMap<String, String>) -> Value {
    let (entry, ours, program_found, version, error) = match &seen.entry {
        Ok(Found::Entry(entry)) => {
            let program = entry.program(env);
            let version = match &program {
                Some(path) if seen.ours && current.is_some_and(|current| apps::same_file(current, path)) => {
                    Some(VERSION.to_string())
                }
                Some(path) if seen.ours => version_of(path),
                _ => None,
            };
            // Another program's arguments can hold a key, so only its program is
            // given (D400).
            let shown = if seen.ours {
                serde_json::json!({ "command": entry.command, "args": entry.args })
            } else {
                serde_json::json!({ "command": entry.command })
            };
            (shown, seen.ours, program.is_some(), version, None)
        }
        Ok(Found::Other) => (serde_json::json!({ "command": null }), false, false, None, None),
        Ok(Found::Missing) => (Value::Null, false, false, None, None),
        Err(error) => (Value::Null, false, false, None, Some(error.clone())),
    };
    serde_json::json!({
        "app": seen.app.id,
        "name": seen.app.name,
        "found": seen.found,
        "entry": entry,
        "ours": ours,
        "program_found": program_found,
        "version": version,
        "record": seen.settings.as_ref().map(|settings| settings.record.display().to_string()),
        "access": seen.settings.as_ref().map(|settings| serde_json::to_value(&settings.access).unwrap_or(Value::Null)),
        "error": error,
    })
}

/// The version another `ath` program reports.
fn version_of(program: &Path) -> Option<String> {
    let mut command = Command::new(program);
    command.arg("--version").stdin(Stdio::null());
    apps::no_window(&mut command);
    let output = command.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !text.is_empty()).then_some(text)
}

fn status_line(seen: &Seen, value: &Value) -> String {
    let name = seen.app.name;
    if let Err(error) = &seen.entry {
        return format!("{name}: cannot tell: {error}");
    }
    let has_entry = !value["entry"].is_null();
    let access = seen
        .settings
        .as_ref()
        .map(|settings| format!("{}, with {}", settings.access.describe(), settings.record.display()));
    match (has_entry, value["ours"].as_bool() == Some(true)) {
        (true, true) if value["program_found"].as_bool() != Some(true) => format!(
            "{name}: set up, but the program it starts is missing: {}. Run ath mcp install {} to fix it.",
            value["entry"]["command"].as_str().unwrap_or_default(),
            seen.app.id
        ),
        (true, true) => format!(
            "{name}: set up{}. {}.",
            value["version"].as_str().map(|version| format!(", ath {version}")).unwrap_or_default(),
            access
                .map(capitalize)
                .unwrap_or_else(|| "Full access, with the record in the folder it starts in".to_string())
        ),
        (true, false) => format!(
            "{name}: has an entry named ath that starts another program: {}",
            value["entry"]["command"].as_str().unwrap_or("a server that is not a program on this computer")
        ),
        (false, _) if seen.settings.is_some() => {
            format!("{name}: its entry was removed. Run ath mcp install {} to add it again.", seen.app.id)
        }
        (false, _) if seen.found => format!("{name}: found, not set up"),
        (false, _) => format!("{name}: not found on this computer"),
    }
}

fn capitalize(text: String) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => text,
    }
}

/// `ath mcp status`.
pub fn status(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let env = context.io.env.clone();
    let seen = look(&env).map_err(refuse)?;
    let current = this_program();
    let mut values: Vec<Value> = seen.iter().map(|seen| status_value(seen, current.as_deref(), &env)).collect();
    // Apps set up by hand: ath knows their settings but cannot read their entry.
    let saved = settings::load(&env).map_err(refuse)?;
    let by_hand: Vec<(&String, &AppSettings)> =
        saved.apps.iter().filter(|(name, _)| apps::find(name).is_none()).collect();
    for (name, settings) in &by_hand {
        values.push(serde_json::json!({
            "app": name,
            "name": name,
            "by_hand": true,
            "record": settings.record.display().to_string(),
            "access": serde_json::to_value(&settings.access).unwrap_or(Value::Null),
        }));
    }
    let link = super::computer::status_value(&env);
    let value = serde_json::json!({
        "version": VERSION,
        "program": current.as_ref().map(|path| path.display().to_string()),
        "apps": values,
        "link": link,
    });
    context.report(value.clone());
    if args.flag("json") {
        return context.say_json(&value);
    }
    context
        .say(&format!("ath {VERSION}{}", current.map(|path| format!(" at {}", path.display())).unwrap_or_default()))?;
    for (seen, value) in seen.iter().zip(&values) {
        context.say(&status_line(seen, value))?;
    }
    for (name, settings) in &by_hand {
        context.say(&format!(
            "{name}: set up by hand. {}, with {}. ath cannot see its entry.",
            capitalize(settings.access.describe()),
            settings.record.display()
        ))?;
    }
    for line in super::computer::status_lines(&link) {
        context.say(&line)?;
    }
    Ok(())
}

/// `ath mcp remove [app...]`.
pub fn remove(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let json = args.flag("json");
    let env = context.io.env.clone();
    // This read only decides which names are apps set up by hand. The removals
    // are applied to the file as it is when they are saved.
    let saved = settings::load(&env).map_err(refuse)?;
    // A client set up by hand has settings but no app ath knows (spec section
    // 11). Its settings are cleared; its own entry is the athlete's to remove.
    // A name whose settings an earlier remove cleared has nothing left to remove.
    let names = args.arguments("app");
    let every = names.is_empty();
    let (mut known, mut by_hand, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    for id in names {
        let list = if apps::find(&id).is_some() {
            &mut known
        } else if saved.apps.contains_key(&id) {
            &mut by_hand
        } else if saved.removed.contains(&id) {
            &mut gone
        } else {
            &mut known
        };
        if !list.contains(&id) {
            list.push(id);
        }
    }
    let named = named_apps_in(&known)?;
    let seen = look(&env).map_err(refuse)?;
    let chosen: Vec<&Seen> = if every {
        by_hand = saved.apps.keys().filter(|name| apps::find(name).is_none()).cloned().collect();
        seen.iter().filter(|seen| seen.ours || seen.settings.is_some()).collect()
    } else {
        seen.iter().filter(|seen| named.contains(&seen.app)).collect()
    };
    if chosen.is_empty() && by_hand.is_empty() && gone.is_empty() {
        return Err(refuse("no AI app has the connector, so nothing was changed"));
    }
    if every && !args.flag("yes") {
        let names: Vec<&str> =
            chosen.iter().map(|seen| seen.app.name).chain(by_hand.iter().map(String::as_str)).collect();
        if !context.is_interactive() || json {
            return Err(refuse(format!(
                "name the apps to take the connector out of, or add --yes for every app that has it: {}",
                join_names(&names)
            )));
        }
        if !yes(context.ask(&format!("Take the connector out of {}? [y] yes  [n] no ", join_names(&names)))) {
            return Err(refuse("nothing was changed"));
        }
    }
    let mut outcomes = Vec::new();
    // The apps whose settings are cleared or whose entry is taken out.
    let mut cleared: Vec<String> = Vec::new();
    for seen in chosen {
        let had_settings = saved.apps.contains_key(seen.app.id);
        // What the entry named ath is, when it is not this connector's, in
        // the words install and status use.
        let theirs = match &seen.entry {
            Ok(Found::Other) => format!("is {OTHER_SERVER}"),
            _ => "starts another program".to_string(),
        };
        let (result, detail) = match &seen.entry {
            Err(error) => ("failed", error.clone()),
            Ok(Found::Entry(_)) if seen.ours => match apps::remove(seen.app, &env) {
                Ok(changed) => ("removed", changed),
                Err(error) => ("failed", error),
            },
            Ok(Found::Missing) if had_settings => {
                ("cleared", "it had no entry named ath; its saved settings were cleared".to_string())
            }
            Ok(Found::Missing) => ("none", "it had no entry named ath, so nothing was changed".to_string()),
            // The other program's entry stays, but the saved settings go below
            // and the app is marked removed, so the output says both (D399).
            Ok(_) if had_settings => (
                "cleared",
                format!(
                    "its entry named ath {theirs}, so that entry was left alone; its saved settings were cleared, and the connector refuses {} until ath mcp install {} sets it up again",
                    seen.app.name, seen.app.id
                ),
            ),
            Ok(_) => ("left", format!("its entry named ath {theirs}")),
        };
        if result != "failed" && (had_settings || result == "removed") {
            cleared.push(seen.app.id.to_string());
        }
        outcomes
            .push(serde_json::json!({ "app": seen.app.id, "name": seen.app.name, "result": result, "detail": detail }));
    }
    for name in &by_hand {
        cleared.push(name.clone());
        let detail = "its saved settings were cleared, and the connector no longer starts for it; take its entry named ath out of that app yourself";
        outcomes.push(serde_json::json!({ "app": name, "name": name, "result": "cleared", "detail": detail }));
    }
    for name in &gone {
        let detail = "its saved settings were cleared before, so nothing was changed";
        outcomes.push(serde_json::json!({ "app": name, "name": name, "result": "none", "detail": detail }));
    }
    settings::update(&env, |fresh| {
        for name in &cleared {
            fresh.apps.remove(name);
            // With no settings, an app would have full access: a chat that
            // still runs the connector would get it from its next request, and
            // so would an entry ath cannot see. A remove must never widen what
            // an app may do, so the connector refuses it until it is set up
            // again (D392, D399).
            fresh.removed.insert(name.clone());
        }
        Ok(())
    })
    .map_err(refuse)?;
    let value = serde_json::json!({ "apps": outcomes });
    context.report(value.clone());
    if json {
        context.say_json(&value)?;
    } else {
        for outcome in &outcomes {
            let name = outcome["name"].as_str().unwrap_or_default();
            let detail = outcome["detail"].as_str().unwrap_or_default();
            context.say(&match outcome["result"].as_str() {
                Some("removed") => format!("{name}: removed, from {detail}"),
                Some("left") => format!("{name}: left alone, because {detail}"),
                Some("cleared" | "none") => format!("{name}: {detail}"),
                _ => format!("{name}: not changed: {detail}"),
            })?;
        }
    }
    if outcomes.iter().any(|outcome| outcome["result"] == "failed") {
        return Err(Failure::Exit(1));
    }
    Ok(())
}

/// After `ath --update`: point every app whose `ath` entry starts a program that
/// is gone at this installed program, and the link's login item too. Returns a
/// line for each one it fixed.
pub fn refresh(env: &BTreeMap<String, String>) -> Vec<String> {
    let Ok(Program::Ready { path, note: None }) = program_for(env) else { return Vec::new() };
    let Ok(saved) = settings::load(env) else { return Vec::new() };
    let mut lines = Vec::new();
    for app in APPS.iter().filter(|app| saved.apps.contains_key(app.id)) {
        let Ok(Found::Entry(entry)) = apps::read(app, env) else { continue };
        if !entry.is_ours() || entry.program(env).is_some() {
            continue;
        }
        lines.push(match apps::write(app, env, &path) {
            Ok(_) => format!("pointed {} at {}", app.name, path.display()),
            Err(error) => format!("ath: warning: {} still starts a missing program: {error}", app.name),
        });
    }
    lines.extend(super::computer::refresh(env, &path));
    lines
}

/// True when any app is set up, for the update's note on Windows.
pub fn any_set_up(env: &BTreeMap<String, String>) -> bool {
    settings::load(env).is_ok_and(|saved| !saved.apps.is_empty())
}
