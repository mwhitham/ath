//! Checks for the docs site in `docs/` (D364, D365).
//!
//! ```sh
//! cargo test --test docs_site
//! ```
//!
//! `docs/` is the Mintlify docs root, and `docs/docs.json` holds its settings.
//! A published page is every `.md` and `.mdx` file under `docs/`, except
//! `docs/snippets/`, the files `docs/.mintignore` names, and the files
//! Mintlify always skips. Each test lists every file that breaks its rule:
//!
//! - every page the menu names exists, and every published page is in the menu;
//! - every published page has a title and a description of 160 characters or
//!   fewer, and does not repeat the title as a `# ` heading;
//! - every top-level `ath` command has a page in the menu and a notes file;
//! - every address of the earlier guides is a page or a redirect to one;
//! - no page outside `docs/project/` links into `build-history/` or names a
//!   decision number.
//!
//! The writing rules are in `docs/project/contribute/writing-docs.mdx`. Vale
//! checks the words (`.vale.ini`), and Mintlify checks links and the build.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The longest page description, in characters.
const DESCRIPTION_LIMIT: usize = 160;

/// The addresses of the earlier hand-written guides, served at `ath.fit/docs`.
/// `/` is the front page. Each one must stay a page or redirect to one, so
/// links and search results that point at them keep working.
const OLD_ADDRESSES: &[&str] = &[
    "/",
    "/record",
    "/agents",
    "/init",
    "/skill",
    "/migrate",
    "/repair",
    "/update",
    "/key",
    "/models",
    "/import",
    "/pull",
    "/conflicts",
    "/export",
    "/host",
    "/log",
    "/link",
    "/correct",
    "/delete",
    "/erase",
    "/stats",
    "/series",
    "/recordings",
    "/check",
    "/records",
    "/lookup",
    "/apply",
    "/calculate",
    "/predict",
    "/grade",
    "/backtest",
    "/share",
    "/commands",
    "/releases",
];

/// Folders Mintlify never publishes, whatever `.mintignore` says.
const ALWAYS_SKIPPED_FOLDERS: &[&str] = &["node_modules"];

/// Files Mintlify never publishes, in any folder.
const ALWAYS_SKIPPED_FILES: &[&str] = &["README.md", "LICENSE.md", "CHANGELOG.md", "CONTRIBUTING.md"];

fn docs_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn settings() -> Value {
    let path = docs_root().join("docs.json");
    serde_json::from_str(&read(&path)).unwrap_or_else(|error| panic!("{} is not JSON: {error}", path.display()))
}

/// Fail with every problem, one per line.
fn report(problems: &[String], heading: &str) {
    assert!(problems.is_empty(), "{heading} ({} found):\n  {}\n", problems.len(), problems.join("\n  "));
}

// ---------------------------------------------------------------------------
// The menu
// ---------------------------------------------------------------------------

/// Every page the menu names, as a path below `docs/` without its extension,
/// such as `cli/pull`. Tabs, anchors, dropdowns, groups, and nested groups
/// all hold their pages in `pages` lists, and a group may name a `root` page.
fn navigation_pages(settings: &Value) -> Vec<String> {
    fn walk(value: &Value, pages: &mut Vec<String>) {
        match value {
            Value::Object(object) => {
                for (key, child) in object {
                    match (key.as_str(), child) {
                        ("pages", Value::Array(items)) => {
                            for item in items {
                                match item {
                                    Value::String(page) => pages.push(page.trim_start_matches('/').to_string()),
                                    other => walk(other, pages),
                                }
                            }
                        }
                        ("root", Value::String(page)) => pages.push(page.trim_start_matches('/').to_string()),
                        _ => walk(child, pages),
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|item| walk(item, pages)),
            _ => {}
        }
    }
    let navigation = settings.get("navigation").expect("docs/docs.json has no navigation");
    let mut pages = Vec::new();
    walk(navigation, &mut pages);
    pages
}

/// The `redirects` entries of `docs/docs.json`, as (source, destination).
fn redirects(settings: &Value) -> Vec<(String, String)> {
    let Some(entries) = settings.get("redirects") else {
        return Vec::new();
    };
    let entries = entries.as_array().expect("redirects in docs/docs.json is not a list");
    entries
        .iter()
        .map(|entry| {
            let field = |name: &str| {
                entry
                    .get(name)
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| panic!("a redirect in docs/docs.json has no {name}: {entry}"))
                    .to_string()
            };
            (field("source"), field("destination"))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Published pages
// ---------------------------------------------------------------------------

/// One line of `.mintignore`, which uses `.gitignore` patterns.
struct IgnoreRule {
    pattern: String,
    negated: bool,
    folder_only: bool,
    anchored: bool,
}

fn ignore_rules() -> Vec<IgnoreRule> {
    let path = docs_root().join(".mintignore");
    if !path.exists() {
        return Vec::new();
    }
    read(&path)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (negated, line) = match line.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let folder_only = line.ends_with('/');
            let line = line.trim_end_matches('/');
            let anchored = line.contains('/');
            IgnoreRule { pattern: line.trim_start_matches('/').to_string(), negated, folder_only, anchored }
        })
        .collect()
}

impl IgnoreRule {
    /// True when the rule names this file or a folder that holds it.
    fn matches(&self, relative: &str) -> bool {
        let parts: Vec<&str> = relative.split('/').collect();
        (1..=parts.len()).any(|count| {
            let is_folder = count < parts.len();
            if self.folder_only && !is_folder {
                return false;
            }
            if self.anchored {
                glob(&self.pattern, &parts[..count].join("/"))
            } else {
                glob(&self.pattern, parts[count - 1])
            }
        })
    }
}

/// A `.gitignore` glob: `*` and `?` stay within one folder name, `**` crosses
/// folders, and `**/` also matches no folder at all.
fn glob(pattern: &str, text: &str) -> bool {
    fn inner(pattern: &[u8], text: &[u8]) -> bool {
        match pattern {
            [] => text.is_empty(),
            [b'*', b'*', b'/', rest @ ..] => {
                (0..=text.len()).any(|start| (start == 0 || text[start - 1] == b'/') && inner(rest, &text[start..]))
            }
            [b'*', b'*', rest @ ..] => (0..=text.len()).any(|start| inner(rest, &text[start..])),
            [b'*', rest @ ..] => {
                let limit = text.iter().position(|&byte| byte == b'/').unwrap_or(text.len());
                (0..=limit).any(|start| inner(rest, &text[start..]))
            }
            [b'?', rest @ ..] => matches!(text, [first, tail @ ..] if *first != b'/' && inner(rest, tail)),
            [expected, rest @ ..] => matches!(text, [first, tail @ ..] if first == expected && inner(rest, tail)),
        }
    }
    inner(pattern.as_bytes(), text.as_bytes())
}

/// Every `.md` and `.mdx` file under `docs/`, as a path below `docs/` with
/// forward slashes, sorted.
fn markdown_files() -> Vec<String> {
    fn walk(root: &Path, folder: &Path, files: &mut Vec<String>) {
        let entries = fs::read_dir(folder).unwrap_or_else(|error| panic!("cannot list {}: {error}", folder.display()));
        for entry in entries {
            let path = entry.expect("a folder entry").path();
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            if path.is_dir() {
                if !name.starts_with('.') && !ALWAYS_SKIPPED_FOLDERS.contains(&name) {
                    walk(root, &path, files);
                }
            } else if name.ends_with(".md") || name.ends_with(".mdx") {
                let relative = path.strip_prefix(root).expect("a path below docs/");
                let parts: Vec<&str> = relative.iter().map(|part| part.to_str().expect("a UTF-8 path")).collect();
                files.push(parts.join("/"));
            }
        }
    }
    let root = docs_root();
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files.sort();
    files
}

fn is_snippet(relative: &str) -> bool {
    relative.starts_with("snippets/")
}

/// The published pages, as paths below `docs/` with their extension.
fn published_pages() -> Vec<String> {
    let rules = ignore_rules();
    markdown_files()
        .into_iter()
        .filter(|relative| !is_snippet(relative))
        .filter(|relative| {
            let name = relative.rsplit('/').next().unwrap_or(relative);
            !ALWAYS_SKIPPED_FILES.contains(&name)
        })
        .filter(|relative| {
            let mut ignored = false;
            for rule in &rules {
                if rule.matches(relative) {
                    ignored = !rule.negated;
                }
            }
            !ignored
        })
        .collect()
}

/// A page path as the menu writes it: no `.md` or `.mdx`.
fn page_name(relative: &str) -> &str {
    relative.strip_suffix(".mdx").or_else(|| relative.strip_suffix(".md")).unwrap_or(relative)
}

// ---------------------------------------------------------------------------
// Front matter
// ---------------------------------------------------------------------------

struct FrontMatter {
    title: Option<String>,
    description: Option<String>,
}

/// Split a page into its YAML front matter and its body. `None` when the
/// page does not start with a `---` line, or the block is never closed.
fn split_front_matter(text: &str) -> Option<(Vec<&str>, Vec<&str>)> {
    let mut lines = text.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let mut front = Vec::new();
    for line in lines.by_ref() {
        if line.trim_end() == "---" {
            return Some((front, lines.collect()));
        }
        front.push(line);
    }
    None
}

/// The top-level `title` and `description`, read from the forms pages use:
/// a plain value, a double- or single-quoted value, or a `>` or `|` block.
fn read_front_matter(lines: &[&str]) -> FrontMatter {
    let field = |name: &str| -> Option<String> {
        let prefix = format!("{name}:");
        let index = lines.iter().position(|line| line.starts_with(&prefix))?;
        let value = lines[index][prefix.len()..].trim();
        let value = if value.is_empty() || value.starts_with('>') || value.starts_with('|') {
            let block: Vec<&str> = lines[index + 1..]
                .iter()
                .take_while(|line| line.starts_with(' ') || line.starts_with('\t') || line.trim().is_empty())
                .map(|line| line.trim())
                .filter(|line| !line.is_empty())
                .collect();
            block.join(" ")
        } else if let Some(inner) = value.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
            inner.replace("\\\"", "\"").replace("\\\\", "\\")
        } else if let Some(inner) = value.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')) {
            inner.replace("''", "'")
        } else {
            value.to_string()
        };
        Some(value).filter(|value| !value.is_empty())
    };
    FrontMatter { title: field("title"), description: field("description") }
}

/// The first line of the body that a reader sees: not blank, not an
/// `import` or `export` line, and not a one-line `{/* comment */}`.
fn first_body_line<'a>(body: &[&'a str]) -> Option<&'a str> {
    body.iter().copied().find(|line| {
        let line = line.trim();
        !(line.is_empty()
            || line.starts_with("import ")
            || line.starts_with("export ")
            || (line.starts_with("{/*") && line.ends_with("*/}")))
    })
}

// ---------------------------------------------------------------------------
// Decision numbers
// ---------------------------------------------------------------------------

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Every match of `\bD[0-9]{1,3}\b` in the line.
fn decision_numbers(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for (start, character) in line.char_indices() {
        if character != 'D' {
            continue;
        }
        if line[..start].chars().next_back().is_some_and(is_word_character) {
            continue;
        }
        let digits = line[start + 1..].chars().take_while(char::is_ascii_digit).count();
        if !(1..=3).contains(&digits) {
            continue;
        }
        let end = start + 1 + digits;
        if line[end..].chars().next().is_some_and(is_word_character) {
            continue;
        }
        found.push(&line[start..end]);
    }
    found
}

// ---------------------------------------------------------------------------
// The checks
// ---------------------------------------------------------------------------

#[test]
fn every_page_in_the_menu_exists() {
    let published: BTreeSet<String> = published_pages().iter().map(|page| page_name(page).to_string()).collect();
    let problems: Vec<String> = navigation_pages(&settings())
        .into_iter()
        .filter(|page| !published.contains(page))
        .map(|page| format!("{page}: no published docs/{page}.mdx or docs/{page}.md"))
        .collect();
    report(&problems, "Pages named in the docs/docs.json navigation that do not exist");
}

#[test]
fn every_published_page_is_in_the_menu() {
    let navigation: BTreeSet<String> = navigation_pages(&settings()).into_iter().collect();
    let problems: Vec<String> = published_pages()
        .into_iter()
        .filter(|page| !navigation.contains(page_name(page)))
        .map(|page| format!("docs/{page}: add \"{}\" to the navigation in docs/docs.json", page_name(&page)))
        .collect();
    report(
        &problems,
        "Published pages missing from the docs/docs.json navigation (add them, or list them in docs/.mintignore)",
    );
}

#[test]
fn every_published_page_has_a_title_and_a_short_description() {
    let root = docs_root();
    let mut problems = Vec::new();
    for page in published_pages() {
        let text = read(&root.join(&page));
        let Some((front, body)) = split_front_matter(&text) else {
            problems.push(format!("docs/{page}: does not start with YAML front matter between --- lines"));
            continue;
        };
        let front = read_front_matter(&front);
        if front.title.is_none() {
            problems.push(format!("docs/{page}: the front matter has no title"));
        }
        match front.description {
            None => problems.push(format!("docs/{page}: the front matter has no description")),
            Some(description) => {
                let length = description.chars().count();
                if length > DESCRIPTION_LIMIT {
                    problems.push(format!(
                        "docs/{page}: the description is {length} characters; the limit is {DESCRIPTION_LIMIT}"
                    ));
                }
            }
        }
        if first_body_line(&body).is_some_and(|line| line.starts_with("# ")) {
            problems.push(format!(
                "docs/{page}: the body starts with a `# ` heading; the title comes from the front matter"
            ));
        }
    }
    report(&problems, "Published pages without a title, a description, or with a `# ` heading");
}

#[test]
fn every_command_has_a_page_in_the_menu_and_a_notes_file() {
    let root = docs_root();
    let navigation: BTreeSet<String> = navigation_pages(&settings()).into_iter().collect();
    let commands = athleticstandard::cli::spec::find(&[]).expect("the root command").subcommands;
    let mut problems = Vec::new();
    for command in commands {
        let name = command.name;
        let page = format!("cli/{name}");
        if !root.join(format!("{page}.mdx")).is_file() {
            problems.push(format!("ath {name}: docs/{page}.mdx does not exist"));
        }
        if !navigation.contains(&page) {
            problems.push(format!("ath {name}: \"{page}\" is not in the docs/docs.json navigation"));
        }
        if !root.join(format!("snippets/cli/{name}.mdx")).is_file() {
            problems.push(format!("ath {name}: the notes file docs/snippets/cli/{name}.mdx does not exist"));
        }
        if !root.join(format!("snippets/cli/what-can-go-wrong/{name}.mdx")).is_file() {
            problems.push(format!(
                "ath {name}: the notes file docs/snippets/cli/what-can-go-wrong/{name}.mdx does not exist"
            ));
        }
    }
    if !root.join("snippets/cli/index.mdx").is_file() {
        problems.push("ath: the notes file docs/snippets/cli/index.mdx does not exist".to_string());
    }
    report(&problems, "Commands without a page in the menu or a notes file");
}

#[test]
fn every_old_guide_address_still_leads_to_a_page() {
    let settings = settings();
    let navigation: BTreeSet<String> = navigation_pages(&settings).into_iter().collect();
    let redirects = redirects(&settings);
    // A path below the docs root, as the menu writes it. `/` is the front page,
    // and Mintlify serves a folder's `index` page at the folder's own address,
    // so `/cli` is the page `cli/index`.
    let as_page = |address: &str| -> String {
        let path = address.split(['#', '?']).next().unwrap_or_default().trim_matches('/');
        if path.is_empty() {
            "index".to_string()
        } else if navigation.contains(&format!("{path}/index")) {
            format!("{path}/index")
        } else {
            path.to_string()
        }
    };
    let mut problems = Vec::new();
    for &address in OLD_ADDRESSES {
        if navigation.contains(&as_page(address)) {
            continue;
        }
        match redirects.iter().find(|(source, _)| source == address) {
            None => {
                problems.push(format!("{address}: not a page in the navigation, and no redirect has it as its source"))
            }
            Some((_, destination)) => {
                let external = destination.starts_with("https://") || destination.starts_with("http://");
                if !external && !navigation.contains(&as_page(destination)) {
                    problems
                        .push(format!("{address}: redirects to {destination}, which is not a page in the navigation"));
                }
            }
        }
    }
    report(&problems, "Addresses of the earlier guides that lead nowhere");
}

#[test]
fn pages_outside_the_project_tab_name_no_decisions() {
    let root = docs_root();
    // Snippets are shown inside published pages, so they follow the same rule.
    let snippets = markdown_files().into_iter().filter(|file| is_snippet(file));
    let pages = published_pages().into_iter().chain(snippets).filter(|page| !page.starts_with("project/"));
    let mut problems = Vec::new();
    for page in pages {
        for (index, line) in read(&root.join(&page)).lines().enumerate() {
            let number = index + 1;
            if line.contains("build-history/") {
                problems.push(format!("docs/{page}:{number}: links into build-history/"));
            }
            let decisions = decision_numbers(line);
            if !decisions.is_empty() {
                problems.push(format!("docs/{page}:{number}: names decision {}", decisions.join(", ")));
            }
        }
    }
    report(&problems, "Pages outside docs/project/ that link into build-history/ or name a decision number");
}

// ---------------------------------------------------------------------------
// The helpers' own rules
// ---------------------------------------------------------------------------

#[test]
fn ignore_patterns_follow_gitignore() {
    let rule = |line: &str| {
        let folder_only = line.ends_with('/');
        let line = line.trim_end_matches('/');
        IgnoreRule {
            pattern: line.trim_start_matches('/').to_string(),
            negated: false,
            folder_only,
            anchored: line.contains('/'),
        }
    };
    assert!(rule("templates/").matches("templates/coaching-skill/SKILL.template.md"));
    assert!(rule("templates/").matches("guides/templates/page.mdx"));
    assert!(!rule("templates/").matches("templates.mdx"));
    assert!(rule("/templates/").matches("templates/page.mdx"));
    assert!(!rule("/templates/").matches("guides/templates/page.mdx"));
    assert!(rule("*.draft.mdx").matches("guides/page.draft.mdx"));
    assert!(!rule("guides/*.mdx").matches("guides/add-data/page.mdx"));
    assert!(rule("guides/**/*.mdx").matches("guides/add-data/page.mdx"));
    assert!(rule("**/internal/**").matches("internal/page.mdx"));
    assert!(rule("**/internal/**").matches("guides/internal/page.mdx"));
}

#[test]
fn decision_numbers_match_whole_words_only() {
    assert_eq!(decision_numbers("See D24 and (D365)."), vec!["D24", "D365"]);
    assert!(decision_numbers("D1234 DD24 AD24 D24a D 24 D").is_empty());
}

#[test]
fn front_matter_values_are_read_in_each_form() {
    let lines = ["title: \"Say \\\"hi\\\"\"", "description: >", "  One sentence", "  over two lines.", "keywords: []"];
    let front = read_front_matter(&lines);
    assert_eq!(front.title.as_deref(), Some("Say \"hi\""));
    assert_eq!(front.description.as_deref(), Some("One sentence over two lines."));
    let lines = ["title: 'It''s here'", "description:"];
    let front = read_front_matter(&lines);
    assert_eq!(front.title.as_deref(), Some("It's here"));
    assert_eq!(front.description, None);
}
