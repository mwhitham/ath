//! The MCP tools: one for each command in the command table (D377).
//!
//! The command table in `src/cli/spec.rs` says what each command takes. This
//! file adds what an AI app needs on top: a short title, whether a command only
//! reads or saves something, the safety hints, and what kind of value each input
//! holds. A test fails when a command has no entry here, or an entry names no
//! command, so the two cannot drift apart.

use crate::cli::spec::{self, CommandSpec, DefaultValue, OptionKind, ValueParser};
use crate::json::{Map, Value};

use super::views::View;

/// How a command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It only reads. It runs with `--json` and returns its JSON.
    Read,
    /// It saves something. With `--json` it shows a preview and never writes
    /// (rule S18). With `--yes` it saves and reports what it saved.
    Save,
    /// It changes something without a preview, such as a file, a setting, or a
    /// sign-in, and prints its result with `--json`.
    Direct,
}

/// The ID a person types to confirm a change that cannot be undone (D378).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// `erase`: the record ID, given to `--confirm-erasure`.
    RecordId,
    /// `migrate`: the database ID, given to `--confirm-migration`.
    Migration,
    /// `repair --from-revision`: the database ID, given to
    /// `--confirm-revision-align`.
    RevisionAlign,
}

/// A step only the person can take, never the chat (D378).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Person {
    /// A key or a provider app's secret, typed on a page.
    Secret,
    /// A sign-in in the browser.
    SignIn,
}

/// One tool.
#[derive(Debug, Clone, Copy)]
pub struct ToolSpec {
    /// The command's path below the root. Empty for `ath --update`.
    pub path: &'static [&'static str],
    /// A short, plain-English title.
    pub title: &'static str,
    pub kind: Kind,
    /// The change deletes or overwrites something.
    pub destructive: bool,
    /// The command reaches a provider, a model, a host, or a package registry.
    pub open_world: bool,
    /// Only full access lists it (spec section 13.1).
    pub owner: bool,
    /// The command takes `--json`.
    pub json: bool,
    pub typed: Option<Typed>,
    pub person: Option<Person>,
    /// The result can be long, so Claude Code is asked to keep more of it.
    pub large: bool,
    /// The view an AI app that shows MCP Apps draws beside the result (spec
    /// section 12.9).
    pub view: Option<View>,
}

const fn tool(path: &'static [&'static str], title: &'static str, kind: Kind) -> ToolSpec {
    ToolSpec {
        path,
        title,
        kind,
        destructive: false,
        open_world: false,
        owner: false,
        json: true,
        typed: None,
        person: None,
        large: false,
        view: None,
    }
}

const fn read(path: &'static [&'static str], title: &'static str) -> ToolSpec {
    tool(path, title, Kind::Read)
}

const fn save(path: &'static [&'static str], title: &'static str) -> ToolSpec {
    tool(path, title, Kind::Save)
}

const fn direct(path: &'static [&'static str], title: &'static str) -> ToolSpec {
    tool(path, title, Kind::Direct)
}

impl ToolSpec {
    const fn owner(self) -> Self {
        ToolSpec { owner: true, ..self }
    }

    const fn destructive(self) -> Self {
        ToolSpec { destructive: true, ..self }
    }

    const fn open_world(self) -> Self {
        ToolSpec { open_world: true, ..self }
    }

    const fn no_json(self) -> Self {
        ToolSpec { json: false, ..self }
    }

    const fn typed(self, typed: Typed) -> Self {
        ToolSpec { typed: Some(typed), ..self }
    }

    const fn person(self, person: Person) -> Self {
        ToolSpec { person: Some(person), ..self }
    }

    const fn large(self) -> Self {
        ToolSpec { large: true, ..self }
    }

    const fn view(self, view: View) -> Self {
        ToolSpec { view: Some(view), ..self }
    }

    /// The command in the command table.
    pub fn command(&self) -> &'static CommandSpec {
        spec::find(self.path).expect("every tool names a command in the table")
    }

    /// The tool's name: the path joined by underscores, with hyphens turned
    /// into underscores. `ath --update` is `update`.
    pub fn name(&self) -> String {
        if self.path.is_empty() {
            return "update".to_string();
        }
        self.path.join("_").replace('-', "_")
    }

    /// True when the tool changes nothing.
    pub fn read_only(&self) -> bool {
        self.kind == Kind::Read
    }
}

/// Every tool, in the order of the command table's help.
pub const TOOLS: &[ToolSpec] = &[
    direct(&[], "Update Athletic Standard").owner().open_world().no_json(),
    direct(&["init"], "Create a record").owner(),
    read(&["skill"], "Check the agent skills").owner(),
    direct(&["skill", "install"], "Install the agent skills").owner(),
    read(&["key"], "See which keys are saved").owner(),
    direct(&["key", "set"], "Save an API key").owner().no_json().person(Person::Secret),
    direct(&["key", "clear"], "Delete a saved API key").owner().destructive().no_json(),
    direct(&["models"], "List or choose AI models").owner().open_world(),
    save(&["import"], "Import an export file").owner(),
    direct(&["connect", "garmin"], "Connect Garmin").owner().open_world().person(Person::Secret),
    direct(&["connect", "polar"], "Connect Polar").owner().open_world().person(Person::SignIn),
    direct(&["connect", "whoop"], "Connect WHOOP").owner().open_world().person(Person::SignIn),
    direct(&["connect", "withings"], "Connect Withings").owner().open_world().person(Person::SignIn),
    direct(&["connect", "ultrahuman"], "Connect Ultrahuman").owner().open_world().person(Person::SignIn),
    direct(&["connect", "google"], "Connect Google Health").owner().open_world().person(Person::SignIn),
    read(&["connect", "list"], "List provider connections").owner(),
    read(&["connect", "status"], "Check provider connections").owner(),
    direct(&["disconnect"], "Disconnect a provider").owner().destructive().open_world(),
    save(&["pull"], "Pull data from a provider").owner().open_world(),
    save(&["sync", "on"], "Schedule pulls from a provider").owner(),
    direct(&["sync", "off"], "Stop scheduled pulls").owner().destructive(),
    read(&["sync", "status"], "Show scheduled pulls").owner(),
    save(&["log"], "Log a workout or report"),
    save(&["link"], "Link a result to a workout"),
    read(&["stats"], "Summarize the record"),
    read(&["series"], "Read a measurement series").large().view(View::Readings),
    read(&["recordings"], "Read device recordings").large().view(View::Readings),
    read(&["records", "list"], "List records").large().view(View::Workouts),
    read(&["records", "show"], "Show a record"),
    read(&["lookup"], "Look up a reference"),
    read(&["check"], "Check the record").owner(),
    save(&["apply"], "Run a calculation skill").owner(),
    read(&["calculate"], "Calculate over a time range"),
    save(&["predict"], "Predict a benchmark score").owner().open_world(),
    save(&["grade"], "Grade a prediction").owner(),
    direct(&["backtest"], "Test predictions on past results").owner().open_world(),
    read(&["share"], "Show what is shared").owner(),
    save(&["correct"], "Correct a record"),
    save(&["delete"], "Delete a record").destructive(),
    save(&["erase"], "Erase a record permanently").owner().destructive().typed(Typed::RecordId),
    read(&["conflicts", "show"], "Show import conflicts").owner(),
    direct(&["conflicts", "resolve"], "Resolve an import conflict").owner(),
    direct(&["export"], "Export a backup package").owner(),
    direct(&["host", "connect"], "Connect to a host").owner().open_world().person(Person::SignIn),
    direct(&["host", "sign-in"], "Sign in to the host again").owner().open_world().no_json().person(Person::SignIn),
    direct(&["host", "sync"], "Sync with the host").owner().open_world(),
    read(&["host", "status"], "Check the host connection").owner(),
    direct(&["host", "resolve"], "Resolve a host conflict").owner(),
    direct(&["host", "disconnect"], "Disconnect from the host").owner().destructive(),
    direct(&["host", "test-kit"], "Test a host").owner().open_world().person(Person::SignIn),
    save(&["migrate"], "Update an older record").owner().destructive().typed(Typed::Migration),
    save(&["repair"], "Repair a record's copies").owner().destructive().typed(Typed::RevisionAlign),
];

/// The tool with this name.
pub fn find(name: &str) -> Option<&'static ToolSpec> {
    TOOLS.iter().find(|tool| tool.name() == name)
}

/// What one input holds.
#[derive(Clone, Copy)]
pub enum Input {
    /// The connector supplies it; no tool offers it.
    Hidden,
    /// Any text.
    Text,
    /// One of a list of values.
    Choice(fn() -> Vec<&'static str>),
    /// A file or folder on this computer. A hosted connector never offers it
    /// (D384).
    Path,
    /// A JSON value, sent to the command as text.
    Json,
    /// `name=value` pairs, given as an object.
    Pairs,
    /// A calendar day, such as `2026-12-01`.
    Day,
    /// A time, such as `2026-12-01T07:00:00Z` or a day.
    Time,
}

fn providers() -> Vec<&'static str> {
    athleticstandard_connect::providers::ProviderId::ALL.iter().map(|provider| provider.as_str()).collect()
}

fn record_types() -> Vec<&'static str> {
    crate::model::RecordType::NAMES.to_vec()
}

fn series_quantities() -> Vec<&'static str> {
    crate::model::SeriesQuantity::NAMES.to_vec()
}

fn recording_quantities() -> Vec<&'static str> {
    crate::model::RecordingQuantity::NAMES.to_vec()
}

fn erasure_reasons() -> Vec<&'static str> {
    crate::model::ErasureReasonCode::NAMES.to_vec()
}

fn period_types() -> Vec<&'static str> {
    crate::model::ProviderReportingPeriodType::NAMES.to_vec()
}

fn operations() -> Vec<&'static str> {
    athleticstandard_core::calculate::range::Operation::ALL.iter().map(|operation| operation.as_str()).collect()
}

fn record_kinds() -> Vec<&'static str> {
    athleticstandard_core::calculate::range::RecordKind::ALL.iter().map(|kind| kind.as_str()).collect()
}

fn groups() -> Vec<&'static str> {
    athleticstandard_core::calculate::range::Group::ALL.iter().map(|group| group.as_str()).collect()
}

fn gateways() -> Vec<&'static str> {
    crate::runtime::keyring::Gateway::ALL.iter().map(|gateway| gateway.as_str()).collect()
}

fn key_names() -> Vec<&'static str> {
    let mut names = gateways();
    names.push("garmin");
    names
}

fn sexes() -> Vec<&'static str> {
    vec!["male", "female"]
}

fn units() -> Vec<&'static str> {
    vec!["metric", "imperial"]
}

fn conflict_choices() -> Vec<&'static str> {
    vec!["local", "imported", "corrected"]
}

fn host_choices() -> Vec<&'static str> {
    vec!["host", "mine"]
}

/// What the input `id` of the command at `path` holds. `id` is an option's id,
/// or an argument's name in snake case.
pub fn input(path: &[&str], id: &str) -> Input {
    match (path, id) {
        // The connector supplies these (spec section 12.2).
        (_, "file" | "json" | "yes" | "dry_run" | "version" | "update") => Input::Hidden,
        (_, "confirm_erasure" | "confirm_migration" | "confirm_revision_align") => Input::Hidden,
        // The AI app is named at install, and a model must not choose where a
        // provider key is sent.
        (["log"] | ["correct"], "agent") => Input::Hidden,
        (["pull"], "base_url") => Input::Hidden,
        (["init"], "sex") => Input::Choice(sexes),
        (["init"], "units") => Input::Choice(units),
        (["key", "set"], "gateway") => Input::Choice(key_names),
        (["key", "clear"], "gateway") | (["models"], "gateway") => Input::Choice(gateways),
        (["predict"] | ["backtest"], "gateway") => Input::Choice(gateways),
        (["disconnect"] | ["pull"] | ["sync", _], "provider") => Input::Choice(providers),
        (["records", "list"], "type") => Input::Choice(record_types),
        (["series"], "quantity") => Input::Choice(series_quantities),
        (["recordings"], "quantity") => Input::Choice(recording_quantities),
        (["calculate"], "operation") => Input::Choice(operations),
        (["calculate"], "record_kind") => Input::Choice(record_kinds),
        (["calculate"], "group") => Input::Choice(groups),
        (["calculate"], "period_type") => Input::Choice(period_types),
        (["calculate"], "quantity" | "other_quantity") => Input::Text,
        (["erase"], "reason") => Input::Choice(erasure_reasons),
        (["conflicts", "resolve"], "choice") => Input::Choice(conflict_choices),
        (["host", "resolve"], "keep") => Input::Choice(host_choices),
        (["import"], "path") | (["export"], "directory") | (["export"], "share") => Input::Path,
        (["log"] | ["correct"], "attachment") => Input::Path,
        (["host", "connect"], "to") => Input::Path,
        (["correct"] | ["conflicts", "resolve"], "data") => Input::Json,
        (["log"], "answer" | "assume") | (["apply"], "set") => Input::Pairs,
        (["pull"], "from" | "to" | "date") => Input::Day,
        (["series"] | ["recordings"] | ["calculate"], "from" | "to") => Input::Time,
        (["log"], "at") | (["predict"], "as_of") | (["export"], "exported_at") => Input::Time,
        _ => Input::Text,
    }
}

/// An argument's input id: its name in snake case.
pub fn argument_id(name: &str) -> String {
    name.replace('-', "_")
}

/// The tool's input schema. A hosted connector leaves out paths on the
/// athlete's computer (D384).
pub fn input_schema(tool: &ToolSpec, hosted: bool) -> Value {
    let command = tool.command();
    let mut properties = Map::new();
    let mut required = Vec::new();
    if !tool.path.is_empty() {
        for argument in command.arguments {
            let id = argument_id(argument.name);
            let kind = input(tool.path, &id);
            if offered(kind, hosted) {
                let item = value_schema(kind, argument.description, false);
                let schema = if argument.variadic && !matches!((tool.path, id.as_str()), (["log"], "entry")) {
                    list(item, &described(kind, argument.description))
                } else {
                    item
                };
                properties.insert(id.clone(), schema);
                if argument.required {
                    required.push(Value::String(id));
                }
            }
        }
        for option in command.options {
            if option.kind == OptionKind::Version {
                continue;
            }
            let kind = input(tool.path, option.id);
            if !offered(kind, hosted) {
                continue;
            }
            let mut schema = if !option.takes_value() {
                let mut flag = Map::new();
                flag.insert("type".into(), "boolean".into());
                flag.insert("description".into(), option.description.into());
                flag.insert("default".into(), Value::Bool(option.negated()));
                Value::Object(flag)
            } else {
                let item = if option.parser == ValueParser::PositiveInteger {
                    integer_schema(option.description)
                } else {
                    value_schema(kind, option.description, true)
                };
                if option.repeatable && !matches!(kind, Input::Pairs) {
                    list(item, &described(kind, option.description))
                } else {
                    item
                }
            };
            match option.default {
                DefaultValue::Text(text) if !option.repeatable => {
                    schema["default"] = Value::String(text.to_string());
                }
                DefaultValue::Integer(number) if !option.repeatable => {
                    schema["default"] = Value::from(number);
                }
                _ => {}
            }
            properties.insert(option.id.to_string(), schema);
            if option.mandatory {
                required.push(Value::String(option.id.to_string()));
            }
        }
    }
    if hosted && super::files::attaches(tool) {
        properties.insert(super::files::PHOTOS.into(), super::files::photos_schema());
    }
    let mut schema = Map::new();
    schema.insert("type".into(), "object".into());
    schema.insert("properties".into(), Value::Object(properties));
    if !required.is_empty() {
        schema.insert("required".into(), Value::Array(required));
    }
    schema.insert("additionalProperties".into(), Value::Bool(false));
    Value::Object(schema)
}

fn offered(kind: Input, hosted: bool) -> bool {
    match kind {
        Input::Hidden => false,
        Input::Path => !hosted,
        _ => true,
    }
}

fn list(item: Value, description: &str) -> Value {
    let mut schema = Map::new();
    schema.insert("type".into(), "array".into());
    let mut item = item;
    if let Some(object) = item.as_object_mut() {
        object.remove("description");
    }
    schema.insert("items".into(), item);
    schema.insert("description".into(), description.into());
    Value::Object(schema)
}

fn integer_schema(description: &str) -> Value {
    let mut schema = Map::new();
    schema.insert("type".into(), "integer".into());
    schema.insert("minimum".into(), Value::from(1));
    schema.insert("description".into(), description.into());
    Value::Object(schema)
}

fn value_schema(kind: Input, description: &str, _option: bool) -> Value {
    let mut schema = Map::new();
    match kind {
        Input::Choice(values) => {
            schema.insert("type".into(), "string".into());
            schema.insert("enum".into(), Value::Array(values().into_iter().map(Value::from).collect()));
        }
        Input::Json => {
            schema.insert("type".into(), "object".into());
        }
        Input::Pairs => {
            schema.insert("type".into(), "object".into());
            let mut text = Map::new();
            text.insert("type".into(), "string".into());
            schema.insert("additionalProperties".into(), Value::Object(text));
        }
        Input::Day => {
            schema.insert("type".into(), "string".into());
            schema.insert("format".into(), "date".into());
        }
        Input::Hidden | Input::Text | Input::Path | Input::Time => {
            schema.insert("type".into(), "string".into());
        }
    }
    schema.insert("description".into(), described(kind, description).into());
    Value::Object(schema)
}

/// An input's description. A path must be a full path, because the connector
/// runs beside the record, not in the folder the app works in.
fn described(kind: Input, description: &str) -> String {
    if matches!(kind, Input::Path) {
        format!("{description}; a full path on the athlete's computer")
    } else {
        description.to_string()
    }
}

/// The tool's description: the command's description from the table, which is
/// written in plain English (D368), and what the tool returns.
pub fn description(tool: &ToolSpec) -> String {
    let command = tool.command();
    let what = if tool.path.is_empty() {
        "update ath to the newest version, with the tool it was installed with, then update the agent skills"
    } else {
        command.description
    };
    let mut text = capitalize(what);
    if !text.ends_with('.') {
        text.push('.');
    }
    let returns = match (tool.kind, tool.typed) {
        (Kind::Read, _) => " Returns the command's full result as JSON.",
        (Kind::Save, Some(_)) => {
            " This cannot be undone. Call preview first and show the athlete the result. The athlete then types an ID in a form to confirm. Returns what changed."
        }
        (Kind::Save, None) => {
            " Call the preview tool first with the same inputs, and show the athlete what will be saved. Then call this tool to save it. Returns what was saved."
        }
        (Kind::Direct, _) => " Returns the command's result.",
    };
    text.push_str(returns);
    if tool.large {
        text.push_str(" This can return many items; use limit to ask for fewer at a time.");
    }
    match tool.person {
        Some(Person::Secret) => text.push_str(
            " The app is asked to open a page on the athlete's computer, where the athlete types the secret; it never passes through the chat.",
        ),
        Some(Person::SignIn) => text.push_str(
            " The app is asked to open the sign-in page for the athlete. A secret the sign-in needs, such as the provider app's client secret, is typed on a page on the athlete's computer, never in the chat.",
        ),
        None => {}
    }
    text
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_one_tool_and_every_tool_one_command() {
        let mut commands: Vec<Vec<&str>> = vec![Vec::new()];
        for (path, command) in spec::all_commands() {
            if command.action && path.first() != Some(&"mcp") {
                commands.push(path);
            }
        }
        let tools: Vec<Vec<&str>> = TOOLS.iter().map(|tool| tool.path.to_vec()).collect();
        for path in &commands {
            assert!(tools.contains(path), "the command `ath {}` has no MCP tool", path.join(" "));
        }
        for path in &tools {
            assert!(commands.contains(path), "the tool for `ath {}` names no command", path.join(" "));
        }
        let mut names: Vec<String> = TOOLS.iter().map(ToolSpec::name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), TOOLS.len(), "tool names are unique");
    }

    #[test]
    fn names_and_titles_suit_every_app() {
        for tool in TOOLS {
            let name = tool.name();
            assert!(name.len() <= 55, "{name}");
            assert!(name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'), "{name}");
            assert!(!tool.title.is_empty() && tool.title.len() <= 40, "{}", tool.title);
        }
    }

    #[test]
    fn every_input_the_table_names_has_a_kind_and_the_connector_keeps_the_record() {
        for tool in TOOLS {
            let schema = input_schema(tool, false);
            let properties = schema["properties"].as_object().unwrap();
            assert!(!properties.contains_key("file"), "{}", tool.name());
            assert!(!properties.contains_key("yes"), "{}", tool.name());
            assert!(!properties.contains_key("json"), "{}", tool.name());
            for (path, kind) in [(["import"].as_slice(), "path"), (["log"].as_slice(), "attachment")] {
                if tool.path == path {
                    assert!(properties.contains_key(kind));
                    assert!(!input_schema(tool, true)["properties"].as_object().unwrap().contains_key(kind));
                }
            }
        }
    }

    #[test]
    fn typed_confirmations_match_the_commands_that_ask_for_one() {
        for tool in TOOLS {
            let option = match tool.typed {
                Some(Typed::RecordId) => Some("confirm_erasure"),
                Some(Typed::Migration) => Some("confirm_migration"),
                Some(Typed::RevisionAlign) => Some("confirm_revision_align"),
                None => None,
            };
            let has =
                tool.command().options.iter().find(|option| option.id.starts_with("confirm_")).map(|option| option.id);
            assert_eq!(option, has, "{}", tool.name());
        }
    }
}
