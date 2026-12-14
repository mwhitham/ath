//! The data category pages of the docs site,
//! `docs/reference/format/data-categories/*.mdx`, generated from the
//! classification table (D340, D365).
//!
//! `index.mdx` says what a data category is, lists the detail levels and the
//! sharing levels, and lists every category with a link to its area. Each
//! area, as [`CategoryGroup`] names them, gets a page named with hyphens, such
//! as `recovery-and-daily-life.mdx`: its categories, and every part of a
//! record in each. `record-fields.mdx` lists each record type's main category
//! and where each of its fields goes. `names.mdx` lists the category of each
//! quantity, report type, summary name, score name, supplied field, and
//! extension. All of it comes from the tables the access filter uses to decide
//! what to share.

use std::fmt::Write;

use crate::json::Value;
use crate::mdx::{
    anchor, escape_cell, escape_text, fits_table, frontmatter, frontmatter_with_sidebar, generated_note, name_list,
    name_table, Page,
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

fn class(class: Class) -> String {
    match class {
        Class::In(category, DetailLevel::Detail) => format!("{} detail", category_link(category)),
        Class::In(category, DetailLevel::Summary) => format!("{} summary", category_link(category)),
        Class::In(category, DetailLevel::Status) => format!("{} status", category_link(category)),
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
        FieldRule::FreeText => format!("free text: {}", category_link(Category::PersonalNotes)),
        FieldRule::Supplied => {
            format!("by key; see [Supplied fields]({})", site_link(NAMES_NAME, Some("Supplied fields")))
        }
        FieldRule::Summaries => format!(
            "by name; see [Source-reported summaries]({})",
            site_link(NAMES_NAME, Some("Source-reported summaries"))
        ),
        FieldRule::Segments => "with the record; summaries by name".into(),
        FieldRule::Link => "a link: kept when the linked record is visible".into(),
        FieldRule::Links => "links: each kept when the linked record is visible".into(),
        FieldRule::Authorship => "with the record; another person's name is never shared".into(),
        FieldRule::Actor => "another person's name is never shared".into(),
        FieldRule::Parts(_) => "each part by its own rule, in the rows below".into(),
        FieldRule::SourceId => "always kept".into(),
    }
}

/// The area's heading, and the menu title of its page.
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

fn record_main(record_type: RecordType) -> String {
    let names_section = |heading: &str| format!("[{heading}]({})", site_link(NAMES_NAME, Some(heading)));
    match record_type {
        RecordType::PointMeasurement | RecordType::MeasurementSample => {
            format!("by `quantity`; see {}", names_section("Quantities"))
        }
        RecordType::DeviceRecording => format!("by `quantity` and workout link; see {}", names_section("Quantities")),
        RecordType::ProviderSummary => format!("by `summary_type`; see {}", names_section("Provider summaries")),
        RecordType::ProviderScore => format!("by `metric`; see {}", names_section("Provider scores")),
        RecordType::AthleteReport => format!(
            "by `report_type`; see {}; only a note: {}",
            names_section("Athlete reports"),
            category_link(Category::PersonalNotes)
        ),
        RecordType::NutritionEntry => format!(
            "{} summary; no reported items: {}",
            category_link(Category::Nutrition),
            category_link(Category::PersonalNotes)
        ),
        RecordType::CalculationResult => "its inputs' categories only".into(),
        _ => class(record_class(record_type, &Value::Null)),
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

/// The text of the Summary and Detail cells of a category.
fn default_cells(info: &CategoryInfo) -> (&'static str, &'static str) {
    match info.category {
        Category::DataFreshness => ("Allowed (status)", "—"),
        _ => (level(info.summary), level(info.detail)),
    }
}

/// A category's defaults for a coach in a sentence, such as "For a coach:
/// summary is Allowed, detail is Restricted." A dash in [`default_cells`]
/// means the category has no such level.
fn defaults_sentence(info: &CategoryInfo) -> String {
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
    let mut out = frontmatter(
        "Data categories",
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
                    push(point_quantity_class(*quantity), format!("{record} with `quantity` `{quantity}`"));
                }
            }
            RecordType::MeasurementSample => {
                for quantity in SeriesQuantity::ALL {
                    push(series_quantity_class(*quantity), format!("{record} with `quantity` `{quantity}`"));
                }
            }
            RecordType::DeviceRecording => {
                for quantity in RecordingQuantity::ALL {
                    let inside = recording_class(*quantity, true);
                    let outside = recording_class(*quantity, false);
                    if inside == outside {
                        push(inside, format!("{record} with `quantity` `{quantity}`"));
                    } else {
                        push(inside, format!("{record} with `quantity` `{quantity}`, in a workout"));
                        push(outside, format!("{record} with `quantity` `{quantity}`, outside a workout"));
                    }
                }
            }
            RecordType::ProviderSummary => {
                for (name, _) in names::PROVIDER_SUMMARIES {
                    push(names::provider_summary_class(name), format!("{record} with `summary_type` `{name}`"));
                }
            }
            RecordType::ProviderScore => {
                for (name, _) in names::PROVIDER_SCORES {
                    push(names::provider_score_class(name), format!("{record} with `metric` `{name}`"));
                }
            }
            RecordType::AthleteReport => {
                for report_type in AthleteReportType::ALL {
                    push(report_type_class(*report_type), format!("{record} with `report_type` `{report_type}`"));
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
                let derived = if is_derived(record_type) { ", which also needs every input's category" } else { "" };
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

fn level_text(value: Class) -> String {
    match value {
        Class::In(_, detail) => format!("`{detail}`"),
        Class::NeverShared => "never shared".into(),
        Class::Unclassified => "unclassified".into(),
    }
}

/// The text of one area's page.
fn area_page(group: CategoryGroup, parts: &[Part]) -> String {
    let title = group_title(group);
    let infos: Vec<&CategoryInfo> = CATEGORIES.iter().filter(|info| info.group == group).collect();
    let mut keywords: Vec<String> = vec![format!("{} data", title.to_lowercase()), "data categories".to_string()];
    keywords.extend(infos.iter().map(|info| info.category.as_str().to_string()));
    let mut out = frontmatter_with_sidebar(
        &format!("{title} data categories"),
        title,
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
         Each section lists every part of a record in the category, and the level a permission needs to show it. \
         [Data categories]({SITE_FOLDER}) explains the detail levels and the sharing levels.",
        title.to_lowercase()
    );
    out.push_str("\nEach section also gives the category's default for a coach at the summary and detail levels.\n\n");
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
            out.push_str("No part of a record is in this category.\n");
            continue;
        }
        let rows: Vec<(String, String)> = rows.iter().map(|part| (level_text(part.class), part.text.clone())).collect();
        out.push_str(&name_table("Level", "Part of a record", &rows).join("\n"));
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
    out.push_str(
        "Every Athletic Standard record type has a main data category. \
         Each field of its data goes with the record, goes to another category, or follows its own rule, as the lists below say. \
         A derived record, worked out from other records, also needs the category of every record it was worked out from.\n\n",
    );
    let _ = writeln!(
        out,
        "A named time zone (`source_time_zone`) anywhere in a record is `location` summary. \
         A reference to a record the recipient cannot see is left out. \
         [Data categories]({SITE_FOLDER}) explains the categories and the detail levels."
    );
    for record_type in RecordType::ALL {
        let main = record_main(*record_type);
        let derived = if is_derived(*record_type) { " Derived: it also needs every input's category." } else { "" };
        let _ = write!(out, "\n## `{record_type}`\n\nMain category: {main}.{derived}\n\n");
        let rows: Vec<(String, String)> = all_field_rules(*record_type)
            .into_iter()
            .map(|(field, value)| (format!("`{field}`"), rule(value)))
            .collect();
        out.push_str(&name_list(&rows).join("\n"));
        out.push('\n');
    }
    out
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
        "\nA report with nothing but a note is `personal_notes`, except an injury or illness report.\n\n## Provider summaries\n\n".into(),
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
