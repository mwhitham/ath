//! The MCP tools reference on the docs site (spec section 17): an overview, and
//! one page for each help group of the command table, generated from the tool
//! list in [`super::catalog`] by `ATH_WRITE_GENERATED=1 cargo test --test
//! generated`.
//!
//! Every value on these pages comes from the same code an AI app reads: the
//! tool's name, title, description, hints, and input schema, and which access
//! levels list it. So the pages cannot say something the tools do not do.

use crate::cli::pages::{code_text, listed_values};
use crate::cli::spec;
use crate::json::Value;
use crate::mdx::{self, Page};

use super::access;
use super::catalog::{self, Kind, Person, ToolSpec, TOOLS};
use super::settings::Access;
use super::views::View;

/// Where the pages go.
pub const PAGES_FOLDER: &str = "docs/developers/api/mcp";

/// The overview page's name.
pub const INDEX_NAME: &str = "index";

const SOURCES: &str = "`src/mcp/catalog.rs` and `src/cli/spec.rs`";

/// The help groups, in the order of the command table, with their tools.
fn groups() -> Vec<(&'static str, Vec<&'static ToolSpec>)> {
    let mut groups: Vec<(&'static str, Vec<&'static ToolSpec>)> = Vec::new();
    for tool in TOOLS {
        let group = group_of(tool);
        match groups.iter_mut().find(|(name, _)| *name == group) {
            Some((_, tools)) => tools.push(tool),
            None => groups.push((group, vec![tool])),
        }
    }
    groups
}

/// The help group of a tool's top-level command. `ath --update` is set-up work.
fn group_of(tool: &ToolSpec) -> &'static str {
    match tool.path.first() {
        Some(first) => {
            let command = spec::find(&[first]).expect("every tool names a command in the table");
            crate::cli::pages::group_name(command)
        }
        None => "Set up",
    }
}

/// A page name from a group name: `Look at your data` is `look-at-your-data`.
pub fn slug(group: &str) -> String {
    group.to_lowercase().replace(' ', "-")
}

/// Every page of the reference.
pub fn tool_pages() -> Vec<Page> {
    let groups = groups();
    let mut pages = vec![Page { path: format!("{PAGES_FOLDER}/{INDEX_NAME}.mdx"), text: overview(&groups) }];
    for (group, tools) in &groups {
        pages.push(Page { path: format!("{PAGES_FOLDER}/{}.mdx", slug(group)), text: group_page(group, tools) });
    }
    pages
}

/// The page address of a tool, from the docs root.
fn tool_link(tool: &ToolSpec) -> String {
    format!("/developers/api/mcp/{}#{}", slug(group_of(tool)), mdx::anchor(&tool.name()))
}

/// The command a tool runs, as `ath ...` text, and the address of its page.
fn command_link(tool: &ToolSpec) -> (String, String) {
    match tool.path {
        [] => ("ath --update".to_string(), "/cli/index".to_string()),
        [only] => (format!("ath {only}"), format!("/cli/{only}")),
        [first, ..] => {
            let words = format!("ath {}", tool.path.join(" "));
            let anchor = mdx::anchor(&words);
            (words, format!("/cli/{first}#{anchor}"))
        }
    }
}

/// The words each tool's section uses for its hints, and the MCP annotation
/// each one stands for.
const HINTS: &[(&str, &str, &str)] = &[
    ("read only", "`readOnlyHint` is true", "The tool changes nothing."),
    ("changes something", "`readOnlyHint` is false", "The tool adds, changes, or removes something."),
    (
        "safe to repeat",
        "`idempotentHint` is true",
        "Calling it again with the same inputs changes nothing more. Every read tool sets it.",
    ),
    (
        "deletes or overwrites",
        "`destructiveHint` is true",
        "The change can remove or replace something, so an app should ask the athlete first.",
    ),
    (
        "reaches other services",
        "`openWorldHint` is true",
        "The tool talks to a service beyond the record and this computer: a provider, an AI model, a host, or the package registry that updates `ath`.",
    ),
    (
        "stays inside the record and this computer",
        "`openWorldHint` is false",
        "The tool works only with the record and the files on the computer that runs it.",
    ),
];

fn overview(groups: &[(&'static str, Vec<&'static ToolSpec>)]) -> String {
    let mut lines: Vec<String> = mdx::frontmatter_with_sidebar(
        "MCP tools",
        "Overview",
        "The tools ath gives an AI app through MCP: one for each ath command, what each kind does, and which tools each access level lists.",
        &["MCP tools".to_string(), "ath mcp".to_string(), "MCP connector".to_string(), "tool reference".to_string()],
    )
    .lines()
    .map(String::from)
    .collect();
    lines.push(String::new());
    lines.push(mdx::generated_note(SOURCES, "those files"));
    lines.push(String::new());
    let names = |tools: Vec<&ToolSpec>| -> String {
        let names: Vec<String> = tools.iter().map(|tool| format!("`{}`", tool.name())).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        and_list(&names)
    };
    let chosen = |changes| Access::Choose { categories: Vec::new(), changes };
    let chosen_reads = names(TOOLS.iter().filter(|tool| access::allows(&chosen(false), tool)).collect());
    let chosen_saves = names(
        TOOLS
            .iter()
            .filter(|tool| access::allows(&chosen(true), tool) && !access::allows(&chosen(false), tool))
            .collect(),
    );
    let on_copy = names(TOOLS.iter().filter(|tool| catalog::runs_on_host_copy(tool)).collect());
    let mut text: Vec<String> = vec![
        "MCP, the Model Context Protocol, is the standard way AI apps call tools in other programs. An AI app that uses your record through [`ath mcp`](/cli/mcp), on your computer or through a hosted connector, gets one tool for each `ath` command. Each tool runs the command and returns its real result: the JSON the command prints with `--json`, or what it saved.".into(),
        String::new(),
        "## How tools are named".into(),
        String::new(),
        "A tool's name is the command's words joined by underscores, with hyphens as underscores: `ath records list` is `records_list`, and `ath host sign-in` is `host_sign_in`. `ath --update` is `update`.".into(),
        String::new(),
        "## Kinds of tool".into(),
        String::new(),
        "- **Read** tools change nothing. They run the command with `--json` and return its JSON.".into(),
        "- **Save** tools add or change records. The app first calls `preview` with the same inputs and shows the athlete what would be saved. Then it calls the tool, which saves and returns what it saved.".into(),
        "- **Direct** tools change something other than records, such as a file, a setting, a schedule, or a sign-in. They have no preview, and return the command's result.".into(),
        String::new(),
        "## Hints".into(),
        String::new(),
        "Each tool carries hints: the MCP tool annotations an app reads before it calls the tool, for example to decide whether to ask the athlete first. Each tool's section lists its hints in these words:".into(),
        String::new(),
    ];
    text.extend(
        HINTS
            .iter()
            .map(|(words, annotation, meaning)| format!("- **{}**: {annotation}. {meaning}", capitalized(words))),
    );
    text.extend([
        String::new(),
        "## The preview tool".into(),
        String::new(),
        "`preview` takes `tool`, the name of a save tool, and `inputs`, the inputs you would give that tool. It returns exactly what the tool would save, and any follow-up questions the `log` tool asks, and saves nothing. An app sees it whenever its access lets it save.".into(),
        String::new(),
        "## What each access level lists".into(),
        String::new(),
        "The athlete chooses each app's access with [`ath mcp access`](/cli/mcp#ath-mcp-access), or on a host's account page.".into(),
        String::new(),
        "- **Full access** lists every tool, and `preview`.".into(),
        "- **Read only** lists the read tools.".into(),
        format!("- **Chosen data** lists only the read tools that work on records: {chosen_reads}. Each result holds only the kinds of data the athlete shared. If the athlete also allows changes, it also lists `preview` and these save tools, for records of those kinds only: {chosen_saves}."),
        String::new(),
        "Each tool's section says which levels list it.".into(),
        String::new(),
        "## Steps only the athlete takes".into(),
        String::new(),
        "- A change that cannot be undone, through `erase`, `migrate`, or `repair` with `from_revision`, asks the athlete to type the record ID or the record's database ID in a form the app shows. An app that cannot show forms gets the terminal command instead. For a copy kept on a host, no terminal reaches the record, so such an app is told what works there instead.".into(),
        "- The form for `erase` says how many records and files go, and the form for `repair` says how many records it rebuilds. If that list changes before the change is saved, nothing changes. The app then calls the tool again, and the athlete sees a new form.".into(),
        "- A tool that needs a secret or a sign-in asks the app to open a link: a page on the athlete's computer where they type the secret, or the provider's own sign-in page. The secret never passes through the chat. An app that cannot open links gets the terminal command instead.".into(),
        String::new(),
        "## Through a hosted connector".into(),
        String::new(),
        "A hosted connector serves chat apps such as Claude or ChatGPT on the web. It offers the same tools, with three limits:".into(),
        String::new(),
        "1. Inputs that name a file or folder on the athlete's computer are left out. A tool that needs one is refused.".into(),
        "2. Tools that need a secret or a sign-in on the athlete's computer are refused, with the command to run there instead.".into(),
        "3. When the record is a copy kept on the host, not a linked computer, the host refuses every tool but these, with the command to run on the computer instead:".into(),
        String::new(),
        format!("   {on_copy}."),
        String::new(),
        "   It also runs `preview` for each save tool in that list.".into(),
        String::new(),
        "Each tool's section says when a hosted connector limits it.".into(),
        String::new(),
        "## Views".into(),
        String::new(),
        "Some AI apps can show a small page beside a tool's answer. MCP Apps is the standard for these pages, which it calls views. These tools name a view that `ath` holds:".into(),
        String::new(),
    ]);
    lines.extend(text);
    lines.extend(views_list());
    lines.extend(
        [
            "",
            "A view draws only the result the app hands it, so it never shows more than the result holds. All its code is in the page, and it loads nothing and sends nothing anywhere. Every tool still returns its whole result as text and JSON, because most apps show no views.",
            "",
            "## Tools by group",
        ]
        .iter()
        .map(|line| line.to_string()),
    );
    let rows: Vec<Vec<(String, String)>> = groups
        .iter()
        .map(|(_, tools)| {
            tools
                .iter()
                .map(|tool| {
                    (format!("[`{}`]({})", tool.name(), tool_link(tool)), mdx::escape_cell(&mdx::sentence(tool.title)))
                })
                .collect()
        })
        .collect();
    let table = rows.iter().all(|rows| mdx::fits_table(rows));
    for ((group, _), rows) in groups.iter().zip(&rows) {
        lines.push(String::new());
        lines.push(format!("### [{}](/developers/api/mcp/{})", group_title(group).1, slug(group)));
        lines.push(String::new());
        lines.extend(table_or_list("Tool", "What it does", rows, table));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// Rows of a name and its text as a two-column table, or as a list. A page
/// makes the choice once for all its tables, so they keep one layout.
fn table_or_list(name_heading: &str, text_heading: &str, rows: &[(String, String)], table: bool) -> Vec<String> {
    if table {
        let mut lines = vec![format!("| {name_heading} | {text_heading} |"), "| --- | --- |".to_string()];
        lines.extend(rows.iter().map(|(name, text)| format!("| {name} | {text} |")));
        lines
    } else {
        mdx::name_list(rows)
    }
}

/// A group's page title and its menu label. "Set up" alone could read as a
/// guide to setting up the connector, so it names what the tools set up.
fn group_title(group: &str) -> (String, String) {
    let words = match group {
        "Set up" => "Set up ath".to_string(),
        other => other.to_string(),
    };
    (format!("MCP tools to {}", words.to_lowercase()), words)
}

fn group_page(group: &str, tools: &[&'static ToolSpec]) -> String {
    let (title, label) = group_title(group);
    let description = format!(
        "The MCP tools to {}: what each one does, its inputs, its hints, and which access levels list it.",
        label.to_lowercase()
    );
    let mut keywords = vec!["MCP tools".to_string()];
    keywords.extend(tools.iter().map(|tool| tool.name()));
    let mut lines: Vec<String> =
        mdx::frontmatter_with_sidebar(&title, &label, &description, &keywords).lines().map(String::from).collect();
    lines.push(String::new());
    lines.push(mdx::generated_note(SOURCES, "those files"));
    lines.push(String::new());
    lines.push(format!(
        "These tools run the `ath` commands in the \"{group}\" group of [the command reference](/cli/index). [MCP tools](/developers/api/mcp/index) explains the kinds of tool, the hints, the preview, and the access levels."
    ));
    let inputs: Vec<Vec<(String, String)>> = tools.iter().map(|tool| inputs(tool)).collect();
    let table = inputs.iter().all(|rows| mdx::fits_table(rows));
    for (tool, inputs) in tools.iter().zip(&inputs) {
        lines.push(String::new());
        lines.extend(tool_section(tool, inputs, table));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn tool_section(tool: &ToolSpec, inputs: &[(String, String)], table: bool) -> Vec<String> {
    let (words, address) = command_link(tool);
    let mut lines = vec![format!("## `{}`", tool.name()), String::new()];
    lines.push(format!("**{}.** {}", mdx::escape_text(tool.title), mdx::escape_text(&code_text(&describe(tool), &[]))));
    lines.push(String::new());
    lines.push(format!("- Runs: [`{words}`]({address})"));
    lines.push(format!("- Kind: {}", kind_name(tool)));
    lines.push(format!("- Hints: {}", hints(tool)));
    lines.push(format!("- Access levels that list it: {}", levels(tool)));
    if let Some(note) = hosted_note(tool) {
        lines.push(format!("- Through a hosted connector: {note}"));
    }
    if let Some(view) = tool.view {
        lines.push(format!(
            "- View: the {}, `{}`, in an app that shows MCP Apps views",
            view.title().to_lowercase(),
            view.uri()
        ));
    }
    lines.push(String::new());
    if inputs.is_empty() {
        lines.push("It takes no inputs.".to_string());
    } else {
        lines.push("**Inputs**".to_string());
        lines.push(String::new());
        lines.extend(table_or_list("Input", "What it holds", inputs, table));
    }
    lines
}

/// One item for each view: its title, its address, the tools that name it, and
/// what it draws.
fn views_list() -> Vec<String> {
    View::ALL
        .into_iter()
        .map(|view| {
            let tools: Vec<String> =
                TOOLS.iter().filter(|tool| tool.view == Some(view)).map(|tool| format!("`{}`", tool.name())).collect();
            let tools: Vec<&str> = tools.iter().map(String::as_str).collect();
            format!(
                "- The {}, `{}`, for {}. {}",
                view.title().to_lowercase(),
                view.uri(),
                and_list(&tools),
                view.description()
            )
        })
        .collect()
}

/// The tool's description, as the app reads it, without decision numbers.
fn describe(tool: &ToolSpec) -> String {
    mdx::without_decision_numbers(&catalog::description(tool))
}

fn kind_name(tool: &ToolSpec) -> &'static str {
    match tool.kind {
        Kind::Read => "read",
        Kind::Save => "save",
        Kind::Direct => "direct",
    }
}

/// The MCP hints the tool carries, as the app reads them, in the words of
/// [`HINTS`].
fn hints(tool: &ToolSpec) -> String {
    let set =
        [tool.read_only(), !tool.read_only(), tool.read_only(), tool.destructive, tool.open_world, !tool.open_world];
    let hints: Vec<&str> = HINTS.iter().zip(set).filter(|(_, on)| *on).map(|((words, _, _), _)| *words).collect();
    and_list(&hints)
}

/// Items joined as a sentence: `a`, `a and b`, or `a, b, and c`.
fn and_list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [only] => only.to_string(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// The access levels that list the tool.
fn levels(tool: &ToolSpec) -> String {
    let chosen = |changes| Access::Choose { categories: Vec::new(), changes };
    let mut levels = Vec::new();
    if access::allows(&Access::Full, tool) {
        levels.push("full access");
    }
    if access::allows(&Access::ReadOnly, tool) {
        levels.push("read only");
    }
    if access::allows(&chosen(false), tool) {
        levels.push("chosen data");
    } else if access::allows(&chosen(true), tool) {
        levels.push("chosen data with changes");
    }
    and_list(&levels)
}

/// What a hosted connector does with the tool: refuse it, leave out its file
/// inputs, take the photos sent in the chat, or refuse it on a copy of the
/// record kept on the host.
fn hosted_note(tool: &ToolSpec) -> Option<String> {
    let mut notes = Vec::new();
    let mut refused = true;
    match tool.person {
        Some(Person::Secret) => {
            notes.push("refused, because the athlete must type the secret on their own computer.".to_string())
        }
        Some(Person::SignIn) => {
            notes.push("refused, because the athlete must sign in through a browser on their own computer.".to_string())
        }
        None => refused = false,
    }
    let schema = catalog::input_schema(tool, false);
    let required: Vec<&str> =
        schema["required"].as_array().map(|items| items.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let local = properties(&schema);
    let hosted = properties(&catalog::input_schema(tool, true));
    let missing: Vec<&str> =
        local.iter().map(|(id, _)| id.as_str()).filter(|id| !hosted.iter().any(|(other, _)| other == id)).collect();
    let needed: Vec<String> = missing.iter().filter(|id| required.contains(id)).map(|id| format!("`{id}`")).collect();
    let left_out: Vec<String> =
        missing.iter().filter(|id| !required.contains(id)).map(|id| format!("`{id}`")).collect();
    if !refused && !needed.is_empty() {
        let names = if needed.len() == 1 { "names" } else { "each name" };
        notes.push(format!(
            "refused, because {} {names} a file or folder on the athlete's computer.",
            join_and(&needed)
        ));
        refused = true;
    } else if !refused && !left_out.is_empty() {
        let (verb, names) = if left_out.len() == 1 { ("is", "it names") } else { ("are", "each names") };
        notes.push(format!(
            "{} {verb} not offered, because {names} a file or folder on the athlete's computer.",
            join_and(&left_out)
        ));
    }
    if !refused && hosted.iter().any(|(id, _)| id == super::files::PHOTOS) {
        let also = if notes.is_empty() { "it takes" } else { "It also takes" };
        notes.push(format!(
            "{also} `{}`, the photos or PDF files the athlete sent in the chat. The host downloads each one and attaches it.",
            super::files::PHOTOS
        ));
    }
    if !refused && !catalog::runs_on_host_copy(tool) {
        let refuse = if notes.is_empty() { "refused" } else { "It is refused" };
        // Each reason says what is true for a copy (spec section 15.3, D424).
        let why = match tool.path {
            ["migrate"] => ". The host opens a copy only when it is at the version the host uses, and the person who runs the host updates every copy with `ath-host migrate`",
            ["repair"] => ", because the host has no repair. `check` shows whether the copy has a problem, and the athlete then asks the person who runs the host",
            _ => ", because it needs the athlete's computer",
        };
        notes.push(format!("{refuse} when the record is a copy kept on the host{why}."));
    }
    // An erase on a copy goes through the host's own erasure (spec section
    // 15.3, D427).
    if !refused && tool.path == ["erase"] {
        notes.push("when the record is a copy kept on the host, it erases through the host's own erasure. Before it erases, the host notes each record the erasure removes, so a restore from an older backup erases those records again. No terminal reaches a copy on the host. So an app that cannot show forms gets no command to run there, and is told what works instead.".to_string());
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn join_and(items: &[String]) -> String {
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    and_list(&items)
}

fn properties(schema: &Value) -> Vec<(String, Value)> {
    schema["properties"]
        .as_object()
        .map(|properties| properties.iter().map(|(id, value)| (id.clone(), value.clone())).collect())
        .unwrap_or_default()
}

/// Each input: its name, and what it holds, whether it is needed, and its
/// default, from the schema the app reads.
fn inputs(tool: &ToolSpec) -> Vec<(String, String)> {
    let schema = catalog::input_schema(tool, false);
    let required: Vec<&str> =
        schema["required"].as_array().map(|items| items.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    properties(&schema)
        .into_iter()
        .map(|(id, property)| {
            let values: Vec<&str> = property["enum"]
                .as_array()
                .or_else(|| property["items"]["enum"].as_array())
                .map(|values| values.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let mut text = vec![mdx::sentence(&value_kind(tool, &id, &property))];
            if required.contains(&id.as_str()) {
                text.push("Required.".to_string());
            }
            if let Some(description) = property["description"].as_str() {
                text.push(mdx::sentence(&code_text(
                    &mdx::without_decision_numbers(description),
                    &listed_values(description, &values),
                )));
            }
            match &property["default"] {
                Value::Null => {}
                Value::Bool(false) if property["type"] == "boolean" => {}
                Value::String(default) => text.push(format!("Default: `{default}`.")),
                other => text.push(format!("Default: `{}`.", crate::json::to_string(other))),
            }
            (format!("`{id}`"), mdx::escape_cell(&text.join(" ")))
        })
        .collect()
}

/// Where a reader finds a list of allowed values too long for a cell.
fn value_list_page(tool: &ToolSpec, id: &str) -> Option<(&'static str, &'static str)> {
    match (tool.path, id) {
        (["series"], "quantity") => Some(("the `ath series` page", "/cli/series#arguments")),
        (["records", "list"], "type") => Some(("the record types", "/reference/format/record-types/index")),
        _ => None,
    }
}

/// What kind of value an input holds, in words.
fn value_kind(tool: &ToolSpec, id: &str, property: &Value) -> String {
    if let Some(values) = property["enum"].as_array() {
        let names: Vec<String> = values.iter().filter_map(Value::as_str).map(|name| format!("`{name}`")).collect();
        return match value_list_page(tool, id) {
            Some((label, address)) if names.len() > 8 => format!("a name from [{label}]({address})"),
            _ => format!("one of {}", names.join(", ")),
        };
    }
    match property["type"].as_str() {
        Some("boolean") => "true or false".to_string(),
        Some("integer") => "a whole number, 1 or more".to_string(),
        Some("object") if property.get("additionalProperties").is_some() => "names and their values".to_string(),
        Some("object") => "a JSON object".to_string(),
        Some("array") => format!("a list, each item {}", value_kind(tool, id, &property["items"])),
        _ => match property["format"].as_str() {
            Some("date") => "a day".to_string(),
            _ => "text".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_on_one_page_and_the_overview_links_to_it() {
        let pages = tool_pages();
        let overview = &pages[0].text;
        for tool in TOOLS {
            let pages_with_it =
                pages[1..].iter().filter(|page| page.text.contains(&format!("\n## `{}`\n", tool.name()))).count();
            assert_eq!(pages_with_it, 1, "{} is on {pages_with_it} pages", tool.name());
            assert!(overview.contains(&tool_link(tool)), "the overview does not link to {}", tool.name());
        }
    }

    #[test]
    fn the_pages_say_what_the_tools_do() {
        let pages = tool_pages();
        let all: String = pages.iter().map(|page| page.text.as_str()).collect();
        assert!(all.contains("## `log`\n"), "log has a section");
        assert!(all.contains("Through a hosted connector: `attachment` is not offered"), "a file input is named");
        assert!(all.contains("refused, because `directory` names a file or folder"), "a needed file input is named");
        assert!(all.contains("refused, because the athlete must type the secret"), "a secret tool is named");
        assert!(all.contains("refused when the record is a copy kept on the host"), "a tool that needs the computer");
        let export = all.split("\n## `export`\n").nth(1).unwrap().split("\n## ").next().unwrap();
        assert!(export.contains("- Through a hosted connector: refused, because `directory` names"), "{export}");
        let erase = all.split("\n## `erase`\n").nth(1).unwrap().split("\n## ").next().unwrap();
        assert!(erase.contains("- Access levels that list it: full access\n"), "{erase}");
        assert!(erase.contains("deletes or overwrites"), "{erase}");
        let stats = all.split("\n## `stats`\n").nth(1).unwrap().split("\n## ").next().unwrap();
        assert!(stats.contains("- Access levels that list it: full access, read only, and chosen data\n"), "{stats}");
        let log = all.split("\n## `log`\n").nth(1).unwrap().split("\n## ").next().unwrap();
        assert!(log.contains("a full path on the athlete's computer"), "a list of paths says so: {log}");
        assert!(!log.contains("- View:"), "{log}");
        let series = all.split("\n## `series`\n").nth(1).unwrap().split("\n## ").next().unwrap();
        assert!(series.contains("- View: the readings chart, `ui://ath/readings.html`"), "{series}");
        let overview = &pages[0].text;
        assert!(overview.contains("- The workout list, `ui://ath/workouts.html`, for `records_list`. It shows"));
        assert!(overview.contains("- The readings chart, `ui://ath/readings.html`, for `series` and `recordings`."));
        assert!(overview.contains("sidebarTitle: \"Overview\""), "{overview}");
        assert!(overview.contains("`idempotentHint` is true"), "the overview says what the hints are");
    }

    #[test]
    fn the_pages_show_no_double_hyphen_as_plain_text() {
        for page in tool_pages() {
            let found = mdx::plain_double_hyphens(&page.text);
            assert!(found.is_empty(), "{}: Mintlify shows `--` in plain text as a long dash: {found:#?}", page.path);
        }
    }

    #[test]
    fn a_page_keeps_one_layout_for_its_inputs() {
        for page in tool_pages().iter().skip(1) {
            let lists = page.text.contains("\n**Inputs**\n\n- ");
            let tables = page.text.contains("\n**Inputs**\n\n| Input |");
            assert!(!(lists && tables), "{} mixes lists and tables", page.path);
            assert!(!page.text.contains("### Inputs"), "{}", page.path);
        }
    }

    #[test]
    fn a_negated_flag_is_an_input_that_says_what_true_does() {
        let pages = tool_pages();
        let all: String = pages.iter().map(|page| page.text.as_str()).collect();
        let init = all.split("\n## `init`\n").nth(1).unwrap().split("\n## ").next().unwrap();
        assert!(
            init.contains("`skill`: True or false. Install the agent skills and mapping files into `.agents` in the record's folder, and the skills into each AI agent's folder there, such as `.claude`; false installs none. Default: `true`.")
                || init.contains("| `skill` | True or false. Install the agent skills and mapping files into `.agents` in the record's folder, and the skills into each AI agent's folder there, such as `.claude`; false installs none. Default: `true`. |"),
            "{init}"
        );
    }
}
