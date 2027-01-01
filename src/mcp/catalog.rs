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
    read(&["share"], "Name the newest backtest report").owner(),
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
    save(&["repair"], "Repair the record").owner().destructive().typed(Typed::RevisionAlign),
];

/// The commands a host runs on the copy of a record it keeps (spec section
/// 15.3, D380). `erase` runs through the host's own erasure, for an app with
/// full access and the ID the athlete typed in the form (D427).
/// A host refuses every other tool on a copy. Most need the athlete's
/// computer, and the refusal names the command to run there. `migrate` and
/// `repair` do not, and their refusals name the route that works for a copy
/// (D424).
pub const ON_HOST_COPY: &[&[&str]] = &[
    &["records", "list"],
    &["records", "show"],
    &["lookup"],
    &["stats"],
    &["series"],
    &["recordings"],
    &["calculate"],
    &["check"],
    &["log"],
    &["grade"],
    &["correct"],
    &["delete"],
    &["erase"],
    &["link"],
];

/// True when a host runs the tool on the copy of a record it keeps.
pub fn runs_on_host_copy(tool: &ToolSpec) -> bool {
    ON_HOST_COPY.contains(&tool.path)
}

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
        // The code of the list the athlete confirmed in the form, which the
        // connector passes with the typed ID (D403).
        (["erase"], "expect_erasure") | (["repair"], "expect_revision_align") => Input::Hidden,
        // The AI app is named at install, and a model must not choose where a
        // provider key is sent.
        (["log"] | ["correct"] | ["predict"] | ["delete"] | ["link"], "agent") => Input::Hidden,
        // `--date` reads one Garmin day the 2.1.0 way and writes it at once,
        // even in a preview, so a tool call never takes it. `from` and `to`
        // set to the same day read that day, with a preview.
        (["pull"], "base_url" | "date") => Input::Hidden,
        // `apply` saves through the saving step, which adds `--save` itself.
        (["apply"], "save") => Input::Hidden,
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
        (["pull"], "from" | "to") => Input::Day,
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
                let many = argument.variadic && !matches!((tool.path, id.as_str()), (["log"], "entry"));
                let text = input_description(tool, &id, kind, argument.description, many);
                let item = value_schema(kind, &text);
                let schema = if many { list(item, &text) } else { item };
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
            let many = option.repeatable && !matches!(kind, Input::Pairs);
            let text = input_description(tool, option.id, kind, option.description, many);
            let mut schema = if !option.takes_value() {
                let mut flag = Map::new();
                flag.insert("type".into(), "boolean".into());
                flag.insert("description".into(), text.into());
                flag.insert("default".into(), Value::Bool(option.negated()));
                Value::Object(flag)
            } else {
                let item = if option.parser == ValueParser::PositiveInteger {
                    integer_schema(&text)
                } else {
                    value_schema(kind, &text)
                };
                if many {
                    list(item, &text)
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

fn value_schema(kind: Input, description: &str) -> Value {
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
    schema.insert("description".into(), description.into());
    Value::Object(schema)
}

/// What one input holds, in words for an AI app that calls the tool.
///
/// The command table's help is written for a terminal, so it names flags,
/// such as `--data`, and says how to type them. A tool takes inputs instead.
/// The tool's own wording comes first, from [`input_wording`]. Otherwise the
/// help is rewritten by [`for_a_tool`], and a list of the allowed values that
/// the schema's `enum` already gives is left out. A path must be a full path,
/// because the connector runs beside the record, not in the folder the app
/// works in.
fn input_description(tool: &ToolSpec, id: &str, kind: Input, help: &str, many: bool) -> String {
    let text = match input_wording(tool.path, id) {
        Some(text) => text.to_string(),
        None => {
            let help = match kind {
                Input::Choice(values) => without_value_list(help, &values()),
                _ => help.to_string(),
            };
            let help = if many { help.replace("give it once for each ", "one item for each ") } else { help };
            for_a_tool(tool, &help)
        }
    };
    match (kind, many) {
        (Input::Path, false) => format!("{text}; a full path on the athlete's computer"),
        (Input::Path, true) => format!("{text}; each a full path on the athlete's computer"),
        _ => text,
    }
}

/// An input's own wording for a tool, where the terminal help does not fit a
/// tool call. A negated flag, such as `--no-skill`, is an input that is true
/// unless the app says false, so its wording says what true does.
fn input_wording(path: &[&str], id: &str) -> Option<&'static str> {
    Some(match (path, id) {
        (["init"], "skill") => {
            "install the agent skills and mapping files into `.agents` in the record's folder, and the skills into each AI agent's folder there, such as `.claude`; false installs none"
        }
        (["log"], "entry") => "what to write: the athlete's own words, or one record or a list of records as JSON",
        (["log"], "answer") => {
            "answers to the follow-up questions the preview asks, each under the question's name"
        }
        (["log"], "assume") => {
            "the agent's guesses for questions it may answer, each under the question's name; allowed only when the athlete's `follow_up_questions` preference is `ask_none`, which means ask no questions"
        }
        (["log"] | ["correct"], "attachment") => "pictures or documents to attach: PNG, JPEG, WebP, or PDF files",
        (["apply"], "set") => {
            "settings for a threshold calculation, each a name and its value, such as `sport` with the value `cycling`"
        }
        (["backtest"], "model") => "the AI models to test; name more than one to compare them",
        (["backtest"], "all") => {
            "test every model that the `models` tool lists; the run starts at once without asking, and each model call is charged to the athlete's gateway key, so first tell the athlete how many models the `models` tool lists"
        }
        (["conflicts", "resolve"], "choice") => {
            "`local` keeps yours, `imported` takes the package's, and `corrected` uses the `data` input"
        }
        (["conflicts", "resolve"], "data") => {
            "all of the corrected record's data, as JSON; needed when `choice` is `corrected`"
        }
        (["calculate"], "period_type") => "the provider's own period; needed when `operation` is `provider-period-summary`",
        (["calculate"], "compare_source") => "the second source, when `operation` is `compare-sources` or `correlation`",
        (["calculate"], "other_quantity") => "the second quantity, when `operation` is `correlation`",
        (["calculate"], "session") => "the ID of the workout session, when `operation` is `workout-drift`",
        (["recordings"], "recording") => {
            "the ID of a device recording; the `records_list` tool lists them when `type` is `device_recording`"
        }
        _ => return None,
    })
}

/// A command's own wording for its tool, where the command's description
/// does not fit a tool call.
fn tool_wording(path: &[&str]) -> Option<&'static str> {
    Some(match path {
        [] => "update ath to the newest version, with the tool it was installed with, then update the agent skills",
        ["init"] => {
            "create the record the connector was set up to use, with well-known benchmark workouts such as Fran already defined"
        }
        ["key"] => {
            "show which AI gateway keys, for vercel or openrouter, are saved in your computer's password store or set in the environment. Keys are never stored in your record. For Garmin's Personal API key, the `connect_status` tool shows whether Garmin is connected"
        }
        ["connect", "withings"] => {
            "sign in to Withings with your own app's client ID and secret; the athlete then pastes the address the browser ends on into a page on their own computer"
        }
        ["predict"] => "predict your next result on a benchmark, a named workout such as Fran, with an AI model",
        ["host", "test-kit"] => {
            "check that a host lets you download your complete record at any time; the result is an error when it does not"
        }
        ["migrate"] => {
            "update a record made by an older ath to the layout this version uses; ath makes a checked backup before it changes anything"
        }
        // D417.
        ["records", "list"] => {
            "list the current records with their IDs in the order they were saved: the first saved first, or the most recently saved first when `newest` is true. The order is when each record was added, not when it happened, so after an import of older data the most recently saved workout may not be the latest one. When the athlete asks about workouts, give `type` as `workout_session`, because a list of every type can fill its limit with other records"
        }
        _ => return None,
    })
}

/// Help text in words that fit a tool call. A flag that is one of the tool's
/// inputs is named as that input: `with --raw` becomes "when `raw` is true",
/// and `--share` becomes `share`. A command that has a tool is named as that
/// tool: `ath records list` becomes "the `records_list` tool". A clause that
/// still names a flag is about the terminal, such as "then writes with
/// --yes", so it is left out.
fn for_a_tool(tool: &ToolSpec, help: &str) -> String {
    let inputs = input_schema_ids(tool);
    let clauses: Vec<String> =
        help.split("; ").map(|clause| tool_clause(clause, &inputs)).filter(|clause| !clause.contains("--")).collect();
    if clauses.is_empty() {
        tool_clause(help, &inputs)
    } else {
        clauses.join("; ")
    }
}

/// The ids of the inputs a tool offers on this computer, with whether each
/// is true or false.
fn input_schema_ids(tool: &ToolSpec) -> Vec<(String, bool)> {
    let command = tool.command();
    let mut ids: Vec<(String, bool)> = command
        .arguments
        .iter()
        .map(|argument| argument_id(argument.name))
        .filter(|id| offered(input(tool.path, id), false))
        .map(|id| (id, false))
        .collect();
    ids.extend(
        command
            .options
            .iter()
            .filter(|option| option.kind != OptionKind::Version && offered(input(tool.path, option.id), false))
            .map(|option| (option.id.to_string(), !option.takes_value())),
    );
    ids
}

fn tool_clause(clause: &str, inputs: &[(String, bool)]) -> String {
    let words: Vec<&str> = clause.split(' ').collect();
    let mut out: Vec<String> = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let word = words[index];
        let core = word.trim_end_matches(['.', ',', ':', ';', ')']);
        let rest = &word[core.len()..];
        if let Some(flag) = core.strip_prefix("--") {
            let id = flag.replace('-', "_");
            if let Some((_, boolean)) = inputs.iter().find(|(input, _)| *input == id) {
                if *boolean && out.last().is_some_and(|last| last == "with") {
                    out.pop();
                    out.push(format!("when `{id}` is true{rest}"));
                } else if out.is_empty() {
                    out.push(format!("the `{id}` input{rest}"));
                } else {
                    out.push(format!("`{id}`{rest}"));
                }
                index += 1;
                continue;
            }
        }
        if core == "ath" && rest.is_empty() {
            let mut longest = 0;
            for length in 1..words.len() - index {
                let path: Vec<&str> = words[index + 1..=index + length]
                    .iter()
                    .map(|word| word.trim_end_matches(['.', ',', ':', ';', ')']))
                    .collect();
                if spec::find(&path).is_none() || path.iter().any(|word| word.is_empty()) {
                    break;
                }
                longest = length;
                if words[index + length].len() != path[length - 1].len() {
                    break;
                }
            }
            if longest > 0 {
                let last = words[index + longest];
                let path: Vec<&str> = words[index + 1..=index + longest]
                    .iter()
                    .map(|word| word.trim_end_matches(['.', ',', ':', ';', ')']))
                    .collect();
                let rest = &last[path[longest - 1].len()..];
                match TOOLS.iter().find(|tool| tool.path == path.as_slice()) {
                    Some(named) => out.push(format!("the `{}` tool{rest}", named.name())),
                    None => out.push(format!("`ath {}`{rest}", path.join(" "))),
                }
                index += longest + 1;
                continue;
            }
        }
        out.push(word.to_string());
        index += 1;
    }
    out.join(" ")
}

/// The help without its own list of the allowed values, such as ": garmin,
/// polar, or whoop", when the list names every value. The schema's `enum`
/// gives the values, so the list would say them twice.
fn without_value_list(help: &str, values: &[&str]) -> String {
    let Some((start, end)) = value_list(help, values) else { return help.to_string() };
    let before = &help[..start];
    let after = &help[end..];
    for lead in [", one of: ", " one of: ", ": "] {
        if let Some(kept) = before.strip_suffix(lead) {
            return format!("{kept}{after}");
        }
    }
    if let Some(kept) = before.strip_suffix(", ") {
        if after.starts_with([',', ';']) || after.is_empty() {
            return format!("{kept}{after}");
        }
    }
    if before.is_empty() {
        if let Some(kept) = after.strip_prefix("; ") {
            return kept.to_string();
        }
    }
    help.to_string()
}

/// Where the help lists every one of the values, joined as a sentence joins
/// them: `a, b, or c`.
fn value_list(help: &str, values: &[&str]) -> Option<(usize, usize)> {
    let starts = |at: usize| at == 0 || help[..at].ends_with([' ', '(']);
    let value_at = |at: usize| -> Option<&str> {
        values
            .iter()
            .filter(|value| help[at..].starts_with(**value))
            .filter(|value| {
                !help[at + value.len()..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '\''))
            })
            .max_by_key(|value| value.len())
            .copied()
    };
    for start in (0..help.len()).filter(|at| help.is_char_boundary(*at) && starts(*at)) {
        let Some(first) = value_at(start) else { continue };
        let mut seen = vec![first];
        let mut end = start + first.len();
        loop {
            let next = [", or ", ", and ", ", ", " or ", " and "]
                .iter()
                .find_map(|joint| help[end..].strip_prefix(joint).map(|_| end + joint.len()))
                .and_then(|at| value_at(at).map(|value| (at, value)));
            match next {
                Some((at, value)) => {
                    seen.push(value);
                    end = at + value.len();
                }
                None => break,
            }
        }
        if values.iter().all(|value| seen.contains(value)) {
            return Some((start, end));
        }
    }
    None
}

/// The tool's description: the command's description from the table, which is
/// written in plain English (D368), in words that fit a tool call, then what
/// the athlete does, how to call the tool, and what it returns.
pub fn description(tool: &ToolSpec) -> String {
    let what = match tool_wording(tool.path) {
        Some(text) => text.to_string(),
        None => for_a_tool(tool, tool.command().description),
    };
    let mut text = capitalize(&what);
    if !text.ends_with('.') {
        text.push('.');
    }
    match tool.person {
        Some(Person::Secret) => text.push_str(
            " The AI app is asked to open a page on the athlete's computer, where the athlete types the secret. The secret never passes through the chat.",
        ),
        Some(Person::SignIn) => text.push_str(
            " The AI app is asked to open the sign-in page for the athlete. Any secret the sign-in needs, and any address the athlete must paste back, go on a page on the athlete's computer, never in the chat.",
        ),
        None => {}
    }
    let preview = " Call the preview tool first with the same inputs, and show the athlete";
    let steps = match (tool.kind, tool.typed, tool.destructive) {
        (Kind::Read, _, _) => " Returns the command's full result as JSON.".to_string(),
        (Kind::Direct, _, _) => " Returns the command's result.".to_string(),
        (Kind::Save, Some(Typed::RecordId), _) => format!(
            "{preview} everything that will be erased. Then call this tool. The athlete must type the record ID in a form to confirm. Returns what was erased."
        ),
        (Kind::Save, Some(Typed::Migration), _) => format!(
            "{preview} what will change. Then call this tool. The athlete must type the record's database ID, which the preview shows, in a form to confirm. Returns what changed."
        ),
        (Kind::Save, Some(Typed::RevisionAlign), _) => format!(
            "{preview} what will change. Then call this tool. With `from_revision`, the athlete must type the record's database ID, which the preview shows, in a form to confirm. Returns what changed."
        ),
        (Kind::Save, None, _) if tool.path == ["predict"] => " Call the preview tool first with the same inputs: it returns the evidence as JSON, needs no model or key, and saves nothing, so the AI app can predict from it. Then call this tool to have the AI model predict and save the prediction. Returns what was saved.".to_string(),
        (Kind::Save, None, true) => {
            format!("{preview} what will change. Then call this tool to make the change. Returns what changed.")
        }
        (Kind::Save, None, false) => {
            format!("{preview} what will be saved. Then call this tool to save it. Returns what was saved.")
        }
    };
    text.push_str(&steps);
    if tool.large {
        text.push_str(match tool.path {
            // D417.
            ["records", "list"] => {
                " The list stops after `limit` records. `more` in the result is true when more records exist past them. Before naming the latest workout, ask again with a larger `limit` while `more` is true, and compare the workouts' `start_at` times."
            }
            _ => " This can return many items; use `limit` to ask for fewer at a time.",
        });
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

    /// Every description in a schema, with where it is.
    fn descriptions(value: &Value, at: &str, out: &mut Vec<(String, String)>) {
        match value {
            Value::Object(map) => {
                for (key, item) in map {
                    match (key.as_str(), item) {
                        ("description", Value::String(text)) => out.push((at.to_string(), text.clone())),
                        _ => descriptions(item, &format!("{at}.{key}"), out),
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|item| descriptions(item, at, out)),
            _ => {}
        }
    }

    #[test]
    fn tools_and_inputs_are_described_for_a_tool_call_not_a_terminal() {
        for tool in TOOLS {
            let mut texts = vec![(tool.name(), description(tool))];
            for hosted in [false, true] {
                descriptions(&input_schema(tool, hosted), &tool.name(), &mut texts);
            }
            for (at, text) in texts {
                for terminal in ["--", "Ctrl-", "paste it", "give it once", "give it more than once", "at a terminal"] {
                    assert!(!text.contains(terminal), "{at}: \"{terminal}\" is terminal help: {text}");
                }
                for (path, command) in spec::all_commands() {
                    let words = format!("ath {}", path.join(" "));
                    let named = text.match_indices(&words).any(|(index, _)| {
                        !text[index + words.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '-')
                    });
                    let tool_of_it = TOOLS.iter().any(|tool| tool.path == path.as_slice());
                    assert!(!(named && tool_of_it && command.action), "{at} names `{words}`, not its tool: {text}");
                }
            }
        }
    }

    #[test]
    fn a_negated_flag_says_what_true_does() {
        for tool in TOOLS {
            for option in tool.command().options.iter().filter(|option| option.negated()) {
                if !offered(input(tool.path, option.id), false) {
                    continue;
                }
                assert!(
                    input_wording(tool.path, option.id).is_some(),
                    "{} {} needs its own wording",
                    tool.name(),
                    option.long()
                );
                let schema = input_schema(tool, false);
                let property = &schema["properties"][option.id];
                assert_eq!(property["default"], Value::Bool(true), "{}", tool.name());
                let text = property["description"].as_str().unwrap();
                assert!(!text.starts_with("do not"), "{}: {text}", tool.name());
            }
        }
        let init = input_schema(find("init").unwrap(), false);
        assert!(init["properties"]["skill"]["description"].as_str().unwrap().starts_with("install the agent skill"));
    }

    #[test]
    fn a_list_of_the_allowed_values_is_not_said_twice() {
        let providers = providers();
        assert_eq!(
            without_value_list(
                "the provider to stop: garmin, polar, whoop, withings, ultrahuman, or google",
                &providers
            ),
            "the provider to stop"
        );
        let gateways = ["vercel", "openrouter"];
        assert_eq!(
            without_value_list("the AI gateway to ask, vercel or openrouter, when you saved keys for both", &gateways),
            "the AI gateway to ask, when you saved keys for both"
        );
        assert_eq!(
            without_value_list("vercel or openrouter; without it, both are deleted", &gateways),
            "without it, both are deleted"
        );
        let keys = ["vercel", "openrouter", "garmin"];
        let both = "vercel or openrouter for an AI gateway key, or garmin for your Garmin Personal API key";
        assert_eq!(without_value_list(both, &keys), both, "a list without every value stays");
        let disconnect = input_schema(find("disconnect").unwrap(), false);
        assert_eq!(disconnect["properties"]["provider"]["description"], "the provider to disconnect");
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
