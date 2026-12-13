//! The app guides show the example apps' code, unchanged (D329, D333).
//!
//! The guides are pages of the docs site, under `docs/developers/mobile/`. A code
//! sample in a guide follows a marker line. `{/* example: <path>#<name> */}` names
//! a region of an example file, by its path from the repository root, between
//! `// guide: <name>` and `// end guide` (or the same words in an XML comment).
//! The sample must be that region with its shared indent removed. `{/* names the
//! version */}` marks an install sample, which must name the library's version.
//! Every Swift, Kotlin, and XML sample has one of the two markers, and every
//! region is in a guide. A sample may be indented, such as inside a `<Steps>`
//! block; the fence's indent is removed from each line. The examples themselves
//! are built and tested by mobile/scripts/.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The overview page, which names both install lines.
const OVERVIEW: &str = "docs/developers/mobile/what-the-phone-library-includes.mdx";

const GUIDES: &[&str] = &[
    OVERVIEW,
    "docs/developers/mobile/iphone/add-the-package.mdx",
    "docs/developers/mobile/iphone/open-a-file-the-person-picks.mdx",
    "docs/developers/mobile/iphone/read-and-write-records.mdx",
    "docs/developers/mobile/iphone/run-calculations.mdx",
    "docs/developers/mobile/iphone/sign-in-to-a-host.mdx",
    "docs/developers/mobile/android/add-the-library.mdx",
    "docs/developers/mobile/android/open-a-file-the-person-picks.mdx",
    "docs/developers/mobile/android/read-and-write-records.mdx",
    "docs/developers/mobile/android/run-calculations.mdx",
    "docs/developers/mobile/android/sign-in-to-a-host.mdx",
];
const EXAMPLE_FOLDERS: &[&str] = &["mobile/swift/Examples", "mobile/android/example/app"];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn start_marker(line: &str) -> Option<&str> {
    let line = line.trim();
    line.strip_prefix("// guide: ")
        .or_else(|| line.strip_prefix("<!-- guide: ").and_then(|rest| rest.strip_suffix(" -->")))
}

fn is_end_marker(line: &str) -> bool {
    matches!(line.trim(), "// end guide" | "<!-- end guide -->")
}

/// The text of a guide's marker line, `{/* text */}`, or `None` for any other line.
fn guide_marker(line: &str) -> Option<&str> {
    line.trim().strip_prefix("{/* ").and_then(|rest| rest.strip_suffix(" */}"))
}

/// The named region of an example file, with its shared indent removed.
fn region(path: &Path, name: &str) -> String {
    let text = read(path);
    let mut lines = Vec::new();
    let mut inside = false;
    let mut found = 0;
    for line in text.lines() {
        if start_marker(line) == Some(name) {
            inside = true;
            found += 1;
        } else if inside && is_end_marker(line) {
            inside = false;
        } else if inside {
            lines.push(line);
        }
    }
    assert_eq!(found, 1, "{} has {found} regions named {name}", path.display());
    assert!(!inside, "{} does not end region {name}", path.display());
    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    lines.iter().map(|line| if line.trim().is_empty() { "" } else { &line[indent..] }).collect::<Vec<_>>().join("\n")
}

/// Each fenced sample in a guide: its language, its text with the fence's indent
/// removed, and the marker text before it, if any. The language is the first
/// word after the fence, so a fence may also carry a title.
fn samples(text: &str) -> Vec<(String, String, Option<String>)> {
    let mut found = Vec::new();
    let mut lines = text.lines();
    let mut previous: Option<&str> = None;
    while let Some(line) = lines.next() {
        let indent = line.len() - line.trim_start_matches(' ').len();
        if let Some(info) = line.trim_start_matches(' ').strip_prefix("```") {
            let language = info.split_whitespace().next().unwrap_or_default().to_string();
            let body: Vec<&str> = lines
                .by_ref()
                .take_while(|line| line.trim() != "```")
                .map(|line| {
                    let leading = line.len() - line.trim_start_matches(' ').len();
                    if line.trim().is_empty() {
                        ""
                    } else {
                        &line[leading.min(indent)..]
                    }
                })
                .collect();
            let marker = previous.and_then(guide_marker).map(str::to_string);
            found.push((language, body.join("\n"), marker));
            previous = None;
        } else if !line.trim().is_empty() {
            previous = Some(line);
        }
    }
    found
}

fn regions_in(folder: &Path, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if name != "build" && !name.starts_with('.') {
                regions_in(&path, found);
            }
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let relative = path.strip_prefix(repository()).unwrap().to_string_lossy().replace('\\', "/");
        for line in text.lines() {
            if let Some(region) = start_marker(line) {
                found.insert(format!("{relative}#{region}"));
            }
        }
    }
}

#[test]
fn every_guide_sample_is_the_example_code() {
    let version = athleticstandard_mobile::library_version();
    let mut used = BTreeSet::new();
    let mut failures = Vec::new();
    for guide in GUIDES {
        for (language, body, marker) in samples(&read(&repository().join(guide))) {
            let marker = marker.unwrap_or_default();
            if let Some(reference) = marker.strip_prefix("example: ") {
                let (file, name) = reference.split_once('#').unwrap();
                used.insert(format!("{file}#{name}"));
                let expected = region(&repository().join(file), name);
                if body != expected {
                    failures.push(format!("{guide}: the sample {reference} differs from the example:\n{expected}"));
                }
            } else if marker == "names the version" {
                if !body.contains(&version) {
                    failures.push(format!("{guide}: an install sample does not name {version}:\n{body}"));
                }
            } else if matches!(language.as_str(), "swift" | "kotlin" | "xml") {
                failures.push(format!("{guide}: a {language} sample has no marker:\n{body}"));
            }
        }
    }
    let mut regions = BTreeSet::new();
    for folder in EXAMPLE_FOLDERS {
        regions_in(&repository().join(folder), &mut regions);
    }
    for region in regions.difference(&used) {
        failures.push(format!("no guide shows the example region {region}"));
    }
    assert!(used.len() >= 30, "the guides show only {} regions", used.len());
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Every Android install line names the library's version. The Android library
/// was never published at 3.2.0, so a line left at an older version would fail
/// to resolve (D367).
#[test]
fn every_android_install_line_names_the_library_version() {
    let version = athleticstandard_mobile::library_version();
    let coordinate = "ai.athleticstandard:athleticstandard:";
    let mut failures = Vec::new();
    let files = [
        "README.md",
        "mobile/README.md",
        "mobile/android/README.md",
        "mobile/android/example/README.md",
        "mobile/android/example/app/build.gradle.kts",
    ];
    for file in files.iter().chain(GUIDES) {
        let text = read(&repository().join(file));
        for (index, _) in text.match_indices(coordinate) {
            let after = &text[index + coordinate.len()..];
            let named: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            let named = named.trim_end_matches('.');
            // The example app's build file names a Gradle property, not a number.
            if !named.is_empty() && named != version {
                failures.push(format!("{file} installs {coordinate}{named}, not {version}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_overview_names_the_android_coordinate_and_version() {
    let version = athleticstandard_mobile::library_version();
    let overview = read(&repository().join(OVERVIEW));
    assert!(
        overview.contains(&format!("ai.athleticstandard:athleticstandard:{version}")),
        "{OVERVIEW} names another Android version"
    );
}

#[test]
fn samples_keep_their_language_and_lose_the_fence_indent() {
    let page = "Text.\n\n    {/* example: a.swift#one */}\n    ```swift Records.swift\n    let a = 1\n\n      let b = 2\n    ```\n";
    let found = samples(page);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "swift");
    assert_eq!(found[0].1, "let a = 1\n\n  let b = 2");
    assert_eq!(found[0].2.as_deref(), Some("example: a.swift#one"));
}
