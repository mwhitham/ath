//! The calculation skill pages of the docs site, `docs/reference/skills/*.mdx`
//! (D365).
//!
//! Each calculation skill's `SKILL.md` becomes one page: what the skill works
//! out, how to run it, its method and operation names, how to read the
//! result, its limits, and its worked examples. `index.mdx` lists every
//! calculation skill in the groups `skills.sh.json` gives them.
//!
//! The pages are built from the shipped copies compiled into the program
//! ([`super::shipped_calculation`]), the same text `ath apply` and
//! `ath calculate` run. The section that tells an agent how to install `ath`
//! is left out, and decision numbers are removed, because readers of the site
//! cannot follow them. `tests/generated.rs` writes and checks the pages.

use super::skill::PREREQUISITE_HEADING;
use super::skill::{read_frontmatter, FrontmatterValue};
use super::{shipped_calculation, shipped_calculation_names};
use crate::calculate::{CalculationFile, OneRecordCalculation};
use crate::mdx::{
    anchor, decision_numbers, escape_cell, escape_text, fit_tables, frontmatter, generated_note, name_table,
    without_decision_numbers, Page, DESCRIPTION_LIMIT,
};

/// The folder the pages are written to, from the repository root.
pub const PAGES_FOLDER: &str = "docs/reference/skills";

/// The page file name of the overview.
pub const INDEX_NAME: &str = "index";

/// Where the pages live on the site.
const SITE_FOLDER: &str = "/reference/skills";

/// One group of calculation skills on the overview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillGroup {
    /// The group's heading, such as `Recovery`.
    pub title: String,
    /// One sentence about the group.
    pub description: String,
    /// The skill names in the group, in order.
    pub skills: Vec<String>,
}

/// The groups of `skills.sh.json` that hold calculation skills, in order. A
/// title loses a trailing ` calculations`, so `Sleep calculations` is `Sleep`.
pub fn groups_from_skills_sh(text: &str) -> Result<Vec<SkillGroup>, String> {
    let config: serde_json::Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let calculations = shipped_calculation_names();
    let mut groups = Vec::new();
    for group in config["groupings"].as_array().ok_or("skills.sh.json has no groupings")? {
        let skills: Vec<String> = group["skills"]
            .as_array()
            .ok_or("a grouping has no skills")?
            .iter()
            .filter_map(|skill| skill.as_str())
            .filter(|skill| calculations.contains(skill))
            .map(str::to_string)
            .collect();
        if skills.is_empty() {
            continue;
        }
        let title = group["title"].as_str().ok_or("a grouping has no title")?;
        groups.push(SkillGroup {
            title: title.strip_suffix(" calculations").unwrap_or(title).to_string(),
            description: group["description"].as_str().unwrap_or_default().to_string(),
            skills,
        });
    }
    Ok(groups)
}

/// Every calculation skill page and the overview. A calculation skill that no
/// group names is listed under "More calculations".
pub fn skill_pages(groups: &[SkillGroup]) -> Vec<Page> {
    let mut groups = groups.to_vec();
    let ungrouped: Vec<String> = shipped_calculation_names()
        .into_iter()
        .filter(|name| !groups.iter().any(|group| group.skills.iter().any(|skill| skill == name)))
        .map(str::to_string)
        .collect();
    if !ungrouped.is_empty() {
        groups.push(SkillGroup {
            title: "More calculations".into(),
            description: "Calculation skills not yet in a group.".into(),
            skills: ungrouped,
        });
    }
    let skills: Vec<SkillFile> = shipped_calculation_names()
        .into_iter()
        .filter_map(|name| shipped_calculation(name).map(|text| SkillFile::read(name, text)))
        .collect();
    let mut pages = vec![Page { path: format!("{PAGES_FOLDER}/{INDEX_NAME}.mdx"), text: index_page(&groups, &skills) }];
    for skill in &skills {
        let group = groups.iter().find(|group| group.skills.contains(&skill.name));
        pages
            .push(Page { path: format!("{PAGES_FOLDER}/{}.mdx", skill.name), text: skill_page(skill, group, &skills) });
    }
    pages
}

/// What a page needs from one `SKILL.md`.
struct SkillFile {
    name: String,
    /// The `# ` heading, such as `Heart-rate variability change`.
    title: String,
    /// The frontmatter description.
    description: String,
    /// The command from the frontmatter's `Runs with ...` sentence.
    command: String,
    /// The text between the title and the first `## ` heading.
    intro: String,
    /// Each `## ` section after the title, except the prerequisite section.
    sections: Vec<(String, String)>,
    /// The `ath-calculation` block's lines.
    block: String,
    /// The operation names the file allows. The first is the default.
    operations: Vec<String>,
    /// `ath calculate` for a range calculation, `ath apply` otherwise.
    range: bool,
}

impl SkillFile {
    fn read(name: &str, text: &str) -> SkillFile {
        let front = read_frontmatter(text);
        let text_of = |key: &str| match front.get(key) {
            Some(FrontmatterValue::Text(text)) => text.clone(),
            _ => String::new(),
        };
        let compatibility = text_of("compatibility");
        let command = compatibility
            .split_once("Runs with ")
            .map(|(_, command)| command.trim().trim_end_matches('.').to_string())
            .unwrap_or_default();
        let (operations, range) = match CalculationFile::parse(text) {
            Ok(file) => match file.calculation {
                OneRecordCalculation::Thresholds { operations, .. } => (operations, false),
                OneRecordCalculation::Range(name) => (vec![name], true),
                other => (vec![other.operation().to_string()], false),
            },
            Err(_) => (Vec::new(), false),
        };
        let body = after_frontmatter(text);
        let (body, block) = take_calculation_block(body);
        let mut title = String::new();
        let mut intro = Vec::new();
        let mut sections: Vec<(String, Vec<&str>)> = Vec::new();
        let mut fenced = false;
        for line in body.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
            }
            if !fenced && title.is_empty() && line.starts_with("# ") {
                title = line[2..].trim().to_string();
            } else if !fenced && line.starts_with("## ") {
                sections.push((line[3..].trim().to_string(), Vec::new()));
            } else if let Some((_, lines)) = sections.last_mut() {
                lines.push(line);
            } else if !title.is_empty() {
                intro.push(line);
            }
        }
        let prerequisite = PREREQUISITE_HEADING.trim_start_matches("## ");
        SkillFile {
            name: name.to_string(),
            title,
            description: text_of("description"),
            command,
            intro: intro.join("\n").trim().to_string(),
            sections: sections
                .into_iter()
                .filter(|(heading, _)| heading != prerequisite)
                .map(|(heading, lines)| (heading, lines.join("\n").trim().to_string()))
                .collect(),
            block,
            operations,
            range,
        }
    }

    /// One sentence of [`DESCRIPTION_LIMIT`] characters or fewer.
    fn short_description(&self) -> String {
        short_description(&self.description)
    }

    /// The command without its arguments, such as `ath apply hrv-change`.
    fn command_name(&self) -> String {
        format!("ath {} {}", if self.range { "calculate" } else { "apply" }, self.name)
    }
}

fn after_frontmatter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---\n") else { return text };
    match rest.find("\n---\n") {
        Some(end) => &rest[end + 5..],
        None => text,
    }
}

/// The text without its `ath-calculation` block, and the block's lines.
fn take_calculation_block(text: &str) -> (String, String) {
    const MARKER: &str = "```ath-calculation\n";
    let Some(start) = text.find(MARKER) else { return (text.to_string(), String::new()) };
    let rest = &text[start + MARKER.len()..];
    let Some(end) = rest.find("```") else { return (text.to_string(), String::new()) };
    let block = rest[..end].trim_end().to_string();
    let after = rest[end + 3..].trim_start_matches('\n');
    (format!("{}{after}", &text[..start]), block)
}

/// The first sentence of a skill description. When it is longer than
/// [`DESCRIPTION_LIMIT`] characters, it is cut where a clause ends: at a colon
/// or before a clause such as `, such as` or `, using`. A plain comma is used
/// only when there is no such place.
fn short_description(description: &str) -> String {
    let first = match description.find(". ") {
        Some(end) => &description[..end],
        None => description.trim_end_matches('.'),
    };
    let fits = |end: usize| first[..end].chars().count() < DESCRIPTION_LIMIT;
    if fits(first.len()) {
        return format!("{first}.");
    }
    const CLAUSES: [&str; 11] = [
        ": ",
        ", such as",
        ", using",
        ", with ",
        ", counting",
        ", refusing",
        ", converting",
        ", which",
        ", separately",
        ", or ",
        " from its ",
    ];
    let clause = CLAUSES
        .iter()
        .filter_map(|mark| first.match_indices(mark).map(|(at, _)| at).find(|at| *at >= 40))
        .min()
        .filter(|at| fits(*at));
    let cut = clause
        .or_else(|| first.rmatch_indices(", ").map(|(at, _)| at).find(|at| fits(*at)))
        .or_else(|| first.rmatch_indices(' ').map(|(at, _)| at).find(|at| fits(*at)))
        .unwrap_or(first.len());
    format!("{}.", &first[..cut])
}

/// `text` with its first letter in lower case, unless the first word is an
/// abbreviation such as `HYROX`.
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if second.is_lowercase() => {
            first.to_lowercase().chain(text[first.len_utf8()..].chars()).collect()
        }
        _ => text.to_string(),
    }
}

/// Markdown from a `SKILL.md` made ready for the site: decision numbers
/// removed and markup escaped outside code, and the agent-only code block
/// names replaced. With `links`, a code span that names a calculation skill
/// links to its page.
fn render_markdown(text: &str, links: Option<&[&str]>) -> String {
    let mut out = Vec::new();
    let mut prose: Vec<&str> = Vec::new();
    let mut fenced = false;
    let flush = |prose: &mut Vec<&str>, out: &mut Vec<String>| {
        if prose.is_empty() {
            return;
        }
        let mut text = fit_tables(&escape_text(&without_decision_numbers(&without_history_paths(&prose.join("\n")))));
        if let Some(names) = links {
            text = link_skill_names(&text, names);
        }
        out.push(text);
        prose.clear();
    };
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if !fenced {
                flush(&mut prose, &mut out);
                let language = match trimmed.trim_start_matches('`').trim() {
                    "json ath-example" => "json",
                    "ath-calculation" => "text",
                    "" => "text",
                    other => other,
                };
                out.push(format!("```{language}"));
            } else {
                out.push(line.to_string());
            }
            fenced = !fenced;
        } else if fenced {
            out.push(line.to_string());
        } else {
            prose.push(line);
        }
    }
    flush(&mut prose, &mut out);
    out.join("\n")
}

/// A code span that names a file in `build-history/` keeps only the file's
/// name. Pages outside the project's own section never point into the
/// project's decision history.
fn without_history_paths(text: &str) -> String {
    text.split('`')
        .enumerate()
        .map(|(index, part)| match part.strip_prefix("build-history/") {
            Some(path) if index % 2 == 1 => format!("`{}`", path.rsplit('/').next().unwrap_or(path)),
            _ if index % 2 == 1 => format!("`{part}`"),
            _ => part.to_string(),
        })
        .collect()
}

/// Each code span that is exactly a calculation skill's name becomes a link
/// to its page.
fn link_skill_names(text: &str, names: &[&str]) -> String {
    let parts: Vec<&str> = text.split('`').collect();
    let mut out = String::new();
    for (index, part) in parts.iter().enumerate() {
        if index % 2 == 0 {
            out.push_str(part);
            continue;
        }
        let linked = names.contains(part) && !out.ends_with('[');
        if linked {
            out.push_str(&format!("[`{part}`]({SITE_FOLDER}/{part})"));
        } else {
            out.push('`');
            out.push_str(part);
            out.push('`');
        }
    }
    out
}

fn skill_page(skill: &SkillFile, group: Option<&SkillGroup>, all: &[SkillFile]) -> String {
    let names: Vec<&str> = all.iter().map(|other| other.name.as_str()).collect();
    let mut keywords = vec![skill.name.clone(), skill.command_name(), skill.title.clone()];
    keywords.extend(skill.operations.iter().filter(|operation| **operation != skill.name).cloned());
    keywords.push("calculation skill".into());
    let mut lines = vec![frontmatter(&skill.title, &skill.short_description(), &keywords)];
    lines.push(generated_note(&format!("`skills/{}/SKILL.md`", skill.name), "that file"));
    lines.push(String::new());
    lines.push(escape_text(&format!("This skill {}", lower_first(&skill.short_description()))));
    lines.push(String::new());
    if !skill.intro.is_empty() {
        lines.push(render_markdown(&skill.intro, None));
        lines.push(String::new());
    }
    lines.push(format!(
        "`{}` is a calculation skill: a file that tells the `ath` program how to work out one result from your \
         training record, the same way every time. Athletic Standard is not medical advice.",
        skill.name
    ));
    lines.push(String::new());
    lines.push(format!("- **Run it with:** `{}`", skill.command));
    match skill.operations.as_slice() {
        [] => {}
        [operation] => lines.push(format!("- **Operation:** `{operation}`")),
        operations => lines.push(format!(
            "- **Operations:** {}. The first is the default.",
            operations.iter().map(|operation| format!("`{operation}`")).collect::<Vec<_>>().join(", ")
        )),
    }
    if let Some(group) = group {
        lines.push(format!("- **Group:** [{}]({SITE_FOLDER}#{})", escape_text(&group.title), anchor(&group.title)));
    }
    for (heading, body) in &skill.sections {
        lines.push(String::new());
        let related = heading == "Related";
        lines.push(format!("## {}", if related { "Related skills" } else { heading.as_str() }));
        lines.push(String::new());
        if heading == "Worked example" {
            lines.push(
                "Each example lists invented records in a short form, the calculation to run, and the result. \
                 The project's tests run every example and check the result shown here."
                    .into(),
            );
            lines.push(String::new());
        }
        lines.push(render_markdown(body, related.then_some(names.as_slice())));
    }
    if !skill.block.is_empty() {
        lines.push(String::new());
        lines.push("## Calculation settings".into());
        lines.push(String::new());
        lines.push(if skill.range {
            "The skill file ends with this block. `ath calculate` reads it from the copy built into `ath`, \
             so a changed copy of the skill has no effect."
                .into()
        } else {
            "The skill file ends with this block. `ath` reads the operation and its settings from it. \
             `ath apply` first reads the copy in `.agents/skills/` inside the folder where you run it, so you can \
             change a setting there. `ath skill install` keeps a copy you changed."
                .to_string()
        });
        lines.push(String::new());
        lines.push("```text".into());
        lines.push(skill.block.clone());
        lines.push("```".into());
    }
    finish(lines)
}

fn index_page(groups: &[SkillGroup], skills: &[SkillFile]) -> String {
    let count = skills.len();
    let mut lines = vec![crate::mdx::frontmatter_with_sidebar(
        "Calculation skills",
        "Overview",
        "Every calculation skill that comes with Athletic Standard, grouped by what it works out, with the command that runs it.",
        &[
            "calculation skills".to_string(),
            "calculations".to_string(),
            "ath apply".to_string(),
            "ath calculate".to_string(),
            "heart rate variability".to_string(),
            "training load".to_string(),
            "sleep".to_string(),
        ],
    )];
    lines.push(generated_note("each `skills/<name>/SKILL.md` and `skills.sh.json`", "those files"));
    lines.push(String::new());
    lines.push(format!(
        "Athletic Standard comes with {count} calculation skills. A calculation skill is a file that tells the `ath` program \
         how to work out one result from your training record, the same way every time. \
         The results describe your own data, and Athletic Standard is not medical advice."
    ));
    lines.push(String::new());
    lines.push(
        "Run a skill that reads one record with [`ath apply`](/cli/apply), such as \
         `ath apply sleep-duration --record <record-id>`. Run a skill that reads the readings of a period with \
         [`ath calculate`](/cli/calculate), such as `ath calculate baseline hrv_rmssd`. \
         Each skill's page shows its exact command."
            .into(),
    );
    lines.push(String::new());
    lines.push(
        "Several skills use heart rate variability (HRV), the small changes in the time between heartbeats. \
         RMSSD and SDNN are two different ways to measure HRV, and Athletic Standard never mixes them."
            .into(),
    );
    for group in groups {
        lines.push(String::new());
        lines.push(format!("## {}", escape_text(&group.title)));
        lines.push(String::new());
        if !group.description.is_empty() {
            lines.push(escape_text(&group.description));
            lines.push(String::new());
        }
        let rows: Vec<(String, String)> = group
            .skills
            .iter()
            .filter_map(|name| skills.iter().find(|skill| skill.name == *name))
            .map(|skill| {
                (
                    format!("[{}]({SITE_FOLDER}/{})", escape_cell(&skill.title), skill.name),
                    format!("{} Run it with `{}`.", escape_cell(&skill.short_description()), skill.command_name()),
                )
            })
            .collect();
        lines.extend(name_table("Skill", "What it works out", &rows));
    }
    finish(lines)
}

fn finish(lines: Vec<String>) -> String {
    let mut text = lines.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// Any decision number left on a generated page, by page path. The
/// generated-file test fails on any, so a new form gets a rule in
/// [`without_decision_numbers`].
pub fn leftover_decision_numbers(pages: &[Page]) -> Vec<(String, Vec<String>)> {
    pages
        .iter()
        .map(|page| (page.path.clone(), decision_numbers(&strip_code_blocks(&page.text))))
        .filter(|(_, found)| !found.is_empty())
        .collect()
}

fn strip_code_blocks(text: &str) -> String {
    let mut fenced = false;
    text.lines()
        .filter(|line| {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                return false;
            }
            !fenced
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups() -> Vec<SkillGroup> {
        groups_from_skills_sh(include_str!("../../skills.sh.json")).unwrap()
    }

    #[test]
    fn every_calculation_skill_has_a_page_and_a_group() {
        let groups = groups();
        assert_eq!(
            groups.iter().map(|group| group.title.as_str()).collect::<Vec<_>>(),
            ["Recovery", "Sleep", "Training", "Power and intensity", "Summaries"]
        );
        let names = shipped_calculation_names();
        for name in &names {
            assert_eq!(
                groups.iter().filter(|group| group.skills.iter().any(|skill| skill == name)).count(),
                1,
                "{name}"
            );
        }
        let pages = skill_pages(&groups);
        assert_eq!(pages.len(), names.len() + 1);
        assert!(pages.iter().all(|page| page.text.starts_with("---\ntitle: ")));
        assert!(!pages.iter().any(|page| page.text.contains("More calculations")));
    }

    #[test]
    fn every_page_has_the_sections_of_its_skill() {
        for page in skill_pages(&groups()).iter().filter(|page| !page.path.ends_with("/index.mdx")) {
            for heading in
                ["## Method", "## Reading the result", "## Limits", "## Worked example", "## Calculation settings"]
            {
                assert!(page.text.contains(&format!("\n{heading}\n")), "{}: {heading}", page.path);
            }
            assert!(!page.text.contains(PREREQUISITE_HEADING), "{}", page.path);
            assert!(!page.text.contains("ath-example"), "{}", page.path);
            assert!(page.text.contains("- **Run it with:** `ath "), "{}", page.path);
        }
    }

    #[test]
    fn descriptions_are_one_short_sentence() {
        for name in shipped_calculation_names() {
            let skill = SkillFile::read(name, shipped_calculation(name).unwrap());
            let short = skill.short_description();
            assert!(short.chars().count() <= DESCRIPTION_LIMIT, "{name}: {short}");
            assert!(short.len() >= 40 && short.ends_with('.') && !short.ends_with(".."), "{name}: {short}");
            assert!(!skill.title.is_empty() && !skill.intro.is_empty(), "{name}");
            assert!(!skill.operations.is_empty() && skill.command.starts_with(&skill.command_name()), "{name}");
        }
    }

    #[test]
    fn the_pages_have_no_decision_numbers_or_history_paths() {
        let pages = skill_pages(&groups());
        assert_eq!(leftover_decision_numbers(&pages), Vec::new());
        for page in &pages {
            assert!(!page.text.contains("build-history/"), "{}", page.path);
        }
        assert_eq!(
            without_history_paths("the arithmetic of `build-history/v3.0.0/appendix/study.md` and `x.md`"),
            "the arithmetic of `study.md` and `x.md`"
        );
    }

    #[test]
    fn related_skill_names_become_links() {
        assert_eq!(
            link_skill_names("Use `trend` or `x`, and [`trend`](a).", &["trend"]),
            "Use [`trend`](/reference/skills/trend) or `x`, and [`trend`](a)."
        );
    }

    #[test]
    fn long_descriptions_are_cut_where_a_clause_ends() {
        assert_eq!(
            short_description(
                "Estimates threshold power and the work capacity above it from the athlete's own best efforts: four published critical power fits, two fixed-fraction rules, and more and more and more. Use when."
            ),
            "Estimates threshold power and the work capacity above it from the athlete's own best efforts."
        );
        assert_eq!(short_description("Reads one value. Use when."), "Reads one value.");
    }
}
