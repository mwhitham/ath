//! The AI apps `ath mcp install` can set up, and where each keeps its MCP
//! servers (spec section 14.1).
//!
//! Each app gets one entry named `ath`, at the user level, never in a project
//! file: a project file would hold this computer's paths and could be shared.
//! Claude Code's file is changed only through its own `claude` command, because
//! Claude Code rewrites that file while it runs. Every other file is read,
//! changed with every other entry kept, and replaced in one step.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::json::{Map, Value};

/// The name of the entry in every app.
pub const SERVER_NAME: &str = "ath";

/// How an app keeps its MCP servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// The app's own command adds and removes the entry. `ath` only reads the
    /// file.
    Command(&'static str),
    /// A JSON file with the entry under `mcpServers`.
    Json(Shape),
    /// A TOML file with the entry under `[mcp_servers.ath]`, and a time limit
    /// for each tool call in seconds when the app's own is too short.
    Toml { tool_timeout_sec: Option<i64> },
}

/// The fields of one JSON entry besides `command` and `args`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Nothing else.
    Plain,
    /// `"type": "stdio"`.
    Typed,
    /// `"type": "stdio"` and `"tools": ["*"]`, as the Copilot file has them.
    Copilot,
}

/// One AI app.
#[derive(Debug, PartialEq, Eq)]
pub struct App {
    /// The name `ath mcp install` takes, such as `codex`.
    pub id: &'static str,
    /// The app's own name.
    pub name: &'static str,
    pub format: Format,
}

/// Every app `ath mcp install` can set up, in the order the menu lists them.
pub const APPS: &[App] = &[
    App { id: "claude-code", name: "Claude Code", format: Format::Command("claude") },
    // Codex gives a tool 60 seconds by default, which a large import can pass.
    App { id: "codex", name: "Codex", format: Format::Toml { tool_timeout_sec: Some(600) } },
    App { id: "claude-desktop", name: "Claude Desktop", format: Format::Json(Shape::Plain) },
    App { id: "cursor", name: "Cursor", format: Format::Json(Shape::Typed) },
    App { id: "vscode", name: "VS Code with Copilot", format: Format::Json(Shape::Copilot) },
    App { id: "gemini", name: "Gemini CLI", format: Format::Json(Shape::Plain) },
    App { id: "antigravity", name: "Antigravity CLI", format: Format::Json(Shape::Plain) },
    App { id: "devin", name: "Devin", format: Format::Json(Shape::Plain) },
    App { id: "grok", name: "Grok Build", format: Format::Toml { tool_timeout_sec: None } },
];

/// The app named `id`.
pub fn find(id: &str) -> Option<&'static App> {
    APPS.iter().find(|app| app.id == id)
}

/// The names `ath mcp install` takes, for a message.
pub fn ids() -> String {
    APPS.iter().map(|app| app.id).collect::<Vec<_>>().join(", ")
}

/// The arguments every entry passes to `ath`.
pub fn serve_args(app: &App) -> Vec<String> {
    ["mcp", "serve", "--app", app.id].iter().map(|word| word.to_string()).collect()
}

/// One app's entry named `ath`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub command: String,
    pub args: Vec<String>,
}

impl Entry {
    /// True when the entry starts an `ath` program's connector, at any path.
    pub fn is_ours(&self) -> bool {
        let stem = Path::new(&self.command).file_stem().map(|stem| stem.to_string_lossy().to_ascii_lowercase());
        stem.as_deref() == Some("ath") && self.serves()
    }

    /// True when the entry starts the connector of `program`, or of any `ath`.
    pub fn is_ours_for(&self, program: Option<&Path>, env: &BTreeMap<String, String>) -> bool {
        self.is_ours()
            || (self.serves()
                && program.is_some_and(|program| self.program(env).is_some_and(|mine| same_file(&mine, program))))
    }

    /// The program the entry starts. A bare name, such as `ath`, is looked up on
    /// the environment's `PATH`, as the app itself does. `None` when it is not
    /// there.
    pub fn program(&self, env: &BTreeMap<String, String>) -> Option<PathBuf> {
        let command = Path::new(&self.command);
        if command.components().count() > 1 || command.is_absolute() {
            return command.is_file().then(|| command.to_path_buf());
        }
        find_program(&self.command, env)
    }

    fn serves(&self) -> bool {
        self.args.len() >= 2 && self.args[0] == "mcp" && self.args[1] == "serve"
    }

    /// The program the entry starts, for a message. Its arguments are left
    /// out, because another server's arguments can hold a key
    /// (D400).
    pub fn shown(&self) -> String {
        self.command.clone()
    }
}

/// True when both paths name the same file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn var(env: &BTreeMap<String, String>, name: &str) -> Option<PathBuf> {
    env.get(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// The home folder the apps use: `HOME`, or on Windows `USERPROFILE` first,
/// because the apps there read it and a shell such as MSYS2 sets `HOME` to
/// another folder.
pub fn home(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    if cfg!(windows) {
        return var(env, "USERPROFILE").or_else(|| var(env, "HOME"));
    }
    var(env, "HOME")
}

/// The folder for per-user settings on Linux: `XDG_CONFIG_HOME` or
/// `~/.config`.
fn config_home(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    var(env, "XDG_CONFIG_HOME").or_else(|| home(env).map(|home| home.join(".config")))
}

/// The file that holds the app's MCP servers for this user.
pub fn settings_file(app: &App, env: &BTreeMap<String, String>) -> Option<PathBuf> {
    let home = home(env);
    Some(match app.id {
        "claude-code" => var(env, "CLAUDE_CONFIG_DIR").or(home)?.join(".claude.json"),
        "codex" => var(env, "CODEX_HOME").or_else(|| home.map(|home| home.join(".codex")))?.join("config.toml"),
        "claude-desktop" => {
            let folder = if cfg!(target_os = "macos") {
                home?.join("Library/Application Support/Claude")
            } else if cfg!(windows) {
                var(env, "APPDATA")?.join("Claude")
            } else {
                config_home(env)?.join("Claude")
            };
            folder.join("claude_desktop_config.json")
        }
        "cursor" => home?.join(".cursor").join("mcp.json"),
        "vscode" => {
            var(env, "COPILOT_HOME").or_else(|| home.map(|home| home.join(".copilot")))?.join("mcp-config.json")
        }
        "gemini" => home?.join(".gemini").join("settings.json"),
        "antigravity" => home?.join(".gemini").join("config").join("mcp_config.json"),
        "devin" if cfg!(windows) => var(env, "APPDATA")?.join("devin").join("mcp_config.json"),
        "devin" => home?.join(".config").join("devin").join("mcp_config.json"),
        "grok" => home?.join(".grok").join("config.toml"),
        _ => return None,
    })
}

/// The first program named `name` on the environment's `PATH`.
pub fn find_program(name: &str, env: &BTreeMap<String, String>) -> Option<PathBuf> {
    let path = env.get("PATH").or_else(|| env.get("Path"))?;
    crate::runtime::find_in_path(name, std::ffi::OsStr::new(path))
}

/// The app's own command, for an app changed through one: on `PATH`, or where
/// Claude Code's own installer puts it.
pub fn own_command(app: &App, env: &BTreeMap<String, String>) -> Option<PathBuf> {
    let Format::Command(program) = app.format else { return None };
    find_program(program, env).or_else(|| {
        let home = home(env)?;
        let folders =
            std::env::join_paths([home.join(".local").join("bin"), home.join(".claude").join("local")]).ok()?;
        crate::runtime::find_in_path(program, &folders)
    })
}

/// True when the app looks installed for this user: its command is on `PATH`,
/// or its settings folder exists.
pub fn found(app: &App, env: &BTreeMap<String, String>) -> bool {
    let home = home(env);
    let exists = |path: Option<PathBuf>| path.is_some_and(|path| path.exists());
    let on_path = |names: &[&str]| names.iter().any(|name| find_program(name, env).is_some());
    let folder = settings_file(app, env).and_then(|file| file.parent().map(Path::to_path_buf));
    match app.id {
        "claude-code" => own_command(app, env).is_some() || exists(home.map(|home| home.join(".claude"))),
        "codex" => on_path(&["codex"]) || exists(folder),
        "claude-desktop" => exists(folder),
        "cursor" => on_path(&["cursor"]) || exists(folder),
        "vscode" => on_path(&["code", "copilot"]) || exists(folder),
        "gemini" => on_path(&["gemini"]) || exists(settings_file(app, env)),
        "antigravity" => on_path(&["agy"]) || exists(folder),
        "devin" => on_path(&["devin"]) || exists(folder),
        "grok" => on_path(&["grok"]) || exists(folder),
        _ => false,
    }
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

fn parse_json(path: &Path, text: &str) -> Result<Map<String, Value>, String> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(format!("{} does not hold a JSON object, so ath left it alone", path.display())),
        Err(error) => Err(format!("{} is not plain JSON, so ath left it alone: {error}", path.display())),
    }
}

fn parse_toml(path: &Path, text: &str) -> Result<toml_edit::DocumentMut, String> {
    text.parse::<toml_edit::DocumentMut>()
        .map_err(|error| format!("{} is not valid TOML, so ath left it alone: {error}", path.display()))
}

fn json_entry(value: &Value) -> Option<Entry> {
    let command = value.get("command")?.as_str()?.to_string();
    let args = value
        .get("args")
        .and_then(Value::as_array)
        .map(|args| args.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    Some(Entry { command, args })
}

fn toml_entry(item: &toml_edit::Item) -> Option<Entry> {
    let command = item.get("command")?.as_str()?.to_string();
    let args = item
        .get("args")
        .and_then(toml_edit::Item::as_array)
        .map(|args| args.iter().filter_map(|arg| arg.as_str()).map(str::to_string).collect())
        .unwrap_or_default();
    Some(Entry { command, args })
}

/// What the app's settings say about an entry named `ath`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// No entry named `ath`.
    Missing,
    /// An entry named `ath` that starts a program.
    Entry(Entry),
    /// An entry named `ath` that `ath` cannot read, such as a web address.
    Other,
}

/// Read the app's entry named `ath`.
pub fn read(app: &App, env: &BTreeMap<String, String>) -> Result<Found, String> {
    let path = settings_file(app, env).ok_or_else(|| missing_home(app))?;
    let Some(text) = read_text(&path)? else { return Ok(Found::Missing) };
    match app.format {
        Format::Command(_) | Format::Json(_) => {
            let map = parse_json(&path, &text)?;
            match map.get("mcpServers").and_then(|servers| servers.get(SERVER_NAME)) {
                None => Ok(Found::Missing),
                Some(value) => Ok(json_entry(value).map_or(Found::Other, Found::Entry)),
            }
        }
        Format::Toml { .. } => {
            let document = parse_toml(&path, &text)?;
            match document.get("mcp_servers").and_then(|servers| servers.get(SERVER_NAME)) {
                None => Ok(Found::Missing),
                Some(item) => Ok(toml_entry(item).map_or(Found::Other, Found::Entry)),
            }
        }
    }
}

fn missing_home(app: &App) -> String {
    format!("{}'s settings folder is not known, because HOME (or APPDATA on Windows) is not set", app.name)
}

/// Write the app's entry named `ath`, so that it starts `program`. Returns the
/// file that holds it.
///
/// An entry that is already Athletic Standard's is changed in place: its command
/// and arguments are set, and every other key the athlete gave it stays. An entry
/// for another program, which the athlete agreed to replace, is written new.
///
/// Claude Code's entry is taken out and added again with `claude`. When the add
/// fails, the old entry is added back, so Claude Code keeps what it had. No
/// message holds the entry's values.
pub fn write(app: &App, env: &BTreeMap<String, String>, program: &Path) -> Result<String, String> {
    let path = settings_file(app, env).ok_or_else(|| missing_home(app))?;
    let command = program.display().to_string();
    let args = serve_args(app);
    let keep = matches!(read(app, env)?, Found::Entry(entry) if entry.is_ours_for(Some(program), env));
    match app.format {
        Format::Command(_) => {
            // The whole entry as it is now, whatever program it starts, to put
            // back if the new one cannot be added.
            let old = command_entry(&path)?;
            // Keys the athlete gave Athletic Standard's entry, such as `env`,
            // which `claude mcp add` cannot carry.
            let own: Vec<String> = match &old {
                Some(Value::Object(entry)) if keep => {
                    entry.keys().filter(|key| !matches!(key.as_str(), "type" | "command" | "args")).cloned().collect()
                }
                _ => Vec::new(),
            };
            if let Some(old) = &old {
                run_own_command(app, env, &OwnCommand::remove().hiding(old, !keep))?;
            }
            let add = match &old {
                Some(Value::Object(entry)) if !own.is_empty() => {
                    let mut entry = entry.clone();
                    entry.insert("type".into(), Value::from("stdio"));
                    entry.insert("command".into(), Value::from(command));
                    entry.insert("args".into(), Value::from(args));
                    OwnCommand::add_json(&Value::Object(entry), false)
                }
                _ => {
                    let mut words = vec!["mcp", "add", "-s", "user", SERVER_NAME, "--", command.as_str()];
                    words.extend(args.iter().map(String::as_str));
                    OwnCommand::plain(&words)
                }
            };
            let Err(error) = run_own_command(app, env, &add) else { return Ok(path.display().to_string()) };
            let Some(old) = old else { return Err(error) };
            // The old entry goes back, so Claude Code keeps what it had. Its
            // values are on that command line while it runs, as they are for
            // an update (D400).
            match run_own_command(app, env, &OwnCommand::add_json(&old, !keep)) {
                Ok(_) => Err(format!("the new entry could not be added, so the old one was put back: {error}")),
                Err(again) => {
                    // Only keys that held something are named. `claude mcp add`
                    // writes an empty `env` into every entry it makes, and there
                    // is nothing in it to add back.
                    let filled: Vec<&str> = match &old {
                        Value::Object(entry) => own
                            .iter()
                            .filter(|key| entry.get(key.as_str()).is_some_and(holds_something))
                            .map(String::as_str)
                            .collect(),
                        _ => Vec::new(),
                    };
                    let keys = if filled.is_empty() {
                        String::new()
                    } else {
                        format!(", then add back the keys the old entry had: {}", filled.join(", "))
                    };
                    Err(format!(
                        "the new entry could not be added: {error}. The old entry named ath was taken out and could not be put back: {again}. Run ath mcp install {} again to add the connector{keys}",
                        app.id
                    ))
                }
            }
        }
        Format::Json(shape) => {
            let mut map = parse_json(&path, &read_text(&path)?.unwrap_or_default())?;
            let servers = map.entry("mcpServers").or_insert_with(|| Value::Object(Map::new()));
            let Value::Object(servers) = servers else {
                return Err(format!("mcpServers in {} is not an object, so ath left it alone", path.display()));
            };
            let mut entry = match servers.get(SERVER_NAME) {
                Some(Value::Object(old)) if keep => old.clone(),
                _ => Map::new(),
            };
            if shape != Shape::Plain && !entry.contains_key("type") {
                entry.insert("type".into(), Value::from("stdio"));
            }
            entry.insert("command".into(), Value::from(command));
            entry.insert("args".into(), Value::from(args));
            if shape == Shape::Copilot && !entry.contains_key("tools") {
                entry.insert("tools".into(), Value::from(vec!["*"]));
            }
            servers.insert(SERVER_NAME.into(), Value::Object(entry));
            replace(&path, &(crate::json::to_pretty(&Value::Object(map)) + "\n"))?;
            Ok(path.display().to_string())
        }
        Format::Toml { tool_timeout_sec } => {
            let mut document = parse_toml(&path, &read_text(&path)?.unwrap_or_default())?;
            // An inline `mcp_servers = { ... }` becomes a table of its own, so
            // the entry can be added beside the others.
            if let Some(inline) = document.get("mcp_servers").and_then(toml_edit::Item::as_inline_table).cloned() {
                let mut table = inline.into_table();
                table.set_implicit(true);
                document.insert("mcp_servers", toml_edit::Item::Table(table));
            }
            if document.get("mcp_servers").is_none() {
                let mut servers = toml_edit::Table::new();
                servers.set_implicit(true);
                document.insert("mcp_servers", toml_edit::Item::Table(servers));
            }
            let Some(servers) = document.get_mut("mcp_servers").and_then(toml_edit::Item::as_table_mut) else {
                return Err(format!("mcp_servers in {} is not a table, so ath left it alone", path.display()));
            };
            let mut list = toml_edit::Array::new();
            for arg in &args {
                list.push(arg.as_str());
            }
            match servers.get_mut(SERVER_NAME).and_then(toml_edit::Item::as_table_like_mut) {
                Some(entry) if keep => {
                    entry.insert("command", toml_edit::value(command));
                    entry.insert("args", toml_edit::value(list));
                    if let Some(seconds) = tool_timeout_sec {
                        if entry.get("tool_timeout_sec").is_none() {
                            entry.insert("tool_timeout_sec", toml_edit::value(seconds));
                        }
                    }
                }
                _ => {
                    let mut entry = toml_edit::Table::new();
                    entry.insert("command", toml_edit::value(command));
                    entry.insert("args", toml_edit::value(list));
                    if let Some(seconds) = tool_timeout_sec {
                        entry.insert("tool_timeout_sec", toml_edit::value(seconds));
                    }
                    servers.insert(SERVER_NAME, toml_edit::Item::Table(entry));
                }
            }
            replace(&path, &document.to_string())?;
            Ok(path.display().to_string())
        }
    }
}

/// Whether a key's value holds anything. `null`, `""`, `[]`, and `{}` do not.
fn holds_something(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        _ => true,
    }
}

/// The whole entry named `ath` in Claude Code's file, whatever it holds.
fn command_entry(path: &Path) -> Result<Option<Value>, String> {
    let Some(text) = read_text(path)? else { return Ok(None) };
    let map = parse_json(path, &text)?;
    Ok(map.get("mcpServers").and_then(|servers| servers.get(SERVER_NAME)).cloned())
}

/// Take the app's entry named `ath` out. Returns the file that held it.
pub fn remove(app: &App, env: &BTreeMap<String, String>) -> Result<String, String> {
    let path = settings_file(app, env).ok_or_else(|| missing_home(app))?;
    match app.format {
        Format::Command(_) => {
            let remove = match command_entry(&path)? {
                Some(old) => OwnCommand::remove().hiding(&old, false),
                None => OwnCommand::remove(),
            };
            run_own_command(app, env, &remove)?;
            Ok(path.display().to_string())
        }
        Format::Json(_) => {
            let Some(text) = read_text(&path)? else { return Ok(path.display().to_string()) };
            let mut map = parse_json(&path, &text)?;
            if let Some(Value::Object(servers)) = map.get_mut("mcpServers") {
                servers.shift_remove(SERVER_NAME);
            }
            replace(&path, &(crate::json::to_pretty(&Value::Object(map)) + "\n"))?;
            Ok(path.display().to_string())
        }
        Format::Toml { .. } => {
            let Some(text) = read_text(&path)? else { return Ok(path.display().to_string()) };
            let mut document = parse_toml(&path, &text)?;
            if let Some(servers) = document.get_mut("mcp_servers").and_then(toml_edit::Item::as_table_like_mut) {
                servers.remove(SERVER_NAME);
            }
            replace(&path, &document.to_string())?;
            Ok(path.display().to_string())
        }
    }
}

/// A command for the app's own program, and what a message may show of it.
struct OwnCommand {
    words: Vec<String>,
    /// The command line for a message, with an entry's JSON shown as `<entry>`.
    shown: String,
    /// Values no message may hold, longest first.
    hidden: Vec<String>,
}

/// What a hidden value is shown as.
const HIDDEN: &str = "<hidden>";

/// The shortest value that is hidden. A shorter one, such as `1`, is no key,
/// and taking it out would scramble the message.
const HIDDEN_FROM: usize = 4;

impl OwnCommand {
    fn plain(words: &[&str]) -> OwnCommand {
        let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
        OwnCommand { shown: words.join(" "), words, hidden: Vec::new() }
    }

    /// `mcp remove -s user ath`.
    fn remove() -> OwnCommand {
        OwnCommand::plain(&["mcp", "remove", "-s", "user", SERVER_NAME])
    }

    /// `mcp add-json -s user ath <entry>`, hiding the entry's values.
    fn add_json(entry: &Value, every: bool) -> OwnCommand {
        let mut words: Vec<String> =
            ["mcp", "add-json", "-s", "user", SERVER_NAME].iter().map(|word| word.to_string()).collect();
        let shown = format!("{} <entry>", words.join(" "));
        words.push(crate::json::to_string(entry));
        OwnCommand { words, shown, hidden: Vec::new() }.hiding(entry, every)
    }

    /// The same command, with every text value in `entry` hidden, except its
    /// `type` and, when `every` is false, the `command` and `args` of Athletic
    /// Standard's own entry. Another program's arguments can hold a key, so
    /// `every` hides them too.
    fn hiding(mut self, entry: &Value, every: bool) -> OwnCommand {
        let mut found = Vec::new();
        match entry {
            Value::Object(map) => {
                for (key, value) in map {
                    if key == "type" || (!every && matches!(key.as_str(), "command" | "args")) {
                        continue;
                    }
                    texts(value, &mut found);
                }
            }
            other => texts(other, &mut found),
        }
        for value in found {
            // A program that echoes its arguments shows the value as JSON, with
            // quotes and backslashes escaped.
            let quoted = crate::json::to_string(&Value::String(value.clone()));
            let escaped = quoted[1..quoted.len() - 1].to_string();
            for form in [value, escaped] {
                if form.chars().count() >= HIDDEN_FROM && !self.hidden.contains(&form) {
                    self.hidden.push(form);
                }
            }
        }
        self.hidden.sort_by_key(|value| std::cmp::Reverse(value.len()));
        self
    }

    /// `text` with every hidden value taken out.
    fn clean(&self, text: &str) -> String {
        self.hidden.iter().fold(text.to_string(), |text, value| text.replace(value.as_str(), HIDDEN))
    }
}

/// Every text value under `value`.
fn texts(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => found.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| texts(item, found)),
        Value::Object(map) => map.values().for_each(|item| texts(item, found)),
        _ => {}
    }
}

/// Run the app's own command, with this command's environment. A failure
/// shows the command as `command.shown`, and what the program said with every
/// hidden value taken out, because the program can repeat its arguments.
fn run_own_command(app: &App, env: &BTreeMap<String, String>, command: &OwnCommand) -> Result<String, String> {
    let Format::Command(name) = app.format else { unreachable!("only a command app runs its command") };
    let program = own_command(app, env)
        .ok_or_else(|| format!("{}'s {name} command is not on PATH, so ath cannot change its settings", app.name))?;
    let mut process = Command::new(&program);
    process.args(&command.words).env_clear().envs(env).stdin(std::process::Stdio::null());
    no_window(&mut process);
    let output = process.output().map_err(|error| format!("cannot run {}: {error}", program.display()))?;
    let shown = format!("{name} {}", command.shown);
    if output.status.success() {
        return Ok(shown);
    }
    let said = command.clean(String::from_utf8_lossy(&output.stderr).trim());
    let said = if said.is_empty() { command.clean(String::from_utf8_lossy(&output.stdout).trim()) } else { said };
    Err(format!("{shown} failed: {}", if said.is_empty() { "it gave no reason".to_string() } else { said }))
}

/// On Windows, start a console program without opening a window for it.
pub fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Replace `path` with `text` in one step, keeping the file's permissions.
///
/// A settings file that is a link, as dotfile managers make, is followed, so the
/// file it points to changes and the link stays. The new text is written to a
/// private file first, so another user never reads it half-written.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let target = match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => std::fs::canonicalize(path)
            .map_err(|error| format!("{} is a link ath cannot follow: {error}", path.display()))?,
        _ => path.to_path_buf(),
    };
    let folder = target.parent().ok_or_else(|| format!("{} has no folder", target.display()))?;
    std::fs::create_dir_all(folder).map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    let name = target.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = folder.join(format!(".{name}.ath-{}", uuid::Uuid::new_v4().simple()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&temporary).and_then(|mut file| {
        use std::io::Write;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("cannot write {}: {error}", temporary.display()));
    }
    if let Ok(metadata) = std::fs::metadata(&target) {
        let _ = std::fs::set_permissions(&temporary, metadata.permissions());
    }
    std::fs::rename(&temporary, &target).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        format!("cannot replace {}: {error}", target.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(home: &Path) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("HOME".to_string(), home.display().to_string());
        env.insert("USERPROFILE".to_string(), home.display().to_string());
        env.insert("APPDATA".to_string(), home.join("AppData").display().to_string());
        env.insert("PATH".to_string(), String::new());
        env
    }

    #[test]
    fn a_json_file_keeps_every_other_entry_and_setting() {
        let home = tempfile::tempdir().unwrap();
        let env = env(home.path());
        let cursor = find("cursor").unwrap();
        let path = settings_file(cursor, &env).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "{\n  \"theme\": \"dark\",\n  \"mcpServers\": { \"other\": { \"command\": \"other\" } }\n}\n",
        )
        .unwrap();
        assert_eq!(read(cursor, &env).unwrap(), Found::Missing);
        write(cursor, &env, Path::new("/opt/ath/bin/ath")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["theme"], "dark");
        assert_eq!(value["mcpServers"]["other"]["command"], "other");
        assert_eq!(value["mcpServers"]["ath"]["type"], "stdio");
        assert_eq!(value["mcpServers"]["ath"]["args"], serde_json::json!(["mcp", "serve", "--app", "cursor"]));
        let Found::Entry(entry) = read(cursor, &env).unwrap() else { panic!("the entry is there") };
        assert!(entry.is_ours());
        assert!(text.find("theme").unwrap() < text.find("mcpServers").unwrap(), "the key order is kept");
        remove(cursor, &env).unwrap();
        assert_eq!(read(cursor, &env).unwrap(), Found::Missing);
        let value: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["mcpServers"]["other"]["command"], "other");
    }

    #[test]
    fn a_toml_file_keeps_its_comments_and_gets_the_time_limit() {
        let home = tempfile::tempdir().unwrap();
        let env = env(home.path());
        let codex = find("codex").unwrap();
        let path = settings_file(codex, &env).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "# my settings\nmodel = \"gpt\"\n\n[mcp_servers.other]\ncommand = \"other\"\n").unwrap();
        write(codex, &env, Path::new("/opt/ath/bin/ath")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# my settings\nmodel = \"gpt\"\n"), "{text}");
        assert!(text.contains("[mcp_servers.ath]\ncommand = \"/opt/ath/bin/ath\""), "{text}");
        assert!(text.contains("tool_timeout_sec = 600"), "{text}");
        let Found::Entry(entry) = read(codex, &env).unwrap() else { panic!("the entry is there") };
        assert_eq!(entry.args, vec!["mcp", "serve", "--app", "codex"]);
        remove(codex, &env).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[mcp_servers.other]") && !text.contains("mcp_servers.ath"), "{text}");
    }

    #[test]
    fn a_file_ath_cannot_read_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let env = env(home.path());
        let gemini = find("gemini").unwrap();
        let path = settings_file(gemini, &env).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ // a comment\n}\n").unwrap();
        assert!(write(gemini, &env, Path::new("/opt/ath")).unwrap_err().contains("left it alone"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ // a comment\n}\n");
    }

    #[test]
    fn only_an_ath_connector_counts_as_ours() {
        let ours = Entry { command: "/usr/local/bin/ath".into(), args: vec!["mcp".into(), "serve".into()] };
        assert!(ours.is_ours());
        let old = Entry { command: "/old/place/ath".into(), args: vec!["mcp".into(), "serve".into(), "--app".into()] };
        assert!(old.is_ours(), "an entry at an old path is still ours, so an install updates it");
        let other = Entry { command: "npx".into(), args: vec!["-y".into(), "other".into()] };
        assert!(!other.is_ours());
        // Every app has a settings file once the home folder is known.
        let home = tempfile::tempdir().unwrap();
        for app in APPS {
            assert!(settings_file(app, &env(home.path())).is_some(), "{}", app.id);
        }
    }

    #[test]
    fn a_message_never_holds_an_entrys_values() {
        let ours = serde_json::json!({
            "type": "stdio", "command": "/opt/ath", "args": ["mcp", "serve"],
            "env": { "TOKEN": "invented-token-0042", "NOTE": "a \"quoted\\path\" here", "ON": "1" },
            "headers": [{ "Authorization": "Bearer invented-bearer-77" }]
        });
        let add = OwnCommand::add_json(&ours, false);
        assert_eq!(add.shown, "mcp add-json -s user ath <entry>");
        let echoed = format!("error: {}; raw a \"quoted\\path\" here", add.words.join(" "));
        let clean = add.clean(&echoed);
        for value in ["invented-token-0042", "quoted", "invented-bearer-77"] {
            assert!(!clean.contains(value), "{value}: {clean}");
        }
        assert!(clean.contains("\"ON\":\"1\""), "a short value stays, so the message reads: {clean}");
        assert!(clean.contains("/opt/ath") && clean.contains("serve"), "ath's own command stays: {clean}");
        // Another program's arguments are hidden too, in the remove that goes first.
        let theirs =
            serde_json::json!({ "type": "stdio", "command": "other-server", "args": ["--api-key", "invented-key-9"] });
        let remove = OwnCommand::remove().hiding(&theirs, true);
        assert_eq!(remove.shown, "mcp remove -s user ath");
        assert_eq!(remove.clean("other-server --api-key invented-key-9"), "<hidden> <hidden> <hidden>");
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_home_folder_is_the_one_the_apps_read() {
        let mut env = BTreeMap::new();
        env.insert("HOME".to_string(), "C:\\msys64\\home\\me".to_string());
        env.insert("USERPROFILE".to_string(), "C:\\Users\\me".to_string());
        assert_eq!(home(&env), Some(PathBuf::from("C:\\Users\\me")));
        env.remove("USERPROFILE");
        assert_eq!(home(&env), Some(PathBuf::from("C:\\msys64\\home\\me")));
    }
}
