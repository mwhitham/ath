//! The app guides show the example apps' code, unchanged (D329, D333).
//!
//! A code sample in a guide follows a marker line. `<!-- example: <path>#<name> -->`
//! names a region of an example file, between `// guide: <name>` and
//! `// end guide` (or the same words in an XML comment). The sample must be that
//! region with its shared indent removed. `<!-- names the version -->` marks an
//! install sample, which must name the library's version. Every Swift, Kotlin, and
//! XML sample has one of the two markers, and every region is in a guide. The
//! examples themselves are built and tested by mobile/scripts/.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const GUIDES: &[&str] = &["mobile/swift/README.md", "mobile/android/README.md"];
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

/// Each fenced sample in a guide: its language, its text, and the marker line
/// before it, if any.
fn samples(text: &str) -> Vec<(String, String, Option<String>)> {
    let mut found = Vec::new();
    let mut lines = text.lines();
    let mut previous: Option<&str> = None;
    while let Some(line) = lines.next() {
        if let Some(language) = line.strip_prefix("```") {
            let body: Vec<&str> = lines.by_ref().take_while(|line| *line != "```").collect();
            let marker = previous.filter(|line| line.starts_with("<!-- ")).map(str::to_string);
            found.push((language.to_string(), body.join("\n"), marker));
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
        let path = repository().join(guide);
        let folder = path.parent().unwrap();
        for (language, body, marker) in samples(&read(&path)) {
            let marker = marker.unwrap_or_default();
            if let Some(reference) = marker.strip_prefix("<!-- example: ").and_then(|rest| rest.strip_suffix(" -->")) {
                let (file, name) = reference.split_once('#').unwrap();
                let source = folder.join(file);
                let relative = source
                    .strip_prefix(repository())
                    .map(|path| path.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                used.insert(format!("{relative}#{name}"));
                let expected = region(&source, name);
                if body != expected {
                    failures.push(format!("{guide}: the sample {reference} differs from the example:\n{expected}"));
                }
            } else if marker == "<!-- names the version -->" {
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

#[test]
fn the_overview_names_the_android_coordinate_and_version() {
    let version = athleticstandard_mobile::library_version();
    let overview = read(&repository().join("mobile/README.md"));
    assert!(
        overview.contains(&format!("ai.athleticstandard:athleticstandard:{version}")),
        "mobile/README.md names another Android version"
    );
}
