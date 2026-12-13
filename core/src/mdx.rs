//! Shared text rules for the generated pages of the docs site (D365).
//!
//! The site is built by Mintlify from MDX files. MDX is Markdown in which `<`,
//! `>`, `{`, and `}` start markup, so text from the code is escaped before it
//! goes on a page. Every generated page starts with frontmatter: a title, a
//! one-sentence description of [`DESCRIPTION_LIMIT`] characters or fewer, and
//! keywords. The note for maintainers is an MDX comment, so readers do not see
//! it. `tests/generated.rs` writes the pages and fails when one is behind.

/// The most characters a page description may have.
pub const DESCRIPTION_LIMIT: usize = 160;

/// One generated page: its path from the repository root, and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The page's path from the repository root, such as `docs/cli/pull.mdx`.
    pub path: String,
    /// The page's full text.
    pub text: String,
}

/// The frontmatter block, ending with its closing `---` line and a newline.
pub fn frontmatter(title: &str, description: &str, keywords: &[String]) -> String {
    let keywords = keywords.iter().map(|keyword| yaml_string(keyword)).collect::<Vec<_>>().join(", ");
    format!(
        "---\ntitle: {}\ndescription: {}\nkeywords: [{keywords}]\n---\n",
        yaml_string(title),
        yaml_string(description)
    )
}

/// [`frontmatter`] with a shorter title for the menu, for a page whose title
/// is long.
pub fn frontmatter_with_sidebar(title: &str, sidebar_title: &str, description: &str, keywords: &[String]) -> String {
    let keywords = keywords.iter().map(|keyword| yaml_string(keyword)).collect::<Vec<_>>().join(", ");
    format!(
        "---\ntitle: {}\nsidebarTitle: {}\ndescription: {}\nkeywords: [{keywords}]\n---\n",
        yaml_string(title),
        yaml_string(sidebar_title),
        yaml_string(description)
    )
}

/// The maintainers' note: where the page comes from, and what to change
/// instead of the page. Both are Markdown, such as a file name in backticks.
///
/// The note is an MDX comment, which ends at the first `*/`. A path such as
/// `skills/*/SKILL.md` would end it early, so `*/` inside the text is written
/// as `* /`.
pub fn generated_note(sources: &str, change: &str) -> String {
    let safe = |text: &str| text.replace("*/", "* /");
    format!(
        "{{/* Generated from {} by `ATH_WRITE_GENERATED=1 cargo test --test generated`. \
         Do not edit this page. Change {}. */}}",
        safe(sources),
        safe(change)
    )
}

/// A YAML string in double quotes.
pub fn yaml_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Escape the characters MDX reads as markup, outside code spans.
pub fn escape_text(text: &str) -> String {
    text.split('`')
        .enumerate()
        .map(|(index, part)| {
            if index % 2 == 1 {
                format!("`{part}`")
            } else {
                part.replace('<', "&lt;").replace('>', "&gt;").replace('{', "\\{").replace('}', "\\}")
            }
        })
        .collect()
}

/// Text for a table cell: MDX escapes, and the pipe that ends a cell.
pub fn escape_cell(text: &str) -> String {
    escape_text(text).replace('|', "\\|")
}

/// Text for a code span inside a table cell.
pub fn escape_code_cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// A Markdown document made safe for MDX: fenced code blocks are kept as they
/// are, and every other run of lines is escaped with [`escape_text`]. A line
/// that starts a fence keeps its fence and language.
pub fn escape_markdown(text: &str) -> String {
    let mut out = Vec::new();
    let mut prose: Vec<&str> = Vec::new();
    let mut fence: Option<&str> = None;
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        match fence {
            Some(marker) => {
                out.push(line.to_string());
                if trimmed.starts_with(marker) && trimmed.trim_start_matches(marker).trim().is_empty() {
                    fence = None;
                }
            }
            None if trimmed.starts_with("```") || trimmed.starts_with("~~~") => {
                if !prose.is_empty() {
                    out.push(escape_text(&prose.join("\n")));
                    prose.clear();
                }
                fence = Some(if trimmed.starts_with("```") { "```" } else { "~~~" });
                out.push(line.to_string());
            }
            None => prose.push(line),
        }
    }
    if !prose.is_empty() {
        out.push(escape_text(&prose.join("\n")));
    }
    out.join("\n")
}

/// The text with its first letter capitalized and a full stop at the end.
pub fn sentence(text: &str) -> String {
    let text = text.trim();
    let mut chars = text.chars();
    let mut out = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
        None => return String::new(),
    };
    if !out.ends_with(['.', '?', '!', ':']) {
        out.push('.');
    }
    out
}

/// A Mintlify heading anchor: lower case, with spaces as hyphens.
pub fn anchor(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric() || *character == ' ' || *character == '-' || *character == '_')
        .collect::<String>()
        .replace(' ', "-")
}

/// The text without references to decision numbers, such as `(D232, D233)`.
///
/// Readers of the docs site cannot follow decision numbers, so pages leave
/// them out. A parenthesis that holds only decision numbers is removed with
/// the space or line break before it. Inside a longer parenthesis, a listed number such as
/// `, D301` is removed, and `D240's` becomes `the`. Code spans are kept as
/// they are. [`decision_numbers`] finds any that are left.
pub fn without_decision_numbers(text: &str) -> String {
    text.split('`')
        .enumerate()
        .map(|(index, part)| if index % 2 == 1 { format!("`{part}`") } else { strip_decisions(part) })
        .collect()
}

/// Every decision number left in `text` outside code spans, such as `D230`.
pub fn decision_numbers(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (index, part) in text.split('`').enumerate() {
        if index % 2 == 1 {
            continue;
        }
        let chars: Vec<char> = part.chars().collect();
        for (at, character) in chars.iter().enumerate() {
            if *character != 'D' || (at > 0 && chars[at - 1].is_alphanumeric()) {
                continue;
            }
            let digits: String = chars[at + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
            let next = chars.get(at + 1 + digits.len());
            if (2..=4).contains(&digits.len()) && !next.is_some_and(|c| c.is_alphanumeric()) {
                found.push(format!("D{digits}"));
            }
        }
    }
    found
}

/// True when `word` is a decision number such as `D232`.
fn is_decision(word: &str) -> bool {
    word.strip_prefix('D')
        .is_some_and(|digits| (2..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// True when a parenthesis holds only decision numbers, such as
/// `D232, D234` or `decisions D232 and D233`.
fn only_decisions(inside: &str) -> bool {
    let words: Vec<&str> =
        inside.split(|c: char| c == ',' || c.is_whitespace()).filter(|word| !word.is_empty()).collect();
    words.iter().any(|word| is_decision(word))
        && words.iter().all(|word| is_decision(word) || matches!(*word, "and" | "decision" | "decisions" | "see"))
}

fn strip_decisions(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open..].find(')').map(|offset| open + offset) else { break };
        let inside = &rest[open + 1..close];
        if only_decisions(inside) {
            out.push_str(rest[..open].trim_end_matches([' ', '\n']));
        } else {
            out.push_str(&rest[..open]);
            out.push('(');
            out.push_str(&strip_listed_decisions(inside));
            out.push(')');
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// `D240's rule, D301` inside a longer parenthesis becomes `the rule`.
fn strip_listed_decisions(inside: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in inside.split(", ") {
        if is_decision(part.trim()) {
            continue;
        }
        let words: Vec<String> = part
            .split(' ')
            .map(|word| match word.strip_suffix("'s") {
                Some(number) if is_decision(number) => "the".to_string(),
                _ => word.to_string(),
            })
            .collect();
        parts.push(words.join(" "));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_note_cannot_end_its_comment_early() {
        let note = generated_note("`skills/*/SKILL.md`", "those files");
        assert_eq!(note.matches("*/").count(), 1, "{note}");
        assert!(note.ends_with("*/}"));
    }

    #[test]
    fn markup_is_escaped_outside_code() {
        assert_eq!(
            escape_text("run ath pull <provider> `ath pull <provider>`"),
            "run ath pull &lt;provider&gt; `ath pull <provider>`"
        );
        assert_eq!(escape_cell("a | b {c}"), "a \\| b \\{c\\}");
    }

    #[test]
    fn fenced_code_is_kept_and_prose_is_escaped() {
        let text = "A <b> c\n\n```sh\nath apply x --record <id>\n```\n\nThen `<kept>` and {d}.";
        assert_eq!(
            escape_markdown(text),
            "A &lt;b&gt; c\n\n```sh\nath apply x --record <id>\n```\n\nThen `<kept>` and \\{d\\}."
        );
    }

    #[test]
    fn decision_numbers_are_removed() {
        assert_eq!(without_decision_numbers("Operation `x` (decisions D232 and D233)."), "Operation `x`.");
        assert_eq!(without_decision_numbers("its own name (D230):"), "its own name:");
        assert_eq!(without_decision_numbers("never does (D295). Then"), "never does. Then");
        assert_eq!(without_decision_numbers("never does\n(D295). Then"), "never does. Then");
        assert_eq!(
            without_decision_numbers(
                "Operation `y` (D240's arithmetic with its inputs\nread from the record, D301, D302)."
            ),
            "Operation `y` (the arithmetic with its inputs\nread from the record)."
        );
        assert_eq!(without_decision_numbers("a (such as `D12`) b"), "a (such as `D12`) b");
        assert_eq!(decision_numbers("left D320 and `D12` and DD12 and D3"), ["D320"]);
    }

    #[test]
    fn frontmatter_quotes_its_values() {
        assert_eq!(
            frontmatter("A \"b\"", "C.", &["d".to_string(), "e".to_string()]),
            "---\ntitle: \"A \\\"b\\\"\"\ndescription: \"C.\"\nkeywords: [\"d\", \"e\"]\n---\n"
        );
    }
}
