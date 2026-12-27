//! The MCP tools reference on the docs site (spec section 17): an overview, and
//! one page for each help group of the command table, generated from the tool
//! list in [`super::catalog`] by `ATH_WRITE_GENERATED=1 cargo test --test
//! generated`.
//!
//! Every value on these pages comes from the same code an AI app reads: the
//! tool's name, title, description, hints, and input schema, and which access
//! levels list it. So the pages cannot say something the tools do not do.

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

fn overview(groups: &[(&'static str, Vec<&'static ToolSpec>)]) -> String {
    let mut lines: Vec<String> = mdx::frontmatter(
        "MCP tools",
        "The tools ath gives an AI app through MCP: one for each ath command, what each kind does, and which tools each access level lists.",
        &["MCP tools".to_string(), "ath mcp".to_string(), "MCP connector".to_string(), "tool reference".to_string()],
    )
    .lines()
    .map(String::from)
    .collect();
    lines.push(String::new());
    lines.push(mdx::generated_note(SOURCES, "those files"));
    lines.push(String::new());
    lines.extend(
        [
            "An AI app that uses your record through [`ath mcp`](/cli/mcp), on your computer or through a hosted connector, gets one tool for each `ath` command. Each tool runs the command and returns its real result: the JSON the command prints with `--json`, or what it saved.",
            "",
            "## How tools are named",
            "",
            "A tool's name is the command's words joined by underscores, with hyphens as underscores: `ath records list` is `records_list`, and `ath host sign-in` is `host_sign_in`. `ath --update` is `update`.",
            "",
            "## Kinds of tool",
            "",
            "- **Read** tools change nothing. They run the command with `--json` and return its JSON.",
            "- **Save** tools add or change records. The app first calls `preview` with the same inputs and shows the athlete what would be saved. Then it calls the tool, which saves and returns what it saved.",
            "- **Direct** tools change something other than records, such as a file, a setting, a schedule, or a sign-in. They have no preview, and return the command's result.",
            "",
            "## The preview tool",
            "",
            "`preview` takes `tool`, the name of a save tool, and `inputs`, the inputs you would give that tool. It returns exactly what the tool would save, and any follow-up questions `ath log` asks, and saves nothing. An app sees it whenever its access lets it save.",
            "",
            "## What each access level lists",
            "",
            "The athlete chooses each app's access with [`ath mcp access`](/cli/mcp#ath-mcp-access), or on a host's account page.",
            "",
            "- **Full access** lists every tool, and `preview`.",
            "- **Read only** lists the read tools.",
            "- **Chosen data** lists the read tools that are not for the record's owner alone, and each result holds only the shared kinds of data. With changes allowed, it also lists those save tools, and `preview`.",
            "",
            "Each tool's section says which levels list it.",
            "",
            "## Steps only the athlete takes",
            "",
            "- A change that cannot be undone, through `erase`, `migrate`, or `repair` with `from_revision`, asks the athlete to type an ID in a form the app shows. An app that cannot show forms gets the terminal command instead.",
            "- A tool that needs a secret or a sign-in asks the app to open a link: a page on the athlete's computer where they type the secret, or the provider's own sign-in page. The secret never passes through the chat. An app that cannot open links gets the terminal command instead.",
            "",
            "## Through a hosted connector",
            "",
            "A hosted connector, such as one for Claude or ChatGPT on the web, offers the same tools with three limits. Inputs that name a file on the athlete's computer are left out, and tools that need a secret or a sign-in on that computer are refused, with the command to run there instead. When the record is a copy on the host, not a linked computer, the tools that need the computer, such as imports, exports, provider pulls, schedules, keys, skills, predictions, migration, repair, and updates, are refused there too, with the command to run on the computer.",
            "",
            "## Views",
            "",
            "Some AI apps can show a small page beside a tool's answer. MCP Apps is the standard for these pages, which it calls views. These tools name a view that `ath` holds:",
            "",
        ]
        .iter()
        .map(|line| line.to_string()),
    );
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
    for (group, tools) in groups {
        lines.push(String::new());
        lines.push(format!("### [{group}](/developers/api/mcp/{})", slug(group)));
        lines.push(String::new());
        let rows: Vec<(String, String)> = tools
            .iter()
            .map(|tool| {
                (format!("[`{}`]({})", tool.name(), tool_link(tool)), mdx::escape_cell(&mdx::sentence(tool.title)))
            })
            .collect();
        lines.extend(mdx::name_table("Tool", "What it does", &rows));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn group_page(group: &str, tools: &[&'static ToolSpec]) -> String {
    let title = format!("MCP tools to {}", group.to_lowercase());
    let description = format!(
        "The MCP tools to {}: what each one does, its inputs, its hints, and which access levels list it.",
        group.to_lowercase()
    );
    let mut keywords = vec!["MCP tools".to_string()];
    keywords.extend(tools.iter().map(|tool| tool.name()));
    let mut lines: Vec<String> =
        mdx::frontmatter_with_sidebar(&title, group, &description, &keywords).lines().map(String::from).collect();
    lines.push(String::new());
    lines.push(mdx::generated_note(SOURCES, "those files"));
    lines.push(String::new());
    lines.push(format!(
        "These tools run the `ath` commands in the \"{group}\" group of [the command reference](/cli/index). [MCP tools](/developers/api/mcp/index) explains the kinds of tool, the preview, and the access levels."
    ));
    for tool in tools {
        lines.push(String::new());
        lines.extend(tool_section(tool));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn tool_section(tool: &ToolSpec) -> Vec<String> {
    let (words, address) = command_link(tool);
    let mut lines = vec![format!("## `{}`", tool.name()), String::new()];
    lines.push(format!("**{}.** {}", mdx::escape_text(tool.title), mdx::escape_text(&describe(tool))));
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
    let inputs = inputs(tool);
    if inputs.is_empty() {
        lines.push("It takes no inputs.".to_string());
    } else {
        lines.push("### Inputs".to_string());
        lines.push(String::new());
        lines.extend(mdx::name_table("Input", "What it holds", &inputs));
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

/// The MCP hints the tool carries, as the app reads them.
fn hints(tool: &ToolSpec) -> String {
    let mut hints = Vec::new();
    if tool.read_only() {
        hints.push("read only");
        hints.push("the same result each time");
    } else {
        hints.push("changes something");
    }
    if tool.destructive {
        hints.push("deletes or overwrites");
    }
    if tool.open_world {
        hints.push("reaches outside the record");
    } else {
        hints.push("stays inside the record and this computer");
    }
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

fn hosted_note(tool: &ToolSpec) -> Option<String> {
    match tool.person {
        Some(Person::Secret) => {
            return Some("refused, because it needs a secret typed on the athlete's computer.".to_string())
        }
        Some(Person::SignIn) => {
            return Some("refused, because it needs a sign-in in a browser on the athlete's computer.".to_string())
        }
        None => {}
    }
    let local = properties(&catalog::input_schema(tool, false));
    let hosted = properties(&catalog::input_schema(tool, true));
    let missing: Vec<String> = local
        .iter()
        .filter(|(id, _)| !hosted.iter().any(|(other, _)| other == id))
        .map(|(id, _)| format!("`{id}`"))
        .collect();
    let mut notes = Vec::new();
    if !missing.is_empty() {
        notes.push(format!("{} not offered, because it names a file on the athlete's computer.", join_or(&missing)));
    }
    if hosted.iter().any(|(id, _)| id == super::files::PHOTOS) {
        let also = if notes.is_empty() { "it takes" } else { "It also takes" };
        notes.push(format!(
            "{also} `{}`, the photos or PDF files the athlete sent in the chat. The host downloads each one and attaches it.",
            super::files::PHOTOS
        ));
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn join_or(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => format!("{only} is"),
        [first, second] => format!("{first} and {second} are"),
        [first @ .., last] => format!("{}, and {last} are", first.join(", ")),
    }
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
            let mut text = vec![mdx::sentence(&value_kind(&property))];
            if required.contains(&id.as_str()) {
                text.push("Required.".to_string());
            }
            if let Some(description) = property["description"].as_str() {
                text.push(mdx::sentence(&mdx::without_decision_numbers(description)));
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

/// What kind of value an input holds, in words.
fn value_kind(property: &Value) -> String {
    if let Some(values) = property["enum"].as_array() {
        let names: Vec<String> = values.iter().filter_map(Value::as_str).map(|name| format!("`{name}`")).collect();
        return if names.len() <= 8 {
            format!("one of {}", names.join(", "))
        } else {
            "a name from the list on the command's page".to_string()
        };
    }
    match property["type"].as_str() {
        Some("boolean") => "true or false".to_string(),
        Some("integer") => "a whole number, 1 or more".to_string(),
        Some("object") if property.get("additionalProperties").is_some() => "names and their values".to_string(),
        Some("object") => "a JSON object".to_string(),
        Some("array") => format!("a list, each item {}", value_kind(&property["items"])),
        _ => match property["format"].as_str() {
            Some("date") => "a day, such as `2026-12-01`".to_string(),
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
        assert!(all.contains("refused, because it needs a secret"), "a secret tool is named");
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
    }
}
