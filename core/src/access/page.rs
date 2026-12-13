//! `docs/reference/format/data-categories.mdx`, generated from the
//! classification table (D340, D365).

use std::fmt::Write;

use crate::mdx::{escape_cell, frontmatter, generated_note};
use crate::model::{AthleteReportType, PointMeasurementType, RecordType, RecordingQuantity, SeriesQuantity};

use super::category::{CategoryGroup, CategoryInfo, DetailLevel, SharingLevel, CATEGORIES};
use super::classify::{
    field_rules, is_derived, is_measured, point_quantity_class, recording_class, report_type_class,
    series_quantity_class, Class, FieldRule,
};
use super::names::{self, NameClass};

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

fn class(class: Class) -> String {
    match class {
        Class::In(category, DetailLevel::Detail) => format!("`{category}` detail"),
        Class::In(category, DetailLevel::Summary) => format!("`{category}` summary"),
        Class::In(category, DetailLevel::Status) => format!("`{category}` status"),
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
        FieldRule::FreeText => "free text: `personal_notes`".into(),
        FieldRule::Supplied => "by key (below)".into(),
        FieldRule::Summaries => "by name (below)".into(),
        FieldRule::Segments => "with the record; summaries by name".into(),
        FieldRule::Link => "a link: kept when the linked record is visible".into(),
        FieldRule::Links => "links: each kept when the linked record is visible".into(),
        FieldRule::Authorship => "with the record; another person's name is never shared".into(),
        FieldRule::Actor => "another person's name is never shared".into(),
        FieldRule::Preferences => "with the record; `communication` is free text".into(),
        FieldRule::SourceId => "always kept".into(),
    }
}

fn group_title(group: CategoryGroup) -> &'static str {
    match group {
        CategoryGroup::Training => "Training",
        CategoryGroup::RecoveryAndDailyLife => "Recovery and daily life",
        CategoryGroup::BodyAndNutrition => "Body and nutrition",
        CategoryGroup::Health => "Health",
        CategoryGroup::ReproductiveSexualAndSubstances => "Reproductive and sexual health, and substances",
        CategoryGroup::LocationPersonalAndSystem => "Location, personal, and system",
    }
}

fn record_main(record_type: RecordType) -> &'static str {
    match record_type {
        RecordType::PointMeasurement => "by `quantity` (below)",
        RecordType::MeasurementSample => "by `quantity` (below)",
        RecordType::DeviceRecording => "by `quantity` and workout link (below)",
        RecordType::ProviderSummary => "by `summary_type` (below)",
        RecordType::ProviderScore => "by `metric` (below)",
        RecordType::AthleteReport => "by `report_type` (below); only a note: `personal_notes`",
        RecordType::NutritionEntry => "`nutrition` summary; no reported items: `personal_notes`",
        RecordType::CalculationResult => "its inputs' categories only",
        _ => "",
    }
}

/// The page's path from the repository root.
pub const DATA_CATEGORIES_PAGE: &str = "docs/reference/format/data-categories.mdx";

/// A doc comment without its `Stored as` line, as one paragraph.
fn doc_text(doc: &str) -> String {
    doc.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("Stored as"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text of `docs/reference/format/data-categories.mdx`.
pub fn categories_page() -> String {
    let mut out = frontmatter(
        "Data categories",
        "Every data category in an ATH.FIT record, and where each part of each record goes when you share it with a coach, an app, or a service.",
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
    out.push_str(&generated_note("the classification table in `core/src/access/`", "the tables in `core/src/access/`"));
    out.push_str("\n\n");
    out.push_str(
        "Every part of an ATH.FIT record belongs to one data category, such as `daily_sleep` or `nutrition`. \
         A coach, an app, or a service sees a part only when its permission includes that category at the part's level. \
         You, the owner, always see the whole record.\n\n",
    );
    out.push_str(
        "Anything this page does not name is unclassified, and ATH never shares it. \
         This page is built from the same table that ATH uses to decide what to share, so the two cannot differ.\n",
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
    out.push_str("\n## Categories\n\nThe Summary and Detail columns give the default for a coach. A dash (—) means the category has no such level.\n");
    let mut group = None;
    for info in CATEGORIES {
        if group != Some(info.group) {
            group = Some(info.group);
            let _ = write!(
                out,
                "\n### {}\n\n| Category | Covers | Summary | Detail | What it reveals |\n|---|---|---|---|---|\n",
                group_title(info.group)
            );
        }
        let CategoryInfo { category, covers, reveals, summary, detail, .. } = info;
        let (summary_text, detail_text) = match category {
            super::category::Category::DataFreshness => ("Allowed (status)", "—"),
            _ => (level(*summary), level(*detail)),
        };
        let _ = writeln!(
            out,
            "| `{category}` | {} | {summary_text} | {detail_text} | {} |",
            escape_cell(covers),
            escape_cell(reveals.unwrap_or(""))
        );
    }
    out.push_str(
        "\n## Records\n\nEach record type's main category, and where each of its fields goes. \
         A derived record, worked out from other records, also needs the category of every record it was worked out from.\n",
    );
    for record_type in RecordType::ALL {
        let main = record_main(*record_type);
        let main = if main.is_empty() {
            class(super::classify::record_class(*record_type, &crate::json::Value::Null))
        } else {
            main.to_string()
        };
        let derived = if is_derived(*record_type) { " Derived: it also needs every input's category." } else { "" };
        let _ = write!(
            out,
            "\n### `{record_type}`\n\nMain category: {main}.{derived}\n\n| Field | Where it goes |\n|---|---|\n"
        );
        if is_measured(*record_type) {
            for field in [
                "source_id",
                "provider_record_id",
                "provider_reporting_periods",
                "received_at",
                "received_at_basis",
                "supplied_fields",
                "field_basis",
            ] {
                let value = super::classify::field_rule(*record_type, field).expect("shared fields are classified");
                let _ = writeln!(out, "| `{field}` | {} |", rule(value));
            }
        }
        for (field, value) in field_rules(*record_type) {
            let _ = writeln!(out, "| `{field}` | {} |", rule(*value));
        }
    }
    out.push_str(
        "\nA named time zone (`source_time_zone`) anywhere in a record is `location` summary. \
         A reference to a record the recipient cannot see is left out.\n",
    );
    out.push_str("\n## Quantities\n\n| Record type | Quantity | Category |\n|---|---|---|\n");
    for quantity in PointMeasurementType::ALL {
        let _ = writeln!(out, "| `point_measurement` | `{quantity}` | {} |", class(point_quantity_class(*quantity)));
    }
    for quantity in SeriesQuantity::ALL {
        let _ = writeln!(out, "| `measurement_sample` | `{quantity}` | {} |", class(series_quantity_class(*quantity)));
    }
    for quantity in RecordingQuantity::ALL {
        let _ = writeln!(
            out,
            "| `device_recording` | `{quantity}` | in a workout: {}; outside a workout: {} |",
            class(recording_class(*quantity, true)),
            class(recording_class(*quantity, false))
        );
    }
    out.push_str("\n## Athlete reports\n\n| `report_type` | Category |\n|---|---|\n");
    for report_type in AthleteReportType::ALL {
        let _ = writeln!(out, "| `{report_type}` | {} |", class(report_type_class(*report_type)));
    }
    out.push_str("\nA report with nothing but a note is `personal_notes`, except an injury or illness report.\n");
    out.push_str("\n## Provider summaries\n\n| `summary_type` | Category |\n|---|---|\n");
    for (name, value) in names::PROVIDER_SUMMARIES {
        let _ = writeln!(out, "| `{name}` | {} |", name_class(*value));
    }
    out.push_str("\n## Provider scores\n\n| `metric` | Category |\n|---|---|\n");
    for (name, value) in names::PROVIDER_SCORES {
        let _ = writeln!(out, "| `{name}` | {} |", name_class(*value));
    }
    out.push_str("\n## Source-reported summaries\n\n| Record type | `summary_type` | Category |\n|---|---|---|\n");
    for (record_type, name, value) in names::SOURCE_SUMMARIES {
        let _ = writeln!(out, "| `{record_type}` | `{name}` | {} |", name_class(*value));
    }
    out.push_str("\n## Supplied fields\n\n| Record type | Key | Category |\n|---|---|---|\n");
    for (record_type, name, value) in names::SUPPLIED_FIELDS {
        let _ = writeln!(out, "| `{record_type}` | `{name}` | {} |", name_class(*value));
    }
    out.push_str(
        "\n## Extensions\n\nThese extension keys are part of their record. Any other key is unclassified.\n\n",
    );
    for key in names::PUBLISHED_EXTENSIONS {
        let _ = writeln!(out, "- `{key}`");
    }
    out
}
