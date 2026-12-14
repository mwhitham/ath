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

/// The most characters one word of a table's first column may have.
///
/// Mintlify keeps every table column at least 150 pixels wide. On a phone,
/// that width holds about 17 characters of code on one line, and a longer
/// word breaks in the middle. A phone also has room for only two such
/// columns, so a generated table has two columns at most.
pub const FIRST_COLUMN_WORD_LIMIT: usize = 17;

/// The most characters one word of plain text in a table's last column may
/// have. Code may break anywhere, but a longer word of plain text, such as
/// an address, widens the table past a phone's screen.
pub const LAST_COLUMN_WORD_LIMIT: usize = 24;

/// The most characters a table cell may show before its rows become a list.
pub const CELL_LIMIT: usize = 220;

/// The text a reader sees in a Markdown cell: link targets, backticks, bold
/// marks, and escapes left out.
pub fn visible_text(markdown: &str) -> String {
    let mut out = String::new();
    let mut rest = markdown;
    while let Some(open) = rest.find("](") {
        let Some(close) = rest[open..].find(')').map(|offset| open + offset) else { break };
        out.push_str(&rest[..open]);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out.replace(['`', '['], "").replace("**", "").replace('\\', "")
}

/// True when a first-column cell fits a phone: it holds at most one code
/// span, and none of its words is longer than [`FIRST_COLUMN_WORD_LIMIT`]
/// characters.
pub fn fits_first_column(markdown: &str) -> bool {
    markdown.matches('`').count() <= 2
        && visible_text(markdown).split_whitespace().all(|word| word.chars().count() <= FIRST_COLUMN_WORD_LIMIT)
}

/// The cells of one Markdown table row. A `|` inside a code span or escaped
/// as `\|` stays in its cell.
fn table_cells(line: &str) -> Vec<String> {
    let inner = line.trim();
    let inner = inner.strip_prefix('|').unwrap_or(inner);
    let inner = if inner.ends_with('|') && !inner.ends_with("\\|") { &inner[..inner.len() - 1] } else { inner };
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut code = false;
    let mut chars = inner.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '`' => {
                code = !code;
                cell.push(character);
            }
            '\\' if chars.peek() == Some(&'|') => {
                cell.push_str("\\|");
                chars.next();
            }
            '|' if !code => cells.push(std::mem::take(&mut cell).trim().to_string()),
            _ => cell.push(character),
        }
    }
    cells.push(cell.trim().to_string());
    cells
}

fn is_table_rule(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('|') && line.contains("---") && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// Markdown with every table made to fit a phone. A table keeps two
/// columns; the cells after the second join the second, each after its
/// heading, such as `Basis: model.` Then [`name_table`] keeps the table, or
/// makes it a list when a name or a text is too long.
pub fn fit_tables(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let starts_table =
            line.trim_start().starts_with('|') && lines.get(index + 1).is_some_and(|next| is_table_rule(next));
        if !starts_table {
            out.push(line.to_string());
            index += 1;
            continue;
        }
        let headings = table_cells(line);
        let mut rows = Vec::new();
        index += 2;
        while index < lines.len() && lines[index].trim_start().starts_with('|') {
            let cells = table_cells(lines[index]);
            let mut text = cells.get(1).cloned().unwrap_or_default();
            for (column, cell) in cells.iter().enumerate().skip(2) {
                if cell.is_empty() || cell == "—" {
                    continue;
                }
                let heading = headings.get(column).map(String::as_str).unwrap_or("");
                let added = format!("{heading}: {}", sentence(cell));
                text = if text.is_empty() { added } else { format!("{} {added}", sentence(&text)) };
            }
            rows.push((cells.first().cloned().unwrap_or_default(), text));
            index += 1;
        }
        let heading = |column: usize| headings.get(column).map(String::as_str).unwrap_or("");
        out.extend(name_table(heading(0), heading(1), &rows));
    }
    out.join("\n")
}

/// Rows of a name and its text, as a two-column table, or as a list when a
/// name is too long for the first column or a text too long for a cell. Both
/// cells are Markdown that is already escaped for a cell.
pub fn name_table(name_heading: &str, text_heading: &str, rows: &[(String, String)]) -> Vec<String> {
    if fits_table(rows) {
        let mut lines = vec![format!("| {name_heading} | {text_heading} |"), "| --- | --- |".to_string()];
        lines.extend(rows.iter().map(|(name, text)| format!("| {name} | {text} |")));
        lines
    } else {
        name_list(rows)
    }
}

/// True when a last-column cell fits a phone: it shows at most
/// [`CELL_LIMIT`] characters, and no word outside code is longer than
/// [`LAST_COLUMN_WORD_LIMIT`] characters.
pub fn fits_last_column(markdown: &str) -> bool {
    let prose: String = markdown.split('`').step_by(2).collect::<Vec<_>>().join(" ");
    visible_text(markdown).chars().count() <= CELL_LIMIT
        && visible_text(&prose).split_whitespace().all(|word| word.chars().count() <= LAST_COLUMN_WORD_LIMIT)
}

/// True when rows of a name and its text fit a two-column table on a phone.
/// A page with several such tables can ask once for all of them, so that
/// they all keep one layout.
pub fn fits_table(rows: &[(String, String)]) -> bool {
    rows.iter().all(|(name, text)| fits_first_column(name) && fits_last_column(text))
}

/// Rows of a name and its text as a list: the name, a colon, and the text.
pub fn name_list(rows: &[(String, String)]) -> Vec<String> {
    rows.iter().map(|(name, text)| format!("- {name}: {}", text.replace("\\|", "|"))).collect()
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
    fn long_names_and_long_text_make_a_list() {
        let short = vec![("`--file <path>`".to_string(), "Use another file.".to_string())];
        assert_eq!(
            name_table("Option", "What it does", &short),
            ["| Option | What it does |", "| --- | --- |", "| `--file <path>` | Use another file. |"]
        );
        let long = vec![("`--confirm-revision-align <id>`".to_string(), "A \\| B.".to_string())];
        assert_eq!(name_table("Option", "What it does", &long), ["- `--confirm-revision-align <id>`: A | B."]);
        assert_eq!(visible_text("[`body_size`](/a#b) and **c** \\|"), "body_size and c |");
        assert!(!fits_first_column("`start_at`, `end_at`"));
        assert!(!fits_last_column("A reference such as athleticstandard:&lt;database_id&gt;/&lt;record_id&gt;."));
        assert!(fits_last_column("A reference such as `athleticstandard:<database_id>/<record_id>`."));
    }

    #[test]
    fn tables_keep_two_columns() {
        let text = "Intro:\n\n| `operation` | What it does | Basis |\n|---|---|---|\n| `best` | The highest `a\\|b` | `model` |\n\nAfter.";
        assert_eq!(
            fit_tables(text),
            "Intro:\n\n| `operation` | What it does |\n| --- | --- |\n| `best` | The highest `a\\|b`. Basis: `model`. |\n\nAfter."
        );
        let grouped = "| Field | Meaning |\n|---|---|\n| `start_at`, `end_at` | UTC instants. |";
        assert_eq!(fit_tables(grouped), "- `start_at`, `end_at`: UTC instants.");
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
