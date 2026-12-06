//! `docs/data-categories.md`, generated from the classification table (D340).

use std::fmt::Write;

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

/// The text of `docs/data-categories.md`.
pub fn categories_page() -> String {
    let mut out = String::new();
    out.push_str("# Data categories\n\n");
    out.push_str(
        "This page is generated from `core/src/access/` by `cargo test --test generated`. Do not\nedit it by hand.\n\n",
    );
    out.push_str("Every part of a record belongs to one data category. A coach, an app, or a service\nsees a part only when its permission includes that category at the part's level\n(D339, D340). The owner always sees the whole record. Anything this page does not\nname is unclassified and is never shared.\n\n");
    out.push_str("Levels: `status` shows only whether data exists and when it last arrived;\n`summary` shows one value per day or per session; `detail` shows every reading. Each\nlevel includes the ones before it. A category whose records have no readings shows the\nsame records at summary and detail.\n\n");
    out.push_str("## Categories\n\nDefault levels for a coach are written summary / detail. \"—\" means the category has\nno such level.\n");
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
        let _ =
            writeln!(out, "| `{category}` | {covers} | {summary_text} | {detail_text} | {} |", reveals.unwrap_or(""));
    }
    out.push_str("\n## Records\n\nEach record type's main category, and where each of its fields goes. A derived\nrecord also needs every input's category (D341).\n");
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
    out.push_str("\nA named time zone (`source_time_zone`) anywhere in a record is `location` summary.\nA reference to a record the recipient cannot see is left out.\n");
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
    out.push_str(
        "\nA report with nothing but a note is `personal_notes`, except an injury or illness\nreport (D342).\n",
    );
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
