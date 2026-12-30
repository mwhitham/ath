//! Run one tool: turn its inputs into the command's words, run the command in
//! this process with its streams held in memory, and return what it printed and
//! reported (spec section 12.2).
//!
//! The command runs through `cli::run_with_outcome`, the one command-line entry
//! point, so every check, refusal, and message the terminal has applies. Nothing
//! the command prints reaches this process's own standard output, which carries
//! only MCP messages.

use std::collections::BTreeMap;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

use crate::cli::runtime::{Io, Services, Terminal};
use crate::cli::spec::OptionKind;
use crate::json::{Map, Value};
use crate::runtime::keyring::KeyRefusal;

use super::catalog::{argument_id, input, Input, Kind, ToolSpec, Typed};

/// How a tool call runs the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Run a read, or a change without a preview, as it is.
    Run,
    /// Show what a saving command would save, and save nothing.
    Preview,
    /// Save what the preview showed.
    Save,
}

/// One tool call.
pub struct Call<'a> {
    pub tool: &'static ToolSpec,
    pub inputs: &'a Map<String, Value>,
    /// The record the AI app was set up with.
    pub record: &'a Path,
    pub mode: Mode,
    /// Through a hosted connector, which never names files on the computer
    /// (D384).
    pub hosted: bool,
    /// The ID the athlete typed to confirm a change that cannot be undone.
    pub confirmation: Option<String>,
    /// The code of the list the athlete confirmed with that ID, for `erase`
    /// and `repair` from the saved versions (D403).
    pub confirmed_list: Option<String>,
    /// The AI app, recorded as the agent that wrote an entry (spec section
    /// 12.8).
    pub agent: Option<String>,
}

/// What a command printed and reported.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ran {
    /// The command line that ran, without the record path, for the athlete to
    /// read. A preview's line also leaves out the `--json` the connector adds.
    pub shown: String,
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
    /// What the command reported it saved or did.
    pub outcome: Option<Value>,
}

/// The saving commands that also print their result as JSON when `--yes` and
/// `--json` are given together: `pull` (D358), `sync on` (D406), and `apply
/// --save`. Every other command reads `--json` as a preview (rule S18), so its
/// save gets `--yes` alone.
fn save_prints_json(path: &[&str]) -> bool {
    matches!(path, ["pull"] | ["sync", "on"] | ["apply"])
}

/// The command's words for a call, in three parts.
#[derive(Clone)]
struct Words {
    /// The command's name, and its options: the call's inputs, then `--file`
    /// and `--agent`.
    options: Vec<String>,
    /// What the connector adds for the call's mode: `--json` for a preview,
    /// or `--yes` and the typed ID for a save.
    mode: Vec<String>,
    /// The values of the command's arguments.
    arguments: Vec<String>,
}

impl Words {
    /// Every word, in the order the command reads them, with `--` before the
    /// arguments, so a value that starts with `-` is not read as an option.
    fn all(&self) -> Vec<String> {
        let mut words = self.options.clone();
        words.extend(self.mode.iter().cloned());
        if !self.arguments.is_empty() {
            words.push("--".into());
            words.extend(self.arguments.iter().cloned());
        }
        words
    }
}

/// The command's words for this call.
pub fn words(call: &Call<'_>) -> Result<Vec<String>, String> {
    parts(call, true).map(|words| words.all())
}

/// The command's words for this call, with `--file` and the record's path
/// when `file` is true and the command takes a record.
fn parts(call: &Call<'_>, file: bool) -> Result<Words, String> {
    let tool = call.tool;
    let path = tool.path;
    let mut words: Vec<String> = path.iter().map(|word| word.to_string()).collect();
    let mut mode = Vec::new();
    if path.is_empty() {
        if let Some(name) = call.inputs.keys().next() {
            return Err(format!("update takes no inputs, but got {name}"));
        }
        words.push("--update".into());
        return Ok(Words { options: words, mode, arguments: Vec::new() });
    }
    let command = tool.command();
    let mut known: Vec<String> = Vec::new();
    for option in command.options {
        if option.kind == OptionKind::Version {
            continue;
        }
        let id = option.id;
        let kind = input(path, id);
        if matches!(kind, Input::Hidden) {
            continue;
        }
        known.push(id.to_string());
        let Some(value) = call.inputs.get(id) else { continue };
        if call.hosted && matches!(kind, Input::Path) {
            return Err(hosted_path(id));
        }
        if matches!(kind, Input::Path) {
            full_paths(id, value)?;
        }
        let long = option.long().to_string();
        if !option.takes_value() {
            let on = value.as_bool().ok_or_else(|| format!("{id} must be true or false"))?;
            if option.negated() {
                if !on {
                    words.push(long);
                }
            } else if on {
                words.push(long);
            }
            continue;
        }
        match kind {
            Input::Pairs => {
                let pairs = value.as_object().ok_or_else(|| format!("{id} must be an object of names and values"))?;
                for (name, value) in pairs {
                    words.push(long.clone());
                    words.push(format!("{name}={}", text(value)));
                }
            }
            Input::Json => {
                words.push(long);
                words.push(crate::json::to_string(value));
            }
            _ if option.repeatable => {
                let items = value.as_array().ok_or_else(|| format!("{id} must be a list"))?;
                for item in items {
                    words.push(long.clone());
                    words.push(text(item));
                }
            }
            _ => {
                words.push(long);
                words.push(text(value));
            }
        }
    }
    if file && command.option("file").is_some() {
        words.push("--file".into());
        words.push(call.record.display().to_string());
    }
    if let Some(agent) = &call.agent {
        if command.option("agent").is_some() {
            words.push("--agent".into());
            words.push(agent.clone());
        }
    }
    match (call.mode, tool.kind) {
        (Mode::Preview, Kind::Save) => {
            // `apply --save` without `--yes` writes nothing and returns the
            // record it would save, so the athlete sees what the save writes.
            if path == ["apply"] {
                mode.push("--save".into());
            }
            mode.push("--json".into());
        }
        (Mode::Preview, _) => return Err(format!("{} saves nothing, so it has no preview", tool.name())),
        (Mode::Save, Kind::Save) => {
            if path == ["apply"] {
                mode.push("--save".into());
            }
            mode.push("--yes".into());
            if save_prints_json(path) {
                mode.push("--json".into());
            }
            match (tool.typed, &call.confirmation) {
                (Some(Typed::RecordId), Some(id)) => {
                    mode.push("--confirm-erasure".into());
                    mode.push(id.clone());
                    mode.push("--expect-erasure".into());
                    mode.push(confirmed_list(call)?);
                }
                (Some(Typed::Migration), Some(id)) => {
                    mode.push("--confirm-migration".into());
                    mode.push(id.clone());
                }
                (Some(Typed::RevisionAlign), Some(id)) => {
                    mode.push("--confirm-revision-align".into());
                    mode.push(id.clone());
                    mode.push("--expect-revision-align".into());
                    mode.push(confirmed_list(call)?);
                }
                _ => {}
            }
        }
        (Mode::Save, _) => return Err(format!("{} has no saving step", tool.name())),
        (Mode::Run, Kind::Save) => return Err(format!("{} saves something: preview it, then save it", tool.name())),
        (Mode::Run, _) => {
            if tool.json {
                mode.push("--json".into());
            }
            if tool.kind == Kind::Direct && command.option("yes").is_some() {
                mode.push("--yes".into());
            }
        }
    }
    let mut positional = Vec::new();
    for argument in command.arguments {
        let id = argument_id(argument.name);
        let kind = input(path, &id);
        if matches!(kind, Input::Hidden) {
            continue;
        }
        known.push(id.clone());
        let Some(value) = call.inputs.get(&id) else {
            // A hosted app cannot send a file input, so its refusal is the one
            // that says to run the command on the computer (D384).
            if argument.required && call.hosted && matches!(kind, Input::Path) {
                return Err(hosted_path(&id));
            }
            if argument.required {
                return Err(format!("{id} is required"));
            }
            continue;
        };
        if call.hosted && matches!(kind, Input::Path) {
            return Err(hosted_path(&id));
        }
        if matches!(kind, Input::Path) {
            full_paths(&id, value)?;
        }
        match value {
            Value::Array(items) if argument.variadic => positional.extend(items.iter().map(text)),
            other => positional.push(text(other)),
        }
    }
    for name in call.inputs.keys() {
        if !known.contains(name) {
            return Err(format!("{} has no input named {name}", tool.name()));
        }
    }
    Ok(Words { options: words, mode, arguments: positional })
}

/// The command the athlete can run in a terminal to make a change that needs
/// a typed ID, for an app that cannot show the form that asks for it (spec
/// section 12.5). It holds the command's words with the call's inputs, and
/// `--file` with the record's path when the record is on this computer, so it
/// works in any folder. It leaves out what the connector adds for itself:
/// `--json`, `--yes`, the typed ID, and the app's name, because the athlete
/// makes this change. `--` comes only before an argument that starts with
/// `-`, the one case where the command needs it. Each word is quoted with
/// [`quoted`], so the command runs as it is printed.
pub fn terminal(
    tool: &'static ToolSpec,
    inputs: &Map<String, Value>,
    record: Option<&Path>,
    hosted: bool,
) -> Result<String, String> {
    let words = terminal_words(tool, inputs, record, hosted)?;
    let quoted: Vec<String> = words.iter().map(|word| quoted(word)).collect();
    Ok(format!("ath {}", quoted.join(" ")))
}

/// The words of [`terminal`], without `ath` and unquoted.
fn terminal_words(
    tool: &'static ToolSpec,
    inputs: &Map<String, Value>,
    record: Option<&Path>,
    hosted: bool,
) -> Result<Vec<String>, String> {
    let call = Call {
        tool,
        inputs,
        record: record.unwrap_or(Path::new("")),
        mode: Mode::Preview,
        hosted,
        confirmation: None,
        confirmed_list: None,
        agent: None,
    };
    let Words { mut options, arguments, .. } = parts(&call, record.is_some())?;
    if arguments.iter().any(|argument| argument.starts_with('-')) {
        options.push("--".into());
    }
    options.extend(arguments);
    Ok(options)
}

/// One word as the athlete's shell reads it: as it is when each of its
/// characters is one the shell takes as it is, or else in single quotes. A
/// quote inside is written the way that shell reads it: `'\''` for the shell
/// on macOS and Linux, and doubled for PowerShell on Windows. PowerShell reads
/// the typographic quotes `‘ ’ ‚ ‛` as single quotes too, so each of them is
/// doubled as well. A backslash separates folders on Windows, and is an escape
/// character in the other shells, so only Windows takes it as it is.
pub fn quoted(word: &str) -> String {
    quoted_for(word, cfg!(windows))
}

/// The characters PowerShell reads as a single quote. Inside single quotes,
/// each one is written twice to stand for itself.
const POWERSHELL_SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// `quoted` for PowerShell when `windows` is true, and for the shell on macOS
/// and Linux when it is false.
fn quoted_for(word: &str, windows: bool) -> String {
    let plain = !word.is_empty()
        && word.chars().all(|c| {
            c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '=' | '+') || (windows && c == '\\')
        });
    if plain {
        word.to_string()
    } else if windows {
        let mut out = String::from("'");
        for c in word.chars() {
            out.push(c);
            if POWERSHELL_SINGLE_QUOTES.contains(&c) {
                out.push(c);
            }
        }
        out.push('\'');
        out
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// The code of the list the athlete confirmed with the typed ID. The ID holds
/// for that list only, so a call that brings the ID without it changes
/// nothing (D403).
fn confirmed_list(call: &Call<'_>) -> Result<String, String> {
    call.confirmed_list.clone().ok_or_else(|| {
        format!(
            "{} came with the ID the athlete typed but without the list the athlete confirmed, so nothing was changed. An ath-host older than this computer sends no list: update ath-host, then call {} again.",
            call.tool.name(),
            call.tool.name()
        )
    })
}

/// A path input must be a full path: the connector runs beside the record, not
/// in the folder the app works in, so a short path could name another file.
fn full_paths(id: &str, value: &Value) -> Result<(), String> {
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    for item in items {
        let path = text(item);
        if !Path::new(&path).is_absolute() {
            let example =
                if cfg!(windows) { "C:\\Users\\you\\Downloads\\photo.jpg" } else { "/Users/you/Downloads/photo.jpg" };
            return Err(format!("{id} must be a full path, such as {example}, not {path}"));
        }
    }
    Ok(())
}

fn hosted_path(id: &str) -> String {
    format!(
        "{id} names a file on the athlete's computer, which a hosted connector cannot do. Run this command on the computer instead."
    )
}

/// The text of an input value: a string as it is, a number or a boolean as
/// JSON prints it.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => crate::json::to_string(other),
    }
}

/// The command line as the athlete reads it: `ath` and the words, without the
/// record path the connector adds, each quoted as [`quoted`] does. A `--data`
/// value is shown as `<data>`: it can hold parts of a record the app may not
/// read, put back before a change (D374), and the summary must never repeat
/// them. A hosted connector that saves on a copy of the record shows the same
/// line (spec section 15.3).
pub fn shown(words: &[String]) -> String {
    let mut out = vec!["ath".to_string()];
    let mut skip = false;
    let mut data = false;
    for word in words {
        if skip {
            skip = false;
            continue;
        }
        if data {
            data = false;
            out.push("<data>".to_string());
            continue;
        }
        if word == "--file" {
            skip = true;
            continue;
        }
        if word == "--data" {
            data = true;
            out.push(word.clone());
            continue;
        }
        out.push(quoted(word));
    }
    out.join(" ")
}

/// A hidden secret prompt that refuses: the connector never reads a secret from
/// the chat (D378). A page asks for it instead.
fn no_secret(_: &str, _: &mut dyn Read) -> Result<String, KeyRefusal> {
    Err(KeyRefusal::new("a secret is never typed into a chat; the connector asks for it on a page instead"))
}

/// The services a tool call's command uses.
pub fn services() -> Services {
    Services { prompt_secret: no_secret, ..Services::default() }
}

/// Run the call's command in this process.
pub fn run(call: &Call<'_>, env: &BTreeMap<String, String>, stdin: &[u8], services: Services) -> Result<Ran, String> {
    run_attaching(call, env, stdin, services, &[])
}

/// [`run`], with files the connector wrote itself, such as photos the athlete
/// sent in a hosted chat, given as `--attachment`. The summary shows their names,
/// not where they were written.
pub fn run_attaching(
    call: &Call<'_>,
    env: &BTreeMap<String, String>,
    stdin: &[u8],
    services: Services,
    attachments: &[PathBuf],
) -> Result<Ran, String> {
    let parts = parts(call, true)?;
    // Right after the command's own words, before any option: a later `--` can
    // be an option's value, not the end of the options.
    let at = call.tool.path.len().min(parts.options.len());
    let attached = |mut words: Vec<String>, shown: bool| {
        let mut added = Vec::new();
        for path in attachments {
            added.push("--attachment".to_string());
            // The summary shows each file by its name, not where it was written.
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
            added.push(if shown { name.unwrap_or_default() } else { path.display().to_string() });
        }
        words.splice(at..at, added);
        words
    };
    let words = attached(parts.all(), false);
    // A preview's summary names the change it shows, so it leaves out the
    // `--json` the connector adds to read the preview.
    let mut summed = parts.clone();
    if call.mode == Mode::Preview {
        summed.mode.retain(|word| word != "--json");
    }
    let summary = shown(&attached(summed.all(), true));
    let cwd: PathBuf = call.record.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut input: &[u8] = stdin;
    let mut no_terminal = || -> Option<Box<dyn BufRead>> { None };
    let io = Io {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdin: &mut input,
        terminal: Terminal::default(),
        open_terminal: &mut no_terminal,
        cwd,
        env: env.clone(),
    };
    let (status, outcome) = crate::cli::run_with_outcome(&words, io, services);
    Ok(Ran {
        shown: summary,
        status,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::super::catalog::find;
    use super::*;

    fn call<'a>(name: &str, inputs: &'a Map<String, Value>, mode: Mode) -> Call<'a> {
        Call {
            tool: find(name).unwrap(),
            inputs,
            record: Path::new("/athlete/athlete.ath.sqlite"),
            mode,
            hosted: false,
            confirmation: None,
            confirmed_list: None,
            agent: Some("codex".into()),
        }
    }

    fn inputs(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn a_read_gets_the_record_and_json_and_its_values_after_the_end_of_options() {
        let given = inputs(serde_json::json!({ "record_id": "-starts-with-a-hyphen", "history": true }));
        let words = words(&call("records_show", &given, Mode::Run)).unwrap();
        assert_eq!(
            words,
            [
                "records",
                "show",
                "--history",
                "--file",
                "/athlete/athlete.ath.sqlite",
                "--json",
                "--",
                "-starts-with-a-hyphen"
            ]
        );
    }

    #[test]
    fn a_save_runs_with_yes_and_its_preview_with_json() {
        let given = inputs(serde_json::json!({ "entry": "Fran 4:32", "answer": { "benchmark": "Fran" } }));
        let preview = words(&call("log", &given, Mode::Preview)).unwrap();
        assert!(preview.contains(&"--json".to_string()) && !preview.contains(&"--yes".to_string()));
        assert!(preview.windows(2).any(|pair| pair == ["--agent", "codex"]));
        assert!(preview.windows(2).any(|pair| pair == ["--answer", "benchmark=Fran"]));
        assert_eq!(preview.last().unwrap(), "Fran 4:32");
        let saved = words(&call("log", &given, Mode::Save)).unwrap();
        assert!(saved.contains(&"--yes".to_string()) && !saved.contains(&"--json".to_string()));
        assert!(words(&call("log", &given, Mode::Run)).is_err(), "a save needs its preview first");
    }

    /// The preview of `apply` asks for the record a save would write, and
    /// writes nothing: `--save` without `--yes`. Only the saving step adds
    /// `--yes`, and an app cannot ask for `save` itself.
    #[test]
    fn the_apply_preview_shows_the_record_it_would_save() {
        let given = inputs(serde_json::json!({ "calculation": "heart-rate-zones", "record": "0193" }));
        let preview = words(&call("apply", &given, Mode::Preview)).unwrap();
        assert!(preview.contains(&"--save".to_string()) && preview.contains(&"--json".to_string()), "{preview:?}");
        assert!(!preview.contains(&"--yes".to_string()), "{preview:?}");
        let saved = words(&call("apply", &given, Mode::Save)).unwrap();
        assert!(saved.contains(&"--save".to_string()) && saved.contains(&"--yes".to_string()), "{saved:?}");
        let asked = inputs(serde_json::json!({ "calculation": "heart-rate-zones", "record": "0193", "save": true }));
        assert!(words(&call("apply", &asked, Mode::Preview)).unwrap_err().contains("no input named save"));
    }

    /// A prediction saved through the connector names the AI app as its
    /// agent, as `log` and `correct` do (spec section 12.8).
    #[test]
    fn a_saved_prediction_names_the_app() {
        let given = inputs(serde_json::json!({ "benchmark": "fran" }));
        let saved = words(&call("predict", &given, Mode::Save)).unwrap();
        assert!(saved.windows(2).any(|pair| pair == ["--agent", "codex"]), "{saved:?}");
        let asked = inputs(serde_json::json!({ "benchmark": "fran", "agent": "someone-else" }));
        assert!(words(&call("predict", &asked, Mode::Save)).unwrap_err().contains("no input named agent"));
    }

    /// `ath pull --date` writes the day at once, even without `--yes`, so a
    /// tool call cannot give it: its preview would save before the athlete
    /// agreed. `from` and `to` on the same day read that day with a preview.
    #[test]
    fn pull_takes_no_date_because_that_path_writes_without_a_preview() {
        let given = inputs(serde_json::json!({ "provider": "garmin", "date": "2026-12-01" }));
        for mode in [Mode::Preview, Mode::Save] {
            assert!(words(&call("pull", &given, mode)).unwrap_err().contains("no input named date"));
        }
        let day = inputs(serde_json::json!({ "provider": "garmin", "from": "2026-12-01", "to": "2026-12-01" }));
        let preview = words(&call("pull", &day, Mode::Preview)).unwrap();
        assert!(preview.windows(2).any(|pair| pair == ["--from", "2026-12-01"]), "{preview:?}");
        assert!(!preview.contains(&"--yes".to_string()) && !preview.iter().any(|word| word == "--date"));
    }

    #[test]
    fn an_unknown_input_a_hosted_path_and_a_connector_input_are_refused() {
        let unknown = inputs(serde_json::json!({ "colour": "red" }));
        assert!(words(&call("stats", &unknown, Mode::Run)).unwrap_err().contains("no input named colour"));
        let file = inputs(serde_json::json!({ "file": "/elsewhere/other.ath.sqlite" }));
        assert!(words(&call("stats", &file, Mode::Run)).is_err(), "an agent cannot point a tool at another file");
        let path = inputs(serde_json::json!({ "path": "/Users/athlete/Downloads/export.zip" }));
        let mut hosted = call("import", &path, Mode::Preview);
        hosted.hosted = true;
        assert!(words(&hosted).unwrap_err().contains("hosted connector"));
    }

    /// A hosted chat app cannot send a file input, because the hosted tool list
    /// leaves it out. The refusal then tells the athlete to run the command on
    /// the computer, as it does when the input is sent (D384).
    #[test]
    fn a_hosted_command_that_needs_a_file_says_to_run_it_on_the_computer() {
        let none = Map::new();
        for (tool, input, mode) in [("import", "path", Mode::Preview), ("export", "directory", Mode::Run)] {
            let mut hosted = call(tool, &none, mode);
            hosted.hosted = true;
            assert_eq!(words(&hosted).unwrap_err(), hosted_path(input), "{tool}");
            let local = call(tool, &none, mode);
            assert_eq!(words(&local).unwrap_err(), format!("{input} is required"), "{tool}");
        }
    }

    #[test]
    fn a_typed_confirmation_goes_to_its_own_option() {
        let given = inputs(serde_json::json!({ "record_id": "0193", "revision": 2 }));
        let mut erase = call("erase", &given, Mode::Save);
        erase.confirmation = Some("0193".into());
        erase.confirmed_list = Some("code-of-the-list".into());
        let words = words(&erase).unwrap();
        assert!(words.windows(2).any(|pair| pair == ["--confirm-erasure", "0193"]));
        assert!(words.windows(2).any(|pair| pair == ["--expect-erasure", "code-of-the-list"]));
        assert!(words.windows(2).any(|pair| pair == ["--revision", "2"]));
        let given = inputs(serde_json::json!({ "from_revision": true }));
        let mut repair = call("repair", &given, Mode::Save);
        repair.confirmation = Some("database".into());
        repair.confirmed_list = Some("code-of-the-list".into());
        let words = super::words(&repair).unwrap();
        assert!(words.windows(2).any(|pair| pair == ["--confirm-revision-align", "database"]));
        assert!(words.windows(2).any(|pair| pair == ["--expect-revision-align", "code-of-the-list"]));
    }

    /// The typed ID holds only for the list the athlete confirmed, so a call
    /// with the ID and no list changes nothing, and an app cannot send the
    /// list itself (D403).
    #[test]
    fn a_typed_id_without_the_confirmed_list_is_refused() {
        let given = inputs(serde_json::json!({ "record_id": "0193", "revision": 2 }));
        let mut erase = call("erase", &given, Mode::Save);
        erase.confirmation = Some("0193".into());
        assert!(words(&erase).unwrap_err().contains("without the list the athlete confirmed"));
        let given = inputs(serde_json::json!({ "from_revision": true }));
        let mut repair = call("repair", &given, Mode::Save);
        repair.confirmation = Some("database".into());
        assert!(words(&repair).unwrap_err().contains("without the list the athlete confirmed"));
        let erase = serde_json::json!({ "record_id": "0193", "revision": 2, "expect_erasure": "a-code" });
        let repair = serde_json::json!({ "from_revision": true, "expect_revision_align": "a-code" });
        for (tool, input, sent) in [("erase", "expect_erasure", erase), ("repair", "expect_revision_align", repair)] {
            let sent = inputs(sent);
            for mode in [Mode::Preview, Mode::Save] {
                let refused = words(&call(tool, &sent, mode)).unwrap_err();
                assert!(refused.contains(&format!("no input named {input}")), "{tool}: {refused}");
            }
        }
    }

    #[test]
    fn the_shown_command_leaves_out_the_record_path() {
        let words: Vec<String> = ["stats", "--file", "/a b/athlete.ath.sqlite", "--json"].map(String::from).to_vec();
        assert_eq!(shown(&words), "ath stats --json");
        let words: Vec<String> =
            ["correct", "--data", "{\"description\":\"SECRET\"}", "--", "id"].map(String::from).to_vec();
        assert_eq!(shown(&words), "ath correct --data <data> -- id");
    }

    /// A link and a deletion through the connector name the app, as `log`
    /// and `correct` do (spec section 12.8), and an app cannot choose the
    /// name itself.
    #[test]
    fn a_link_and_a_deletion_name_the_app() {
        let link = inputs(serde_json::json!({ "result_id": "0193", "session_id": "0194", "revision": 1 }));
        let delete = inputs(serde_json::json!({ "record_id": "0193", "revision": 1 }));
        for (tool, given) in [("link", &link), ("delete", &delete)] {
            let saved = words(&call(tool, given, Mode::Save)).unwrap();
            assert!(saved.windows(2).any(|pair| pair == ["--agent", "codex"]), "{tool}: {saved:?}");
            let mut asked = given.clone();
            asked.insert("agent".into(), Value::String("someone-else".into()));
            assert!(words(&call(tool, &asked, Mode::Save)).unwrap_err().contains("no input named agent"), "{tool}");
        }
    }

    /// The record's path on this computer, with a space and a quote in it.
    fn spaced_record() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from("C:\\Users\\athlete\\the athlete's records\\athlete.ath.sqlite")
        } else {
            PathBuf::from("/Users/athlete/the athlete's records/athlete.ath.sqlite")
        }
    }

    /// The command an app without forms gives the athlete parses as the
    /// command it names, with `--file` read as an option and the record ID as
    /// the argument, for `erase`, `migrate`, and `repair`. It holds nothing
    /// the connector adds for itself.
    #[test]
    fn the_terminal_command_parses_as_the_command_it_names() {
        use crate::cli::parse::{parse, Parsed};
        let record = spaced_record();
        let cases = [
            ("erase", serde_json::json!({ "record_id": "01890f3e-e7d3-7cc0-88c8-000000000018", "revision": 2 })),
            ("migrate", serde_json::json!({})),
            ("repair", serde_json::json!({ "from_revision": true })),
        ];
        for (tool, given) in cases {
            let given = inputs(given);
            let words = terminal_words(find(tool).unwrap(), &given, Some(&record), false).unwrap();
            for added in ["--json", "--yes", "--agent", "--"] {
                assert!(!words.iter().any(|word| word == added), "{tool}: {words:?}");
            }
            let Parsed::Run(args) = parse(&words) else { panic!("{tool}: {words:?} did not parse") };
            assert_eq!(args.value("file"), Some(record.display().to_string().as_str()), "{tool}");
            if tool == "erase" {
                assert_eq!(args.argument("record-id"), Some("01890f3e-e7d3-7cc0-88c8-000000000018"));
                assert_eq!(args.positive_integer("revision").map(|revision| revision.get()), Some(2));
            }
            if tool == "repair" {
                assert!(args.flag("from_revision"), "{words:?}");
            }
            // Without a record on this computer, it names none.
            let words = terminal_words(find(tool).unwrap(), &given, None, true).unwrap();
            assert!(!words.iter().any(|word| word == "--file"), "{tool}: {words:?}");
        }
        // An argument that starts with `-` still comes after `--`.
        let given = inputs(serde_json::json!({ "record_id": "-starts-with-a-hyphen", "revision": 2 }));
        let words = terminal_words(find("erase").unwrap(), &given, Some(&record), false).unwrap();
        assert_eq!(&words[words.len() - 2..], ["--", "-starts-with-a-hyphen"], "{words:?}");
        let printed = terminal(find("erase").unwrap(), &given, Some(&record), false).unwrap();
        assert!(printed.starts_with("ath erase --revision 2 --file '"), "{printed}");
    }

    /// One quoting rule for every word: plain words as they are, the rest in
    /// single quotes, with a quote inside written as the athlete's shell
    /// reads it.
    #[test]
    fn a_word_is_quoted_as_the_athletes_shell_reads_it() {
        for plain in ["erase", "--revision", "2", "01890f3e-e7d3-7cc0-88c8-000000000018", "/a/b.ath.sqlite", "a=b"] {
            assert_eq!(quoted(plain), plain);
        }
        assert_eq!(quoted(""), "''");
        assert_eq!(quoted("sore quads 4/5"), "'sore quads 4/5'");
        assert_eq!(quoted("didn't sleep"), quoted_for("didn't sleep", cfg!(windows)));
        let words: Vec<String> = ["log", "--", "didn't sleep"].map(String::from).to_vec();
        assert_eq!(shown(&words), format!("ath log -- {}", quoted("didn't sleep")));
    }

    /// PowerShell on Windows: a backslash stays as it is, and in single quotes
    /// each of its four single quote characters is doubled. It reads the
    /// typographic quotes as single quotes too, so a folder named with one
    /// would end the quoted word.
    #[test]
    fn a_word_is_quoted_as_powershell_reads_it() {
        assert_eq!(quoted_for("didn't sleep", true), "'didn''t sleep'");
        assert_eq!(quoted_for("C:\\Users\\athlete\\x.ath.sqlite", true), "C:\\Users\\athlete\\x.ath.sqlite");
        assert_eq!(quoted_for("C:\\my records\\x.ath.sqlite", true), "'C:\\my records\\x.ath.sqlite'");
        assert_eq!(quoted_for("$HOME `x`", true), "'$HOME `x`'");
        assert_eq!(quoted_for("Coach\u{2019}s records", true), "'Coach\u{2019}\u{2019}s records'");
        assert_eq!(
            quoted_for("\u{2018}a\u{201A}b\u{201B}", true),
            "'\u{2018}\u{2018}a\u{201A}\u{201A}b\u{201B}\u{201B}'"
        );
    }

    /// The shell on macOS and Linux: a backslash is quoted, a quote inside
    /// single quotes is written `'\''`, and a typographic quote is an ordinary
    /// character.
    #[test]
    fn a_word_is_quoted_as_the_shell_on_macos_and_linux_reads_it() {
        assert_eq!(quoted_for("didn't sleep", false), "'didn'\\''t sleep'");
        assert_eq!(quoted_for("a\\b", false), "'a\\b'");
        assert_eq!(quoted_for("$HOME", false), "'$HOME'");
        assert_eq!(quoted_for("Coach\u{2019}s records", false), "'Coach\u{2019}s records'");
    }

    #[test]
    fn a_file_input_must_be_a_full_path() {
        let tool = find("log").unwrap();
        let record = Path::new("/athlete/athlete.ath.sqlite");
        let short = serde_json::json!({ "entry": "sore quads 4/5", "attachment": ["photo.jpg"] });
        let inputs = short.as_object().unwrap();
        let call = Call {
            tool,
            inputs,
            record,
            mode: Mode::Preview,
            hosted: false,
            confirmation: None,
            confirmed_list: None,
            agent: None,
        };
        assert!(words(&call).unwrap_err().contains("attachment must be a full path"));
        let full = serde_json::json!({ "entry": "sore quads 4/5", "attachment": [if cfg!(windows) { "C:\\photos\\photo.jpg" } else { "/photos/photo.jpg" }] });
        let inputs = full.as_object().unwrap();
        let call = Call {
            tool,
            inputs,
            record,
            mode: Mode::Preview,
            hosted: false,
            confirmation: None,
            confirmed_list: None,
            agent: None,
        };
        assert!(words(&call).is_ok());
    }
}
