//! The command pages of the docs site, `docs/cli/*.mdx` (D365).
//!
//! Each top-level command gets one page, built from the command table in
//! `spec.rs` and the examples in `examples/`, so a page cannot say something
//! different from `ath <command> --help`. Subcommands are sections of their
//! parent's page. `docs/cli/index.mdx` lists every command by its help group.
//!
//! A page also shows two hand-written notes files: `docs/snippets/cli/<name>.mdx`,
//! with what the command does, after the description, and
//! `docs/snippets/cli/what-can-go-wrong/<name>.mdx` at the end of the page. The
//! generator imports each only when it exists, so the caller says which notes
//! files exist. `tests/generated.rs` writes and checks the pages.
//!
//! The text from the command table is written for a terminal. On a page, the
//! words a reader types, such as `--yes`, `ath records list`, and the values an
//! option takes, are written as code ([`code_text`]).

use std::sync::OnceLock;

use super::help::command_usage;
use super::spec::{self, ArgumentSpec, CommandSpec};
pub use crate::mdx::Page;
use crate::mdx::{anchor, escape_cell, escape_code_cell, escape_text, mark_code, name_table, sentence};

/// The folder the pages are written to, from the repository root.
pub const PAGES_FOLDER: &str = "docs/cli";

/// The folder of the hand-written notes, from the repository root.
pub const NOTES_FOLDER: &str = "docs/snippets/cli";

/// The page file name of the command overview.
pub const INDEX_NAME: &str = "index";

/// The folder, inside [`NOTES_FOLDER`], of the notes on what can go wrong,
/// which go at the end of a command's page.
pub const PROBLEMS_FOLDER: &str = "what-can-go-wrong";

/// Every command page and the overview. `has_notes` says whether
/// `docs/snippets/cli/<name>.mdx` exists for a notes name, such as `pull`,
/// `index`, or `what-can-go-wrong/pull`.
pub fn command_pages(has_notes: &dyn Fn(&str) -> bool) -> Vec<Page> {
    let root = spec::find(&[]).expect("the root command is in the table");
    let mut pages = vec![Page {
        path: format!("{PAGES_FOLDER}/{INDEX_NAME}.mdx"),
        text: overview_page(root, has_notes(INDEX_NAME)),
    }];
    for command in root.subcommands {
        pages.push(Page {
            path: format!("{PAGES_FOLDER}/{}.mdx", command.name),
            text: command_page(
                command,
                has_notes(command.name),
                has_notes(&format!("{PROBLEMS_FOLDER}/{}", command.name)),
            ),
        });
    }
    pages
}

/// The help group a top-level command is listed under, without its colon,
/// such as `Set up`.
pub fn group_name(command: &CommandSpec) -> &'static str {
    command.group.unwrap_or("Commands:").trim_end_matches(':')
}

/// Text with the words a reader types written as code: `ath` and the command
/// words after it, an option and the value after it, the name of a shipped
/// skill or mapping, the words [`crate::mdx::mark_code`] knows by their shape,
/// and the first time each of `values` appears, such as `full` in "full,
/// read-only, or choose".
pub fn code_text(text: &str, values: &[&str]) -> String {
    let mut marked: Vec<String> = Vec::new();
    mark_code(text, &mut |words: &[&str]| {
        let word = words[0];
        if word == "ath" {
            let mut length = 0;
            while length + 1 < words.len() && spec::find(&words[1..=length + 1]).is_some() {
                length += 1;
            }
            return 1 + length;
        }
        if word.starts_with("--") {
            let takes = words.get(1).is_some_and(|next| flag_values(word).contains(next));
            return if takes { 2 } else { 1 };
        }
        if shipped_names().contains(&word) {
            return 1;
        }
        if values.contains(&word) && !marked.iter().any(|done| done == word) {
            marked.push(word.to_string());
            return 1;
        }
        0
    })
}

/// The values to write as code in a text that is not about one option: all of
/// them when the text names two or more, as in "the calculations are summary,
/// baseline, and trend", and none when it names one, which is then an
/// ordinary word, as in "a baseline of heart rate".
pub fn listed_values<'a>(text: &str, values: &[&'a str]) -> Vec<&'a str> {
    let words: Vec<&str> =
        text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).filter(|word| !word.is_empty()).collect();
    if values.iter().filter(|value| words.contains(value)).count() >= 2 {
        values.to_vec()
    } else {
        Vec::new()
    }
}

/// The values a reader may give an option or an argument, such as the access
/// levels of `ath mcp install --access`. The tool table knows most of them.
pub fn values_for(path: &[&str], id: &str) -> Vec<&'static str> {
    match (path, id) {
        (["mcp", "install" | "access" | "remove" | "serve"], "app") => {
            crate::mcp::apps::APPS.iter().map(|app| app.id).collect()
        }
        (["mcp", _], "access") => {
            use crate::mcp::settings::Access;
            [Access::Full, Access::ReadOnly, Access::Choose { categories: Vec::new(), changes: false }]
                .iter()
                .map(Access::name)
                .collect()
        }
        _ => match crate::mcp::catalog::input(path, id) {
            crate::mcp::catalog::Input::Choice(values) => values(),
            _ => Vec::new(),
        },
    }
}

/// The values of every option with this long form, such as `--access`.
fn flag_values(long: &str) -> Vec<&'static str> {
    let mut commands = vec![(Vec::new(), spec::find(&[]).expect("the root command is in the table"))];
    commands.extend(spec::all_commands());
    commands
        .iter()
        .flat_map(|(path, command)| {
            command.options.iter().filter(|option| option.long() == long).flat_map(|option| values_for(path, option.id))
        })
        .collect()
}

/// The names of the shipped skills and mappings that cannot be read as
/// ordinary words: each with a hyphen, such as `heart-rate-zones`, and the
/// coaching skills, such as `crossfit`.
fn shipped_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        use crate::assets::skill::{shipped_kind, skill_names, SkillKind};
        let mut names: Vec<&'static str> = skill_names()
            .into_iter()
            .filter(|name| name.contains('-') || shipped_kind(name) == SkillKind::Coaching)
            .collect();
        names.extend(
            crate::assets::mapping_files()
                .iter()
                .filter_map(|file| file.path.strip_suffix(".md"))
                .filter(|name| name.contains('-') && !name.contains('/')),
        );
        names
    })
}

/// A description from the command table as a sentence for a page.
fn described(text: &str) -> String {
    sentence(&code_text(text, &[]))
}

fn generated_note(sources: &str, notes: &str) -> String {
    crate::mdx::generated_note(sources, &format!("those files, or {notes}"))
}

fn frontmatter(title: &str, description: &str, keywords: &[String]) -> Vec<String> {
    crate::mdx::frontmatter(title, description, keywords).lines().map(String::from).collect()
}

fn overview_page(root: &CommandSpec, notes: bool) -> String {
    let notes_path = format!("{NOTES_FOLDER}/{INDEX_NAME}.mdx");
    let mut lines = frontmatter(
        "The ath command",
        "Every ath command, grouped by task, with what each one does and a link to its page.",
        &["ath command".to_string(), "command line".to_string(), "CLI reference".to_string()],
    );
    lines.push(String::new());
    lines.push(generated_note("`src/cli/spec.rs`", &format!("`{notes_path}`")));
    lines.push(String::new());
    if notes {
        lines.push(format!("import Notes from \"/snippets/cli/{INDEX_NAME}.mdx\";"));
        lines.push(String::new());
    }
    lines.push(escape_text(&described(root.description)));
    lines.push(String::new());
    if notes {
        lines.push("<Notes />".into());
        lines.push(String::new());
    }
    lines.push("## Usage".into());
    lines.push(String::new());
    lines.extend(code_block(&[command_usage(root, &[])]));
    lines.push(String::new());
    lines.push("## Options".into());
    lines.push(String::new());
    lines.extend(options_table(&[], root));
    let mut groups: Vec<&str> = Vec::new();
    for command in root.subcommands {
        let group = group_name(command);
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    for group in groups {
        lines.push(String::new());
        lines.push(format!("## {group}"));
        lines.push(String::new());
        let rows: Vec<(String, String)> = root
            .subcommands
            .iter()
            .filter(|command| group_name(command) == group)
            .map(|command| {
                (
                    format!("[`ath {}`](/cli/{})", command.name, command.name),
                    escape_cell(&described(command.description)),
                )
            })
            .collect();
        lines.extend(name_table("Command", "What it does", &rows));
    }
    finish(lines)
}

/// A command's page. The description is the page's subtitle, so the page
/// repeats it only when no notes follow it. The notes on what can go wrong
/// come last, after every option, so a reader looking one up finds it first.
fn command_page(command: &CommandSpec, notes: bool, problems: bool) -> String {
    let path = [command.name];
    let notes_path = format!("{NOTES_FOLDER}/{}.mdx", command.name);
    let problems_path = format!("{NOTES_FOLDER}/{PROBLEMS_FOLDER}/{}.mdx", command.name);
    let mut keywords = vec![format!("ath {}", command.name)];
    keywords.extend(command.subcommands.iter().map(|sub| format!("ath {} {}", command.name, sub.name)));
    let mut lines = frontmatter(&format!("ath {}", command.name), &described(command.description), &keywords);
    lines.push(String::new());
    let mut sources = "`src/cli/spec.rs`".to_string();
    if command.examples.is_some() {
        sources.push_str(&format!(" and `src/cli/examples/{}.txt`", command.name));
    }
    lines.push(generated_note(&sources, &format!("`{notes_path}` and `{problems_path}`")));
    lines.push(String::new());
    if notes {
        lines.push(format!("import Notes from \"/snippets/cli/{}.mdx\";", command.name));
    }
    if problems {
        lines.push(format!("import Problems from \"/snippets/cli/{PROBLEMS_FOLDER}/{}.mdx\";", command.name));
    }
    if notes || problems {
        lines.push(String::new());
    }
    if notes {
        lines.push("<Notes />".into());
    } else {
        lines.push(escape_text(&described(command.description)));
    }
    lines.push(String::new());
    lines.extend(command_sections(command, &path, 2));
    for sub in command.subcommands {
        let sub_path = [command.name, sub.name];
        lines.push(String::new());
        lines.push(format!("## ath {} {}", command.name, sub.name));
        lines.push(String::new());
        lines.push(escape_text(&described(sub.description)));
        lines.push(String::new());
        lines.extend(command_sections(sub, &sub_path, 3));
    }
    if problems {
        lines.push(String::new());
        lines.push("<Problems />".into());
    }
    finish(lines)
}

/// Usage, arguments, options, subcommands, examples, and details, with
/// headings at `level`.
fn command_sections(command: &CommandSpec, path: &[&str], level: usize) -> Vec<String> {
    let heading = |text: &str| format!("{} {text}", "#".repeat(level));
    let mut lines = vec![heading("Usage"), String::new()];
    lines.extend(code_block(&[command_usage(command, path)]));
    if !command.arguments.is_empty() {
        lines.extend([String::new(), heading("Arguments"), String::new()]);
        lines.extend(arguments_table(path, command.arguments));
    }
    if !command.options.is_empty() {
        lines.extend([String::new(), heading("Options"), String::new()]);
        lines.extend(options_table(path, command));
    }
    if !command.subcommands.is_empty() {
        lines.extend([String::new(), heading("Subcommands"), String::new()]);
        let rows: Vec<(String, String)> = command
            .subcommands
            .iter()
            .map(|sub| {
                let name = format!("{} {}", path.join(" "), sub.name);
                (
                    format!("[`ath {name}`](#{})", anchor(&format!("ath {name}"))),
                    escape_cell(&described(sub.description)),
                )
            })
            .collect();
        lines.extend(name_table("Subcommand", "What it does", &rows));
    }
    if let Some(examples) = command.examples {
        let (examples, details) = parse_examples(examples);
        if !examples.is_empty() {
            lines.extend([String::new(), heading("Examples")]);
            for example in examples {
                lines.push(String::new());
                lines.push(escape_text(&code_text(&example.description, &[])));
                lines.push(String::new());
                lines.extend(code_block(&example.code));
            }
        }
        if !details.is_empty() {
            lines.extend([String::new(), heading("Details")]);
            for paragraph in details {
                lines.push(String::new());
                let values = details_values(&paragraph, path, command);
                lines.push(escape_text(&code_text(&paragraph, &values)));
            }
        }
    }
    lines
}

/// The values to write as code in a Details paragraph. Each argument and each
/// option counts on its own: a paragraph that names two or more values of one
/// of them, such as the kinds `--record-kind` takes, writes those as code. A
/// single value of an option, such as "day", stays an ordinary word.
fn details_values(paragraph: &str, path: &[&str], command: &CommandSpec) -> Vec<&'static str> {
    let mut values = Vec::new();
    let ids = command
        .arguments
        .iter()
        .map(|argument| crate::mcp::catalog::argument_id(argument.name))
        .chain(command.options.iter().map(|option| option.id.to_string()));
    for id in ids {
        for value in listed_values(paragraph, &values_for(path, &id)) {
            if !values.contains(&value) {
                values.push(value);
            }
        }
    }
    values
}

fn arguments_table(path: &[&str], arguments: &[ArgumentSpec]) -> Vec<String> {
    let rows: Vec<(String, String)> = arguments
        .iter()
        .map(|argument| {
            let name = if argument.variadic { format!("{}...", argument.name) } else { argument.name.to_string() };
            let need = if argument.required { "Required." } else { "Optional." };
            let values = values_for(path, &crate::mcp::catalog::argument_id(argument.name));
            (
                format!("`{}`", escape_code_cell(&name)),
                format!("{} {need}", escape_cell(&sentence(&code_text(argument.description, &values)))),
            )
        })
        .collect();
    name_table("Argument", "What it is", &rows)
}

/// The values the command's arguments take, such as the calculations of
/// `ath calculate`. Its options and details name them too, as in "for
/// correlation".
fn argument_values(path: &[&str], command: &CommandSpec) -> Vec<&'static str> {
    command
        .arguments
        .iter()
        .flat_map(|argument| values_for(path, &crate::mcp::catalog::argument_id(argument.name)))
        .collect()
}

fn options_table(path: &[&str], command: &CommandSpec) -> Vec<String> {
    let mut rows = Vec::new();
    for option in command.options {
        let mut values = values_for(path, option.id);
        values.extend(argument_values(path, command));
        let mut description = sentence(&code_text(option.description, &values));
        if option.mandatory {
            description.push_str(" Required.");
        }
        if option.repeatable {
            description.push_str(" Can be given more than once.");
        } else if let Some(default) = option.default_display().filter(|_| option.takes_value()) {
            description.push_str(&format!(" Default: `{default}`."));
        }
        rows.push((format!("`{}`", escape_code_cell(option.flags)), escape_cell(description.trim())));
    }
    rows.push(("`-h, --help`".to_string(), "Show this help in the terminal.".to_string()));
    name_table("Option", "What it does", &rows)
}

/// One example from an examples file: what it shows, then its lines of code.
struct Example {
    description: String,
    code: Vec<String>,
}

/// Split an examples file into its examples and the paragraphs that follow
/// them. The file starts with `Examples:`. An example is a description indented
/// two spaces and ending in a colon, then lines indented four spaces; a line
/// that starts `$ ` is a command. A paragraph is text that is not indented.
fn parse_examples(text: &str) -> (Vec<Example>, Vec<String>) {
    let body = text.strip_prefix("Examples:").unwrap_or(text);
    let mut examples = Vec::new();
    let mut details = Vec::new();
    for block in body.split("\n\n").map(|block| block.trim_matches('\n')).filter(|block| !block.is_empty()) {
        let lines: Vec<&str> = block.lines().collect();
        if lines.iter().all(|line| line.starts_with("  ")) {
            let mut description = Vec::new();
            let mut code = Vec::new();
            for line in lines {
                if let Some(line) = line.strip_prefix("    ") {
                    code.push(line.strip_prefix("$ ").unwrap_or(line).to_string());
                } else if code.is_empty() {
                    description.push(line.trim());
                } else {
                    code.push(line.trim_start().to_string());
                }
            }
            let description = description.join(" ");
            let description = description.strip_suffix(':').unwrap_or(&description);
            examples.push(Example { description: sentence(description), code });
        } else {
            details.push(lines.iter().map(|line| line.trim()).collect::<Vec<_>>().join(" "));
        }
    }
    (examples, details)
}

fn code_block(lines: &[String]) -> Vec<String> {
    let mut out = vec!["```bash".to_string()];
    out.extend(lines.iter().cloned());
    out.push("```".into());
    out
}

fn finish(lines: Vec<String>) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Details paragraph that lists the values of one option writes them as
    /// code, as the Options table does. `ath calculate`'s paragraph on the
    /// kinds of data names the values of `--record-kind`.
    #[test]
    fn a_details_paragraph_writes_an_options_listed_values_as_code() {
        let command = crate::cli::spec::find(&["calculate"]).expect("ath calculate");
        let paragraph = "The kinds of data are measurement, provider-score, provider-summary, and session-summary.";
        let values = details_values(paragraph, &["calculate"], command);
        for value in ["measurement", "provider-score", "provider-summary", "session-summary"] {
            assert!(values.contains(&value), "{value} in {values:?}");
        }
        assert!(details_values("Group the results by day.", &["calculate"], command).is_empty());
    }

    #[test]
    fn examples_split_into_commands_and_details() {
        let text = "Examples:\n\n  Preview, then write it:\n    $ ath pull polar\n    $ ath pull polar --yes\n\n  A long\n  description:\n    $ ath erase <id> \\\n        --confirm-erasure <id>\n\nThe first pull reads 90 days.\nLater pulls overlap.\n";
        let (examples, details) = parse_examples(text);
        assert_eq!(examples.len(), 2);
        assert_eq!(examples[0].description, "Preview, then write it.");
        assert_eq!(examples[0].code, ["ath pull polar", "ath pull polar --yes"]);
        assert_eq!(examples[1].description, "A long description.");
        assert_eq!(examples[1].code, ["ath erase <id> \\", "    --confirm-erasure <id>"]);
        assert_eq!(details, ["The first pull reads 90 days. Later pulls overlap."]);
    }

    #[test]
    fn the_pages_show_no_double_hyphen_as_plain_text() {
        let mut pages = command_pages(&|_| true);
        pages.push(Page {
            path: "skills/athletic-standard/references/cli.md".to_string(),
            text: super::super::help::cli_reference(),
        });
        for page in pages {
            let found = crate::mdx::plain_double_hyphens(&page.text);
            assert!(found.is_empty(), "{}: Mintlify shows `--` in plain text as a long dash: {found:#?}", page.path);
        }
    }

    #[test]
    fn options_commands_and_values_are_code() {
        assert_eq!(
            code_text("such as completed_workouts, with --access choose", &[]),
            "such as `completed_workouts`, with `--access choose`"
        );
        assert_eq!(
            code_text("the ID of a device recording; ath records list --type device_recording lists them", &[]),
            "the ID of a device recording; `ath records list --type device_recording` lists them"
        );
        assert_eq!(
            code_text("such as heart-rate-zones, or crossfit", &[]),
            "such as `heart-rate-zones`, or `crossfit`"
        );
        let values = values_for(&["mcp", "install"], "access");
        assert_eq!(values, ["full", "read-only", "choose"]);
        assert_eq!(
            code_text("full, read-only, or choose; a full record", &values),
            "`full`, `read-only`, or `choose`; a full record"
        );
    }

    #[test]
    fn a_page_with_notes_shows_its_description_once_and_its_problems_last() {
        let pages = command_pages(&|_| true);
        let pull = pages.iter().find(|page| page.path.ends_with("/pull.mdx")).unwrap();
        let description = spec::find(&["pull"]).unwrap().description;
        let body = pull.text.split("\n---\n").nth(1).unwrap();
        assert!(!body.contains(&described(description)), "{body}");
        assert!(body.trim_end().ends_with("<Problems />"), "{body}");
        let without = command_pages(&|_| false);
        let pull = without.iter().find(|page| page.path.ends_with("/pull.mdx")).unwrap();
        assert!(pull.text.contains(&format!("\n{}\n", escape_text(&described(description)))));
    }

    #[test]
    fn every_top_level_command_has_a_page() {
        let pages = command_pages(&|_| false);
        let root = spec::find(&[]).unwrap();
        assert_eq!(pages.len(), root.subcommands.len() + 1);
        assert!(pages.iter().all(|page| page.text.starts_with("---\ntitle: ")));
    }
}
