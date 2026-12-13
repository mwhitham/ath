//! The host pages in docs/developers/host/ agree with the host.

use std::path::{Path, PathBuf};

use ath_host::config::{Config, Limits, StorageConfig};
use serde_json::Value;

/// The title of a code block that holds a whole configuration file.
const WHOLE_FILE: &str = "ath-host.json";
/// The title of a code block that holds some top-level fields of one.
const PART_OF_FILE: &str = "Part of ath-host.json";

/// Field names that only a host configuration uses.
const CONFIGURATION_FIELDS: &[&str] = &[
    "\"data_directory\"",
    "\"sign_in\"",
    "\"url_template\"",
    "\"provision\"",
    "\"access_key_env\"",
    "\"jwks_uri\"",
    "\"allowed_clients\"",
    "\"service_clients\"",
];

struct JsonBlock {
    page: String,
    title: String,
    text: String,
}

/// The pages in docs/developers/host/, in name order.
fn host_pages() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/developers/host");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", folder.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "mdx"))
        .collect();
    pages.sort();
    pages
}

/// Every JSON code block on the host pages, with the title written after `json`.
fn json_blocks() -> Vec<JsonBlock> {
    let mut blocks = Vec::new();
    for page in host_pages() {
        let name = page.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&page).unwrap();
        let mut open: Option<(String, Vec<&str>)> = None;
        for line in text.lines() {
            let trimmed = line.trim();
            match &mut open {
                None => {
                    if let Some(title) = trimmed.strip_prefix("```json") {
                        open = Some((title.trim().to_string(), Vec::new()));
                    }
                }
                Some((title, lines)) => {
                    if trimmed == "```" {
                        blocks.push(JsonBlock { page: name.clone(), title: title.clone(), text: lines.join("\n") });
                        open = None;
                    } else {
                        lines.push(line);
                    }
                }
            }
        }
        assert!(open.is_none(), "{name}: a JSON code block is not closed");
    }
    blocks
}

fn read_configuration(folder: &Path, name: &str, value: &Value) -> Result<Config, String> {
    let path = folder.join(name);
    std::fs::write(&path, serde_json::to_string_pretty(value).unwrap()).unwrap();
    Config::read(&path)
}

/// Every configuration example on the host setup pages is a file the host accepts.
/// A whole file is read as it is. A part is laid over the first whole folder-mode
/// file, field by field, and the result is read.
#[test]
fn the_host_pages_configuration_examples_are_valid_configurations() {
    let blocks = json_blocks();
    let folder = std::env::temp_dir().join(format!("ath-host-pages-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut kinds = Vec::new();
    let mut base: Option<Value> = None;
    for (index, block) in blocks.iter().enumerate().filter(|(_, block)| block.title == WHOLE_FILE) {
        let value: Value = serde_json::from_str(&block.text)
            .unwrap_or_else(|error| panic!("{}: an {WHOLE_FILE} example is not JSON: {error}", block.page));
        let config = read_configuration(&folder, &format!("whole-{index}.json"), &value)
            .unwrap_or_else(|error| panic!("{}: {error}", block.page));
        let kind = match config.storage {
            StorageConfig::Directory => "directory",
            StorageConfig::Libsql { .. } => "libsql",
            StorageConfig::LocalServer { .. } => "local_server",
        };
        assert_ne!(kind, "local_server", "{}: local_server is for the tests only", block.page);
        if kind == "directory" && base.is_none() {
            base = Some(value.clone());
        }
        kinds.push(kind);
        if value.get("limits").is_some() {
            // The pages present the limits an example spells out as the defaults.
            let defaults = Limits::default();
            assert_eq!(config.limits.body_bytes, defaults.body_bytes, "{}", block.page);
            assert_eq!(config.limits.page_size, defaults.page_size, "{}", block.page);
            assert_eq!(config.limits.working_copy_idle_seconds, defaults.working_copy_idle_seconds, "{}", block.page);
        }
    }
    assert!(kinds.contains(&"directory"), "the pages show a whole folder-mode file");
    assert!(kinds.contains(&"libsql"), "the pages show a whole libSQL file");
    let base = base.unwrap();
    let mut parts = 0;
    for (index, block) in blocks.iter().enumerate().filter(|(_, block)| block.title == PART_OF_FILE) {
        let part: Value = serde_json::from_str(&block.text)
            .unwrap_or_else(|error| panic!("{}: a part of {WHOLE_FILE} is not JSON: {error}", block.page));
        let fields = part.as_object().unwrap_or_else(|| panic!("{}: a part must be a JSON object", block.page));
        let mut whole = base.clone();
        for (field, value) in fields {
            whole[field] = value.clone();
        }
        read_configuration(&folder, &format!("part-{index}.json"), &whole)
            .unwrap_or_else(|error| panic!("{}: a part of {WHOLE_FILE}: {error}", block.page));
        parts += 1;
    }
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(parts > 0, "the sign-in pages show parts of the file");
}

/// A JSON block that holds configuration fields carries one of the two titles, so
/// the test above reads it.
#[test]
fn every_configuration_example_on_the_host_pages_is_checked() {
    for block in json_blocks() {
        if CONFIGURATION_FIELDS.iter().any(|field| block.text.contains(field)) {
            assert!(
                block.title == WHOLE_FILE || block.title == PART_OF_FILE,
                "{}: a configuration example must be titled `{WHOLE_FILE}` or `{PART_OF_FILE}`, not `{}`",
                block.page,
                block.title
            );
        }
    }
}

/// Section 7 of the guide lists every operation the host serves (D266).
#[test]
fn the_hosting_guide_lists_every_operation() {
    let guide = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/hosting.md")).unwrap();
    for route in ath_host::operations::routes() {
        let start = format!("`{} {}", route.operation.method, route.operation.path);
        let listed = guide
            .match_indices(&start)
            .any(|(index, _)| matches!(guide[index + start.len()..].chars().next(), Some('`') | Some('?')));
        assert!(listed, "docs/hosting.md does not list {start}`");
    }
}
