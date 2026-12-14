//! The command pages of the docs site, `docs/cli/*.mdx` (D365).
//!
//! Each top-level command gets one page, built from the command table in
//! `spec.rs` and the examples in `examples/`, so a page cannot say something
//! different from `ath <command> --help`. Subcommands are sections of their
//! parent's page. `docs/cli/index.mdx` lists every command by its help group.
//!
//! A page also shows a hand-written notes file, `docs/snippets/cli/<name>.mdx`,
//! with what the command does and what can go wrong. The generator imports it
//! only when it exists, so the caller says which notes files exist.
//! `tests/generated.rs` writes and checks the pages.

use super::help::command_usage;
use super::spec::{self, ArgumentSpec, CommandSpec, OptionSpec};
pub use crate::mdx::Page;
use crate::mdx::{anchor, escape_cell, escape_code_cell, escape_text, name_table, sentence};

/// The folder the pages are written to, from the repository root.
pub const PAGES_FOLDER: &str = "docs/cli";

/// The folder of the hand-written notes, from the repository root.
pub const NOTES_FOLDER: &str = "docs/snippets/cli";

/// The page file name of the command overview.
pub const INDEX_NAME: &str = "index";

/// Every command page and the overview. `has_notes` says whether
/// `docs/snippets/cli/<name>.mdx` exists for a page name, such as `pull` or
/// `index`.
pub fn command_pages(has_notes: &dyn Fn(&str) -> bool) -> Vec<Page> {
    let root = spec::find(&[]).expect("the root command is in the table");
    let mut pages = vec![Page {
        path: format!("{PAGES_FOLDER}/{INDEX_NAME}.mdx"),
        text: overview_page(root, has_notes(INDEX_NAME)),
    }];
    for command in root.subcommands {
        pages.push(Page {
            path: format!("{PAGES_FOLDER}/{}.mdx", command.name),
            text: command_page(command, has_notes(command.name)),
        });
    }
    pages
}

/// The help group a top-level command is listed under, without its colon,
/// such as `Set up`.
pub fn group_name(command: &CommandSpec) -> &'static str {
    command.group.unwrap_or("Commands:").trim_end_matches(':')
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
    lines.push(escape_text(&sentence(root.description)));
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
    lines.extend(options_table(root.options));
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
                    escape_cell(&sentence(command.description)),
                )
            })
            .collect();
        lines.extend(name_table("Command", "What it does", &rows));
    }
    finish(lines)
}

fn command_page(command: &CommandSpec, notes: bool) -> String {
    let path = [command.name];
    let notes_path = format!("{NOTES_FOLDER}/{}.mdx", command.name);
    let mut keywords = vec![format!("ath {}", command.name)];
    keywords.extend(command.subcommands.iter().map(|sub| format!("ath {} {}", command.name, sub.name)));
    let mut lines = frontmatter(&format!("ath {}", command.name), &sentence(command.description), &keywords);
    lines.push(String::new());
    let mut sources = "`src/cli/spec.rs`".to_string();
    if command.examples.is_some() {
        sources.push_str(&format!(" and `src/cli/examples/{}.txt`", command.name));
    }
    lines.push(generated_note(&sources, &format!("`{notes_path}`")));
    lines.push(String::new());
    if notes {
        lines.push(format!("import Notes from \"/snippets/cli/{}.mdx\";", command.name));
        lines.push(String::new());
    }
    lines.push(escape_text(&sentence(command.description)));
    lines.push(String::new());
    if notes {
        lines.push("<Notes />".into());
        lines.push(String::new());
    }
    lines.extend(command_sections(command, &path, 2));
    for sub in command.subcommands {
        let sub_path = [command.name, sub.name];
        lines.push(String::new());
        lines.push(format!("## ath {} {}", command.name, sub.name));
        lines.push(String::new());
        lines.push(escape_text(&sentence(sub.description)));
        lines.push(String::new());
        lines.extend(command_sections(sub, &sub_path, 3));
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
        lines.extend(arguments_table(command.arguments));
    }
    if !command.options.is_empty() {
        lines.extend([String::new(), heading("Options"), String::new()]);
        lines.extend(options_table(command.options));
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
                    escape_cell(&sentence(sub.description)),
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
                lines.push(escape_text(&example.description));
                lines.push(String::new());
                lines.extend(code_block(&example.code));
            }
        }
        if !details.is_empty() {
            lines.extend([String::new(), heading("Details")]);
            for paragraph in details {
                lines.push(String::new());
                lines.push(escape_text(&paragraph));
            }
        }
    }
    lines
}

fn arguments_table(arguments: &[ArgumentSpec]) -> Vec<String> {
    let rows: Vec<(String, String)> = arguments
        .iter()
        .map(|argument| {
            let name = if argument.variadic { format!("{}...", argument.name) } else { argument.name.to_string() };
            let need = if argument.required { "Required." } else { "Optional." };
            (
                format!("`{}`", escape_code_cell(&name)),
                format!("{} {need}", escape_cell(&sentence(argument.description))),
            )
        })
        .collect();
    name_table("Argument", "What it is", &rows)
}

fn options_table(options: &[OptionSpec]) -> Vec<String> {
    let mut rows = Vec::new();
    for option in options {
        let mut description = sentence(option.description);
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
    fn every_top_level_command_has_a_page() {
        let pages = command_pages(&|_| false);
        let root = spec::find(&[]).unwrap();
        assert_eq!(pages.len(), root.subcommands.len() + 1);
        assert!(pages.iter().all(|page| page.text.starts_with("---\ntitle: ")));
    }
}
