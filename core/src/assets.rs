//! The shipped skills, compiled into the core (D312).
//!
//! `core/build.rs` embeds every file under `skills/`. Calculations read their
//! shipped text from here on every platform. The desktop crate adds the
//! installed copies in a working directory and the mapping files.

use std::collections::BTreeMap;

/// One file compiled into the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmbeddedFile {
    /// The path below `skills/` or `mappings/`, with `/` separators.
    pub path: &'static str,
    /// The file's contents.
    pub bytes: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/embedded_skills.rs"));

/// Every shipped file under `skills/`, sorted by path.
pub fn skill_files() -> &'static [EmbeddedFile] {
    SKILL_FILES
}

/// The shipped text of `skills/<name>/SKILL.md`. Installed copies are not read.
pub fn shipped_calculation(name: &str) -> Option<&'static str> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    let wanted = format!("{name}/SKILL.md");
    find_text(SKILL_FILES, &wanted)
}

/// The skill name `ath apply` reads from its argument: a trailing `.md` and
/// any leading folders are dropped.
pub fn calculation_name(name: &str) -> &str {
    let name = name.strip_suffix(".md").unwrap_or(name);
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// The shipped text of a calculation skill named as `ath apply` names it, or
/// the desktop refusal.
pub fn resolve_shipped_calculation(name: &str) -> crate::Result<&'static str> {
    let skill_name = calculation_name(name);
    shipped_calculation(skill_name)
        .ok_or_else(|| crate::Error::not_found(format!("no calculation skill named {skill_name}")))
}

/// The text of a file in a sorted table of embedded files.
pub fn find_text(files: &'static [EmbeddedFile], path: &str) -> Option<&'static str> {
    files
        .binary_search_by(|file| file.path.cmp(path))
        .ok()
        .and_then(|index| std::str::from_utf8(files[index].bytes).ok())
}

/// The names of the shipped calculation skills: each `SKILL.md` that holds an
/// `ath-calculation` block, sorted.
pub fn shipped_calculation_names() -> Vec<&'static str> {
    SKILL_FILES
        .iter()
        .filter(|file| file.path.ends_with("/SKILL.md"))
        .filter(|file| std::str::from_utf8(file.bytes).is_ok_and(|text| text.contains("```ath-calculation")))
        .filter_map(|file| file.path.strip_suffix("/SKILL.md"))
        .collect()
}

/// A frontmatter value: text, or one nested level of `key: value` pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrontmatterValue {
    /// A `key: value` line's value, with one pair of surrounding quotes removed.
    Text(String),
    /// The indented `key: value` pairs under a key that has no value of its own.
    Map(BTreeMap<String, String>),
}

/// The frontmatter of a `SKILL.md`: top-level `key: value` pairs and one
/// nested level. Text without a leading `---` block has none.
pub fn read_frontmatter(text: &str) -> BTreeMap<String, FrontmatterValue> {
    let mut out = BTreeMap::new();
    let Some(block) = frontmatter_block(text) else {
        return out;
    };
    let mut nested: Option<String> = None;
    for raw in split_lines(block) {
        if raw.trim().is_empty() {
            continue;
        }
        let indented = raw.starts_with(char::is_whitespace);
        let Some((key, value)) = key_value(raw) else {
            continue;
        };
        match (&nested, indented) {
            (Some(parent), true) => {
                if let Some(FrontmatterValue::Map(map)) = out.get_mut(parent) {
                    map.insert(key.to_string(), unquote(value));
                }
            }
            _ if value.is_empty() => {
                out.insert(key.to_string(), FrontmatterValue::Map(BTreeMap::new()));
                nested = Some(key.to_string());
            }
            _ => {
                nested = None;
                out.insert(key.to_string(), FrontmatterValue::Text(unquote(value)));
            }
        }
    }
    out
}

/// `/^---\r?\n([\s\S]*?)\r?\n---/`: the text between the opening `---` line
/// and the first later line that starts with `---`.
fn frontmatter_block(text: &str) -> Option<&str> {
    let start = if text.starts_with("---\r\n") {
        5
    } else if text.starts_with("---\n") {
        4
    } else {
        return None;
    };
    let rest = &text[start..];
    let mut index = 0;
    while index <= rest.len() {
        let tail = &rest[index..];
        if tail.starts_with("\r\n---") || tail.starts_with("\n---") {
            return Some(&rest[..index]);
        }
        index += tail.chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// `text.split(/\r?\n/)`.
fn split_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line))
}

/// `/^\s*([A-Za-z_][\w-]*):\s*(.*)$/`.
fn key_value(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    let mut chars = trimmed.char_indices();
    let (_, first) = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let mut end = first.len_utf8();
    for (index, character) in chars {
        if character.is_ascii_alphanumeric() || character == '_' || character == '-' {
            end = index + character.len_utf8();
        } else {
            break;
        }
    }
    let rest = trimmed[end..].strip_prefix(':')?;
    let value = rest.trim_start();
    if value.contains('\r') || value.contains('\u{2028}') || value.contains('\u{2029}') {
        return None;
    }
    Some((&trimmed[..end], value))
}

/// Trim, then remove one pair of matching surrounding quotes.
fn unquote(value: &str) -> String {
    let value = value.trim();
    let quoted = value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\'')));
    if quoted {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}
