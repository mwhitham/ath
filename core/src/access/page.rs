//! The data category pages of the docs site,
//! `docs/reference/format/data-categories/*.mdx`, generated from the
//! classification table (D340, D365).
//!
//! `index.mdx` says what a data category is, lists the detail levels and the
//! sharing levels, and lists every category with a link to its area. Each
//! area, as [`CategoryGroup`] names them, gets a page named with hyphens, such
//! as `recovery-and-daily-life.mdx`: its categories, what their defaults for
//! a coach mean, and every part of a record in each, listed under the level a
//! permission needs. `record-fields.mdx` gives each record type's main
//! category, the fields that name a derived record's inputs, and each field
//! that does not go with the record. `names.mdx` lists the category of each
//! quantity, report type, summary name, score name, supplied field, and
//! extension. All of it comes from the tables the access filter uses to decide
//! what to share.

use std::fmt::Write;

use crate::json::Value;
use crate::mdx::{
    anchor, escape_cell, escape_text, fits_table, frontmatter_with_sidebar, generated_note, name_list, name_table, Page,
};
use crate::model::{AthleteReportType, PointMeasurementType, RecordType, RecordingQuantity, SeriesQuantity};

use super::category::{category_info, Category, CategoryGroup, CategoryInfo, DetailLevel, SharingLevel, CATEGORIES};
use super::classify::{
    field_rule, field_rules, is_derived, is_measured, point_quantity_class, record_class, recording_class,
    report_type_class, series_quantity_class, Class, FieldRule,
};
use super::filter::free_text;
use super::names::{self, NameClass};

/// The folder the pages are written to, from the repository root.
pub const CATEGORY_PAGES_FOLDER: &str = "docs/reference/format/data-categories";

/// Where the pages live on the site.
const SITE_FOLDER: &str = "/reference/format/data-categories";

/// The page file name of the overview.
const INDEX_NAME: &str = "index";

/// The page file name of the record-by-record list.
const RECORD_FIELDS_NAME: &str = "record-fields";

/// The page file name of the quantities and names.
const NAMES_NAME: &str = "names";

/// The fields every measured record shares, in the order the record fields
/// page lists them.
const MEASURED_FIELDS: [&str; 7] = [
    "source_id",
    "provider_record_id",
    "provider_reporting_periods",
    "received_at",
    "received_at_basis",
    "supplied_fields",
    "field_basis",
];

fn level(level: Option<SharingLevel>) -> &'static str {
    match level {
        None => "—",
        Some(SharingLevel::Allowed) => "Allowed",
        Some(SharingLevel::Optional) => "Optional",
        Some(SharingLevel::Restricted) => "Restricted",
        Some(SharingLevel::Private) => "Private",
        Some(SharingLevel::NeverShared) => "Never shared",
    }
}

/// The site path of a page in the folder, with an optional heading anchor.
fn site_link(name: &str, heading: Option<&str>) -> String {
    match heading {
        Some(heading) => format!("{SITE_FOLDER}/{name}#{}", anchor(heading)),
        None => format!("{SITE_FOLDER}/{name}"),
    }
}

/// The page file name of an area: its stored name with hyphens, such as
/// `recovery-and-daily-life`.
pub fn area_name(group: CategoryGroup) -> String {
    group.as_str().replace('_', "-")
}

/// A category's name, linked to its section on its area's page.
fn category_link(category: Category) -> String {
    let group = category_info(category).group;
    format!("[`{category}`]({})", site_link(&area_name(group), Some(category.as_str())))
}

/// A class in words, such as "`location` at the `summary` level", with the
/// category linked to its section.
fn class(class: Class) -> String {
    match class {
        Class::In(category, level) => format!("{} at the `{level}` level", category_link(category)),
        Class::NeverShared => "never shared".into(),
        Class::Unclassified => "unclassified".into(),
    }
}

fn name_class(value: NameClass) -> String {
    match value {
        NameClass::Record => "with its record".into(),
        NameClass::In(category, level) => class(Class::In(category, level)),
    }
}

fn rule(value: FieldRule) -> String {
    match value {
        FieldRule::Record => "with the record".into(),
        FieldRule::In(value) => class(value),
        FieldRule::FreeText => format!("free text, in {}", category_link(Category::PersonalNotes)),
        FieldRule::Supplied => {
            format!("by key; see [Supplied fields]({})", site_link(NAMES_NAME, Some("Supplied fields")))
        }
        FieldRule::Summaries => format!(
            "by name; see [Source-reported summaries]({})",
            site_link(NAMES_NAME, Some("Source-reported summaries"))
        ),
        FieldRule::Segments => "with the record; summaries by name".into(),
        FieldRule::Link => "a link, kept when the linked record is visible".into(),
        FieldRule::Links => "links, each kept when the linked record is visible".into(),
        FieldRule::Authorship => "with the record; another person's name is never shared".into(),
        FieldRule::Actor => "another person's name is never shared".into(),
        FieldRule::Parts(_) => "each part by its own rule, in the rows below".into(),
        FieldRule::SourceId => "always kept".into(),
    }
}

/// The area's heading, and the title of its page.
pub fn group_title(group: CategoryGroup) -> &'static str {
    match group {
        CategoryGroup::Training => "Training",
        CategoryGroup::RecoveryAndDailyLife => "Recovery and daily life",
        CategoryGroup::BodyAndNutrition => "Body and nutrition",
        CategoryGroup::Health => "Health",
        CategoryGroup::ReproductiveSexualAndSubstances => "Reproductive and sexual health, and substances",
        CategoryGroup::LocationPersonalAndSystem => "Location, personal, and system",
    }
}

/// The menu title of an area's page, which the next and previous links also
/// show. A long area title takes several lines there, so these are shorter.
/// Reproductive health includes sexual activity.
pub fn group_menu_title(group: CategoryGroup) -> &'static str {
    match group {
        CategoryGroup::ReproductiveSexualAndSubstances => "Reproductive health and substances",
        _ => group_title(group),
    }
}

/// Code names joined in a sentence, such as "`a`, `b`, and `c`".
fn code_names(names: &[&str]) -> String {
    joined(names, "and")
}

/// Code names joined in a sentence with a last word, such as "`a`, `b`, or
/// `c`".
fn joined(names: &[&str], last: &str) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        2 => format!("{} {last} {}", names[0], names[1]),
        count => format!("{}, {last} {}", names[..count - 1].join(", "), names[count - 1]),
    }
}

/// The fields that name the records a derived record was worked out from,
/// as [`derived_inputs`](super::classify::derived_inputs) reads them. Empty
/// for a record type that is not derived. A test checks that the two agree
/// for the fields in its `INPUT_PATHS` list, so a new input field goes in
/// that list too.
fn input_fields(record_type: RecordType) -> &'static [&'static str] {
    match record_type {
        RecordType::Prediction => &["authorship.evidence", "benchmark_definition_id"],
        RecordType::PredictionResultLink => &["prediction", "benchmark_result"],
        RecordType::PredictionGrade => &["authorship.evidence", "prediction_result_link"],
        RecordType::PredictionErrorAnalysis => &["authorship.evidence", "prediction_grade", "causes[].evidence"],
        RecordType::NutritionModelInterpretation => &["authorship.evidence", "nutrition_entry_id"],
        RecordType::Approval => &["authorship.evidence", "subjects"],
        _ if is_derived(record_type) => &["authorship.evidence"],
        _ => &[],
    }
}

/// The main category paragraph of a record type's section on the record
/// fields page.
fn record_main(record_type: RecordType) -> String {
    let names_section = |heading: &str| format!("[{heading}]({})", site_link(NAMES_NAME, Some(heading)));
    let main = match record_type {
        RecordType::PointMeasurement | RecordType::MeasurementSample => {
            format!("Main category: set by `quantity`; see {}.", names_section("Quantities"))
        }
        RecordType::DeviceRecording => format!(
            "Main category: set by `quantity` and by whether the recording belongs to a workout; see {}.",
            names_section("Quantities")
        ),
        RecordType::ProviderSummary => {
            format!("Main category: set by `summary_type`; see {}.", names_section("Provider summaries"))
        }
        RecordType::ProviderScore => {
            format!("Main category: set by `metric`; see {}.", names_section("Provider scores"))
        }
        RecordType::AthleteReport => format!(
            "Main category: set by `report_type`; see {}. \
             A report that holds only a `note` goes to {}, unless it is an injury or illness report.",
            names_section("Athlete reports"),
            class(record_class(record_type, &json(r#"{"report_type":"soreness"}"#)))
        ),
        RecordType::NutritionEntry => format!(
            "Main category: {}. An entry with no reported items goes to {}.",
            class(record_class(record_type, &json(r#"{"reported_items":[{}]}"#))),
            class(record_class(record_type, &json("{}")))
        ),
        // A saved calculation takes only its inputs' categories (D341).
        RecordType::CalculationResult => {
            return format!(
                "Main category: none of its own. It goes to the categories of the records named in {}. \
                 One that names no records is never shared.",
                code_names(input_fields(record_type))
            )
        }
        _ => format!("Main category: {}.", class(record_class(record_type, &Value::Null))),
    };
    if is_derived(record_type) {
        format!(
            "{main} It is derived, so a recipient also needs the category of each record named in {}.",
            code_names(input_fields(record_type))
        )
    } else {
        main
    }
}

/// A doc comment without its `Stored as` line, as one paragraph.
fn doc_text(doc: &str) -> String {
    doc.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("Stored as"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn note() -> String {
    generated_note("the classification table in `core/src/access/`", "the tables in `core/src/access/`")
}

fn page(name: &str, text: String) -> Page {
    Page { path: format!("{CATEGORY_PAGES_FOLDER}/{name}.mdx"), text }
}

/// A category's defaults for a coach at the summary and detail levels.
/// `data_freshness` has only a status level, which a coach is allowed by
/// default; its summary cell says so.
fn coach_defaults(info: &CategoryInfo) -> (Option<SharingLevel>, Option<SharingLevel>) {
    match info.category {
        Category::DataFreshness => (Some(SharingLevel::Allowed), None),
        _ => (info.summary, info.detail),
    }
}

/// The text of the Summary and Detail cells of a category.
fn default_cells(info: &CategoryInfo) -> (&'static str, &'static str) {
    match (info.category, coach_defaults(info)) {
        (Category::DataFreshness, _) => ("Allowed (status)", "—"),
        (_, (summary, detail)) => (level(summary), level(detail)),
    }
}

/// A category's defaults for a coach in a sentence, such as "For a coach:
/// summary is Allowed, detail is Restricted." A dash in [`default_cells`]
/// means the category has no such level.
fn defaults_sentence(info: &CategoryInfo) -> String {
    if info.category == Category::DataFreshness {
        return "For a coach: the status level is Allowed. It has no summary or detail level.".to_string();
    }
    match default_cells(info) {
        ("—", "—") => "It has no summary or detail level.".to_string(),
        (summary, "—") => format!("For a coach: summary is {summary}. It has no detail level."),
        ("—", detail) => format!("For a coach: detail is {detail}. It has no summary level."),
        (summary, detail) => format!("For a coach: summary is {summary}, detail is {detail}."),
    }
}

/// The groups in published order.
fn groups() -> Vec<CategoryGroup> {
    let mut groups: Vec<CategoryGroup> = Vec::new();
    for info in CATEGORIES {
        if !groups.contains(&info.group) {
            groups.push(info.group);
        }
    }
    groups
}

/// Every data category page: the overview, one page per area, the record
/// fields page, and the quantities and names page.
pub fn category_pages() -> Vec<Page> {
    let parts = parts();
    let mut pages = vec![page(INDEX_NAME, index_page())];
    for group in groups() {
        pages.push(page(&area_name(group), area_page(group, &parts)));
    }
    pages.push(page(RECORD_FIELDS_NAME, record_fields_page()));
    pages.push(page(NAMES_NAME, names_page()));
    pages
}

/// The text of `index.mdx`.
fn index_page() -> String {
    // "Overview" in the menu: the group above it is already "Data categories".
    let mut out = frontmatter_with_sidebar(
        "Data categories",
        "Overview",
        "What a data category is, the three detail levels, the default sharing levels for a coach, and every category in an Athletic Standard record.",
        &[
            "data categories".to_string(),
            "sharing".to_string(),
            "permissions".to_string(),
            "privacy".to_string(),
            "coach access".to_string(),
            "detail levels".to_string(),
        ],
    );
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    out.push_str(
        "Every part of an Athletic Standard record belongs to one data category, such as `daily_sleep` or `nutrition`. \
         A coach, an app, or a service sees a part only when its permission includes that category at the part's level. \
         You, the owner, always see the whole record.\n\n",
    );
    out.push_str(
        "Anything these pages do not name is unclassified, and Athletic Standard never shares it. \
         These pages are built from the same table that decides what to share, so the two cannot differ.\n",
    );
    out.push_str("\n## Detail levels\n\n");
    out.push_str(
        "A permission gives each category one of three levels. Each level includes the ones before it. \
         A category whose records have no readings shows the same records at `summary` and `detail`.\n\n",
    );
    out.push_str("| Level | What it shows |\n| --- | --- |\n");
    for level in DetailLevel::ALL {
        let _ = writeln!(out, "| `{level}` | {} |", escape_cell(&doc_text(level.doc())));
    }
    out.push_str("\n## Sharing levels\n\n");
    out.push_str(
        "Each category has a default for a coach at the summary level and at the detail level. It is one of these:\n\n",
    );
    out.push_str("| Default | What it means |\n| --- | --- |\n");
    for sharing in SharingLevel::ALL {
        let _ = writeln!(out, "| {} | {} |", level(Some(*sharing)), escape_cell(&doc_text(sharing.doc())));
    }
    let _ = writeln!(
        out,
        "\n## Every category\n\n\
         The {} categories are listed in {} areas. Each category links to its area's page, which lists every part of a record in it. \
         Each one says what it covers, and its default for a coach at the summary and detail levels.",
        CATEGORIES.len(),
        groups().len()
    );
    for group in groups() {
        let _ = write!(out, "\n### {}\n\n", group_title(group));
        let rows: Vec<(String, String)> = CATEGORIES
            .iter()
            .filter(|info| info.group == group)
            .map(|info| {
                (category_link(info.category), format!("{} {}", escape_text(info.covers), defaults_sentence(info)))
            })
            .collect();
        out.push_str(&name_list(&rows).join("\n"));
        out.push('\n');
    }
    out.push_str("\n## Where each part of a record goes\n\n");
    let _ = writeln!(
        out,
        "[Where each record field goes]({}) lists each record type's main category, and the category of each of its fields. \
         [Where each quantity and name goes]({}) lists the category of each measured quantity, athlete report type, summary name, score name, supplied field, and extension.",
        site_link(RECORD_FIELDS_NAME, None),
        site_link(NAMES_NAME, None)
    );
    out
}

/// One part of a record and the class it is in, for the area pages.
struct Part {
    class: Class,
    text: String,
}

/// A record of a record type, such as "a `goal` record", with the type
/// linked to its section on the record fields page. `capital` starts it with
/// a capital letter.
fn record_link(record_type: RecordType, capital: bool) -> String {
    let vowel = record_type.as_str().starts_with(['a', 'e', 'i', 'o', 'u']);
    let article = match (vowel, capital) {
        (true, true) => "An",
        (true, false) => "an",
        (false, true) => "A",
        (false, false) => "a",
    };
    format!("{article} [`{record_type}`]({}) record", site_link(RECORD_FIELDS_NAME, Some(record_type.as_str())))
}

/// A field of a record type, such as "the `route` field of a
/// `workout_session` record". `capital` starts it with a capital letter.
fn field_of(field: &str, record_type: RecordType, capital: bool) -> String {
    let the = if capital { "The" } else { "the" };
    format!("{the} `{field}` field of {}", record_link(record_type, false))
}

fn json(text: &str) -> Value {
    crate::json::parse(text).expect("the page's example data is valid JSON")
}

/// Every part of a record that has a class, in the order the area pages list
/// them: whole records by their main class, then fields with their own class,
/// then names.
fn parts() -> Vec<Part> {
    let mut parts = Vec::new();
    let mut push = |class: Class, text: String| parts.push(Part { class, text });
    for record_type in RecordType::ALL.iter().copied() {
        let record = record_link(record_type, true);
        match record_type {
            RecordType::PointMeasurement => {
                for quantity in PointMeasurementType::ALL {
                    push(point_quantity_class(*quantity), format!("{record} whose `quantity` is `{quantity}`"));
                }
            }
            RecordType::MeasurementSample => {
                for quantity in SeriesQuantity::ALL {
                    push(series_quantity_class(*quantity), format!("{record} whose `quantity` is `{quantity}`"));
                }
            }
            RecordType::DeviceRecording => {
                for quantity in RecordingQuantity::ALL {
                    let inside = recording_class(*quantity, true);
                    let outside = recording_class(*quantity, false);
                    if inside == outside {
                        push(inside, format!("{record} whose `quantity` is `{quantity}`"));
                    } else {
                        push(inside, format!("{record} whose `quantity` is `{quantity}`, in a workout"));
                        push(outside, format!("{record} whose `quantity` is `{quantity}`, outside a workout"));
                    }
                }
            }
            RecordType::ProviderSummary => {
                for (name, _) in names::PROVIDER_SUMMARIES {
                    push(names::provider_summary_class(name), format!("{record} whose `summary_type` is `{name}`"));
                }
            }
            RecordType::ProviderScore => {
                for (name, _) in names::PROVIDER_SCORES {
                    push(names::provider_score_class(name), format!("{record} whose `metric` is `{name}`"));
                }
            }
            RecordType::AthleteReport => {
                for report_type in AthleteReportType::ALL {
                    push(report_type_class(*report_type), format!("{record} whose `report_type` is `{report_type}`"));
                }
                push(
                    record_class(record_type, &json(r#"{"report_type":"soreness"}"#)),
                    format!("{record} with nothing but a note, unless it is an injury or illness report"),
                );
            }
            RecordType::NutritionEntry => {
                push(
                    record_class(record_type, &json(r#"{"reported_items":[{}]}"#)),
                    format!("{record} with reported items"),
                );
                push(record_class(record_type, &json("{}")), format!("{record} with no reported items"));
            }
            // A saved calculation takes only its inputs' categories.
            RecordType::CalculationResult => {}
            _ => {
                let derived = if is_derived(record_type) {
                    format!(
                        ", which also needs the category of each record named in {}",
                        code_names(input_fields(record_type))
                    )
                } else {
                    String::new()
                };
                push(record_class(record_type, &Value::Null), format!("{record}{derived}"));
            }
        }
    }
    for record_type in RecordType::ALL.iter().copied() {
        for (field, value) in all_field_rules(record_type) {
            match value {
                FieldRule::In(value) => push(value, field_of(&field, record_type, true)),
                FieldRule::FreeText => push(free_text(), field_of(&field, record_type, true)),
                FieldRule::Authorship | FieldRule::Actor => push(
                    Class::NeverShared,
                    format!("Another person's name in {}", field_of(&field, record_type, false)),
                ),
                _ => {}
            }
        }
    }
    for (record_type, name, value) in names::SOURCE_SUMMARIES {
        let NameClass::In(category, detail) = value else { continue };
        let summaries = field_with_rule(*record_type, FieldRule::Summaries).unwrap_or("source_reported_summaries");
        let place = match field_with_rule(*record_type, FieldRule::Segments) {
            Some(segments) => format!("{} or of one of its `{segments}`", field_of(summaries, *record_type, false)),
            None => field_of(summaries, *record_type, false),
        };
        push(Class::In(*category, *detail), format!("A summary with `summary_type` `{name}` in {place}"));
    }
    for (record_type, key, value) in names::SUPPLIED_FIELDS {
        let NameClass::In(category, detail) = value else { continue };
        push(
            Class::In(*category, *detail),
            format!("The `{key}` key in {}", field_of("supplied_fields", *record_type, false)),
        );
    }
    push(
        Class::In(Category::Location, DetailLevel::Summary),
        "A named time zone (`source_time_zone`) anywhere in a record".into(),
    );
    parts
}

/// The rules of every field of a record type: the fields every measured
/// record shares first, then its own.
fn all_field_rules(record_type: RecordType) -> Vec<(String, FieldRule)> {
    let mut rules = Vec::new();
    if is_measured(record_type) {
        for field in MEASURED_FIELDS {
            rules.push((field.to_string(), field_rule(record_type, field).expect("shared fields are classified")));
        }
    }
    push_rules(&mut rules, "", field_rules(record_type));
    rules
}

/// Each rule in `list`, and after an object field, the rules of its parts
/// with dotted names, such as `preferences.communication`.
fn push_rules(rules: &mut Vec<(String, FieldRule)>, prefix: &str, list: &[(&str, FieldRule)]) {
    for (field, rule) in list {
        let name = format!("{prefix}{field}");
        rules.push((name.clone(), *rule));
        if let FieldRule::Parts(parts) = rule {
            push_rules(rules, &format!("{name}."), parts);
        }
    }
}

/// The first field of a record type with this rule.
fn field_with_rule(record_type: RecordType, wanted: FieldRule) -> Option<&'static str> {
    field_rules(record_type).iter().find(|(_, value)| *value == wanted).map(|(field, _)| *field)
}

/// Whether a part is in a category. A part that is never shared is account
/// identity.
fn is_in(part: &Part, category: Category) -> bool {
    match part.class {
        Class::In(known, _) => known == category,
        Class::NeverShared => category == Category::AccountIdentity,
        Class::Unclassified => false,
    }
}

/// The label above the parts of a category that need one level, such as "At
/// the `summary` level:".
fn level_label(value: Class) -> String {
    match value {
        Class::In(_, level) => format!("At the `{level}` level:"),
        Class::NeverShared => "Never shared:".into(),
        Class::Unclassified => "Unclassified, so never shared:".into(),
    }
}

/// The parts of a category as lists, one under each level, in the order of
/// the levels. A list fits a phone, where a table's narrow last column breaks
/// long code names in the middle.
fn level_lists(parts: &[&Part]) -> String {
    let mut classes: Vec<Class> = Vec::new();
    for level in DetailLevel::ALL {
        classes.extend(
            parts.iter().map(|part| part.class).filter(|class| matches!(class, Class::In(_, known) if known == level)),
        );
    }
    classes.extend(parts.iter().map(|part| part.class).filter(|class| !matches!(class, Class::In(..))));
    let mut seen: Vec<Class> = Vec::new();
    let mut out = Vec::new();
    for value in classes {
        if seen.contains(&value) {
            continue;
        }
        seen.push(value);
        let items: Vec<String> =
            parts.iter().filter(|part| part.class == value).map(|part| format!("- {}", part.text)).collect();
        out.push(format!("{}\n\n{}", level_label(value), items.join("\n")));
    }
    out.join("\n\n")
}

/// The sharing levels the categories of an area use as a default for a
/// coach, in published order.
fn sharing_levels(infos: &[&CategoryInfo]) -> Vec<SharingLevel> {
    SharingLevel::ALL
        .iter()
        .copied()
        .filter(|sharing| {
            infos.iter().any(|info| {
                let (summary, detail) = coach_defaults(info);
                summary == Some(*sharing) || detail == Some(*sharing)
            })
        })
        .collect()
}

/// The text of one area's page.
fn area_page(group: CategoryGroup, parts: &[Part]) -> String {
    let title = group_title(group);
    let infos: Vec<&CategoryInfo> = CATEGORIES.iter().filter(|info| info.group == group).collect();
    let mut keywords: Vec<String> = vec![format!("{} data", title.to_lowercase()), "data categories".to_string()];
    keywords.extend(infos.iter().map(|info| info.category.as_str().to_string()));
    let mut out = frontmatter_with_sidebar(
        &format!("{title} data categories"),
        group_menu_title(group),
        &format!(
            "The {} data categories: what each covers, its default for a coach, and every part of a record in it.",
            title.to_lowercase()
        ),
        &keywords,
    );
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    let _ = writeln!(
        out,
        "These are the data categories in the {} area. \
         Each section lists every part of a record in the category, under the level a permission needs to show it. \
         Each level includes the ones before it, so a permission at `detail` also shows the parts at `summary`.",
        title.to_lowercase()
    );
    let _ = writeln!(
        out,
        "\nA part that is a field of a record is shown only when the record itself is shown too. \
         [Data categories]({SITE_FOLDER}) explains every detail level and sharing level."
    );
    out.push_str(
        "\nEach section also gives the category's default for a coach at the summary and detail levels. \
         This list says what each default on this page means:\n\n",
    );
    for sharing in sharing_levels(&infos) {
        let _ = writeln!(out, "- **{}**: {}", level(Some(sharing)), escape_text(&doc_text(sharing.doc())));
    }
    // A category with no part of a record names data that no record type
    // holds yet (D340). Data freshness is worked out from the others.
    let holding: Vec<&CategoryInfo> =
        infos.iter().copied().filter(|info| info.category != Category::DataFreshness).collect();
    let empty: Vec<&CategoryInfo> =
        holding.iter().copied().filter(|info| !parts.iter().any(|part| is_in(part, info.category))).collect();
    if !empty.is_empty() && empty.len() == holding.len() {
        out.push_str(
            "\nNo record type holds the data these categories cover yet. \
             They have no part of a record, so they share nothing.\n",
        );
    } else if let Some(first) = empty.first() {
        let _ = writeln!(
            out,
            "\nSome categories, such as `{}`, cover data that no record type holds yet. \
             Such a category has no part of a record, so it shares nothing.",
            first.category
        );
    }
    out.push_str("\nThe categories in this area:\n\n");
    let rows: Vec<(String, String)> = infos
        .iter()
        .map(|info| (format!("[`{}`](#{})", info.category, anchor(info.category.as_str())), escape_text(info.covers)))
        .collect();
    out.push_str(&name_list(&rows).join("\n"));
    out.push('\n');
    for info in &infos {
        let _ = write!(out, "\n## `{}`\n\n{} {}\n\n", info.category, escape_text(info.covers), defaults_sentence(info));
        if let Some(reveals) = info.reveals {
            let _ = write!(out, "What it reveals: {}\n\n", escape_text(reveals));
        }
        let rows: Vec<&Part> = parts.iter().filter(|part| is_in(part, info.category)).collect();
        if rows.is_empty() {
            if info.category == Category::DataFreshness {
                out.push_str(
                    "No part of a record is in this category. \
                     It is worked out from the records in the other categories and from the provider connections.\n",
                );
            } else {
                out.push_str("No part of a record is in this category yet.\n");
            }
            continue;
        }
        out.push_str(&level_lists(&rows));
        out.push('\n');
    }
    out
}

/// The text of `record-fields.mdx`.
fn record_fields_page() -> String {
    let mut out = frontmatter_with_sidebar(
        "Where each record field goes",
        "Record fields",
        "Each Athletic Standard record type's main data category, and the category each field of its data goes to when you share the record.",
        &[
            "record fields".to_string(),
            "field classification".to_string(),
            "data categories".to_string(),
            "sharing".to_string(),
            "permissions".to_string(),
        ],
    );
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    let levels: Vec<&str> = DetailLevel::ALL.iter().map(|level| level.as_str()).collect();
    let _ = writeln!(
        out,
        "[Data categories]({SITE_FOLDER}) explains the categories and their {} detail levels: {}. \
         Every record type except `calculation_result` has a main category at one of those levels. \
         A `calculation_result` goes to the categories of the records it was worked out from. \
         Each section below gives it, and lists the fields that go to another category or follow their own rule.",
        number_word(levels.len()),
        code_names(&levels)
    );
    out.push_str(
        "\nEvery other field goes with the record: it is shown whenever the record is shown. \
         A reference to a record the recipient cannot see is left out. \
         A named time zone (`source_time_zone`) anywhere in a record goes to the `location` category at the `summary` level.\n\n",
    );
    out.push_str(
        "A derived record is worked out from other records, such as a saved calculation from heart rate readings. \
         A coach, an app, or a service sees it only when they may also see the category of each of those records. \
         The one exception: a coach always sees a record they wrote, such as their own approval or nutrition target. \
         Its section names the fields that point to them.\n",
    );
    for record_type in RecordType::ALL {
        let _ = write!(out, "\n## `{record_type}`\n\n{}\n\n", record_main(*record_type));
        // A field whose parts each have their own rule is shown through
        // those parts, which follow it with dotted names.
        let rows: Vec<(String, String)> = all_field_rules(*record_type)
            .into_iter()
            .filter(|(_, value)| !matches!(value, FieldRule::Record | FieldRule::Parts(_)))
            .map(|(field, value)| (format!("`{field}`"), rule(value)))
            .collect();
        if rows.is_empty() {
            out.push_str("Every field goes with the record.\n");
        } else {
            out.push_str("Every field goes with the record, except these:\n\n");
            out.push_str(&name_list(&rows).join("\n"));
            out.push('\n');
        }
    }
    out
}

/// A small count in words, such as "three".
fn number_word(count: usize) -> String {
    match count {
        1 => "one".into(),
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        5 => "five".into(),
        other => other.to_string(),
    }
}

/// The text of `names.mdx`.
fn names_page() -> String {
    let mut out = frontmatter_with_sidebar(
        "Where each quantity and name goes",
        "Quantities and names",
        "The data category of each measured quantity, athlete report type, provider summary and score name, supplied field, and extension.",
        &[
            "quantities".to_string(),
            "report types".to_string(),
            "provider summaries".to_string(),
            "provider scores".to_string(),
            "supplied fields".to_string(),
            "extensions".to_string(),
            "data categories".to_string(),
        ],
    );
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    let _ = writeln!(
        out,
        "Some record types hold many kinds of data. For these, a quantity, a report type, or a name decides the category. \
         These lists give each one. A name they do not list is unclassified, and Athletic Standard never shares it. \
         [Where each record field goes]({}) lists the record types themselves.",
        site_link(RECORD_FIELDS_NAME, None)
    );
    // Every list on the page takes one layout: a table when every name fits
    // a phone's first column, or else a list.
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let code = |name: &str| format!("`{name}`");
    sections.push((
        "\n## Quantities\n\n### `point_measurement`\n\n".into(),
        PointMeasurementType::ALL
            .iter()
            .map(|quantity| (code(quantity.as_str()), class(point_quantity_class(*quantity))))
            .collect(),
    ));
    sections.push((
        "\n### `measurement_sample`\n\n".into(),
        SeriesQuantity::ALL
            .iter()
            .map(|quantity| (code(quantity.as_str()), class(series_quantity_class(*quantity))))
            .collect(),
    ));
    sections.push((
        "\n### `device_recording`\n\n".into(),
        RecordingQuantity::ALL
            .iter()
            .map(|quantity| {
                (
                    code(quantity.as_str()),
                    format!(
                        "in a workout: {}; outside a workout: {}",
                        class(recording_class(*quantity, true)),
                        class(recording_class(*quantity, false))
                    ),
                )
            })
            .collect(),
    ));
    sections.push((
        "\n## Athlete reports\n\n".into(),
        AthleteReportType::ALL
            .iter()
            .map(|report_type| (code(report_type.as_str()), class(report_type_class(*report_type))))
            .collect(),
    ));
    sections.push((
        format!(
            "\nA report that holds only a `note` goes to {}, unless it is an injury or illness report.\n\n## Provider summaries\n\n",
            class(record_class(RecordType::AthleteReport, &json(r#"{"report_type":"soreness"}"#)))
        ),
        names::PROVIDER_SUMMARIES.iter().map(|(name, value)| (code(name), name_class(*value))).collect(),
    ));
    sections.push((
        "\n## Provider scores\n\n".into(),
        names::PROVIDER_SCORES.iter().map(|(name, value)| (code(name), name_class(*value))).collect(),
    ));
    for (heading, list) in
        [("Source-reported summaries", names::SOURCE_SUMMARIES), ("Supplied fields", names::SUPPLIED_FIELDS)]
    {
        let mut first = true;
        let mut record_types: Vec<RecordType> = Vec::new();
        for (record_type, _, _) in list {
            if !record_types.contains(record_type) {
                record_types.push(*record_type);
            }
        }
        for record_type in record_types {
            let top = if first { format!("\n## {heading}\n\n") } else { String::new() };
            first = false;
            sections.push((
                format!("{top}\n### `{record_type}`\n\n"),
                list.iter()
                    .filter(|(owner, _, _)| *owner == record_type)
                    .map(|(_, name, value)| (code(name), name_class(*value)))
                    .collect(),
            ));
        }
    }
    let as_tables = sections.iter().all(|(_, rows)| fits_table(rows));
    for (index, (before, rows)) in sections.iter().enumerate() {
        let before = if index == 0 { before.clone() } else { before.trim_start_matches('\n').to_string() };
        out.push_str(&before);
        let lines = if as_tables { name_table("Name", "Category", rows) } else { name_list(rows) };
        out.push_str(&lines.join("\n"));
        out.push_str("\n\n");
    }
    out.push_str("## Extensions\n\nThese extension keys are part of their record. Any other key is unclassified.\n\n");
    for key in names::PUBLISHED_EXTENSIONS {
        let _ = writeln!(out, "- `{key}`");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::classify::derived_inputs;
    use super::*;

    /// A record ID for one field, so a test can tell the fields apart.
    fn id(field: &str) -> String {
        let number = INPUT_PATHS.iter().position(|known| *known == field).expect("a known field") + 1;
        format!("01930000-0000-7000-8000-{number:012}")
    }

    /// Every field any derived record type names its inputs in.
    const INPUT_PATHS: [&str; 9] = [
        "authorship.evidence",
        "benchmark_definition_id",
        "prediction",
        "benchmark_result",
        "prediction_result_link",
        "prediction_grade",
        "causes[].evidence",
        "nutrition_entry_id",
        "subjects",
    ];

    /// The top-level field a path starts with, such as `causes` for
    /// `causes[].evidence`.
    fn top(path: &str) -> &str {
        path.split(['.', '[']).next().unwrap_or(path)
    }

    /// A record type's data with a different record in each field of
    /// [`INPUT_PATHS`] that the record type has.
    fn data_with_every_input(record_type: RecordType) -> Value {
        let has = |path: &str| field_rules(record_type).iter().any(|(field, _)| *field == top(path));
        let reference = |path: &str| format!(r#"{{"record_id":"{}","revision":1}}"#, id(path));
        let mut fields: Vec<String> = Vec::new();
        for path in INPUT_PATHS.iter().copied().filter(|path| has(path)) {
            let value = match path {
                "authorship.evidence" => format!(r#"{{"evidence": [{}]}}"#, reference(path)),
                "causes[].evidence" => format!(r#"[{{"evidence": [{}]}}]"#, reference(path)),
                "benchmark_definition_id" | "nutrition_entry_id" => format!(r#""{}""#, id(path)),
                "subjects" => format!("[{}]", reference(path)),
                _ => reference(path),
            };
            fields.push(format!(r#""{}": {value}"#, top(path)));
        }
        json(&format!("{{{}}}", fields.join(", ")))
    }

    #[test]
    fn the_pages_name_the_fields_the_filter_reads_inputs_from() {
        for record_type in RecordType::ALL {
            for path in input_fields(*record_type) {
                assert!(INPUT_PATHS.contains(path), "{record_type}.{path} is not in the test's list");
                let has = field_rules(*record_type).iter().any(|(field, _)| *field == top(path));
                assert!(has, "{record_type} has no field {path}");
            }
            let mut read = derived_inputs(*record_type, &data_with_every_input(*record_type));
            read.sort();
            let mut named: Vec<String> = input_fields(*record_type).iter().map(|field| id(field)).collect();
            named.sort();
            assert_eq!(read, named, "{record_type}");
        }
    }

    /// Every default a section names, such as "summary is Optional", has an
    /// item in its area's list of defaults.
    #[test]
    fn every_default_a_section_names_is_in_its_areas_list() {
        let parts = parts();
        for group in groups() {
            let page = area_page(group, &parts);
            for line in page.lines().filter(|line| line.contains("For a coach: ")) {
                let defaults = &line[line.find("For a coach: ").unwrap()..];
                for sharing in SharingLevel::ALL {
                    let word = level(Some(*sharing));
                    let named = [format!("is {word}."), format!("is {word},")]
                        .iter()
                        .any(|text| defaults.contains(text.as_str()));
                    if named {
                        assert!(
                            page.contains(&format!("\n- **{word}**: ")),
                            "{group}: no list item for {word}: {line}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn area_pages_list_each_part_under_its_level() {
        let parts = parts();
        for group in groups() {
            let page = area_page(group, &parts);
            assert!(!page.contains("| Level |"), "{group} still has a level table");
            for part in parts
                .iter()
                .filter(|part| matches!(part.class, Class::In(category, _) if category_info(category).group == group))
            {
                assert!(
                    page.contains(&format!("\n- {}\n", part.text)) || page.ends_with(&format!("\n- {}\n", part.text)),
                    "{}",
                    part.text
                );
            }
        }
    }

    #[test]
    fn the_record_fields_page_lists_only_the_fields_with_their_own_rule() {
        let page = record_fields_page();
        assert!(!page.contains(": with the record\n"), "a plain field is listed");
        for record_type in RecordType::ALL {
            for (field, value) in all_field_rules(*record_type) {
                if !matches!(value, FieldRule::Record | FieldRule::Parts(_)) {
                    assert!(page.contains(&format!("- `{field}`: {}", rule(value))), "{record_type}.{field}");
                }
            }
        }
    }
}
