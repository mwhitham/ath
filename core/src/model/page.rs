//! `docs/reference/format/record-types.mdx`, generated from the record model
//! (D365).
//!
//! Every record type gets a section with what it is, its class, and a table
//! of its fields. The text comes from the model itself: the record type's doc
//! comment, each field's doc comment (`Field::description`), and the same
//! shapes, checks, and descriptions the JSON Schema is written from. So the
//! page cannot say something different from the validator or the schema.
//!
//! A named shape used in more than one place, such as the authorship of an
//! authored record, gets one section of its own under "Shared objects", and
//! each use links to it.

use std::fmt::Write;

use super::common::{calendar_date, database_id, iana_time_zone, record_id, utc_timestamp, RecordType};
use super::record::{current_record_variant, data_schema, revision_variant, RecordClass};
use super::schema::{Check, Field, Kind, SchemaRef, StringFormat};
use crate::mdx::{anchor, escape_cell, escape_text, frontmatter, generated_note, without_decision_numbers};

/// The page's path from the repository root.
pub const RECORD_TYPES_PAGE: &str = "docs/reference/format/record-types.mdx";

/// An enum with more values than this lists them below its table.
const ENUM_INLINE: usize = 8;

/// The deepest a nested field is shown, counting the top level as 1. A named
/// shape that would go deeper gets its own section under "Shared objects".
const MAX_DEPTH: usize = 2;

/// The classes in the order the page lists them.
const CLASSES: [RecordClass; 4] =
    [RecordClass::Measured, RecordClass::AthleteReported, RecordClass::Authored, RecordClass::Reference];

fn class_title(class: RecordClass) -> &'static str {
    match class {
        RecordClass::Measured => "Measured data",
        RecordClass::AthleteReported => "Athlete reports",
        RecordClass::Authored => "Authored work",
        RecordClass::Reference => "Reference records",
    }
}

fn class_meaning(class: RecordClass) -> &'static str {
    match class {
        RecordClass::Measured => {
            "A device or a provider's service measured it. It must name its source record in `source_id`."
        }
        RecordClass::AthleteReported => "The athlete said it. It cannot name a source, because no device measured it.",
        RecordClass::Authored => {
            "Someone wrote it: the athlete, a coach, an agent, or a tool. Plans, predictions, and saved results are authored work."
        }
        RecordClass::Reference => "It describes the athlete, or where measured data came from.",
    }
}

fn address(schema: SchemaRef) -> usize {
    schema as *const _ as usize
}

/// The text of `docs/reference/format/record-types.mdx`.
pub fn record_types_page() -> String {
    let shared = shared_shapes();
    let count = RecordType::ALL.len();
    let mut out = frontmatter(
        "Record types",
        "Every record type in an ATH.FIT record: what it holds, whether it is measured data or an athlete report, and each field.",
        &[
            "record types".to_string(),
            "record format".to_string(),
            "data model".to_string(),
            "record fields".to_string(),
            "two-tier wall".to_string(),
            "measured data".to_string(),
            "athlete reports".to_string(),
        ],
    );
    out.push('\n');
    out.push_str(&generated_note(
        "the record model in `core/src/model/`",
        "the doc comments and shapes in `core/src/model/`",
    ));
    out.push_str("\n\n");
    let _ = writeln!(
        out,
        "ATH.FIT stores your training data as records, and each record has one of {count} record types. \
         The type says what the record holds and which fields its `data` has. \
         This page lists every record type and every field."
    );
    out.push_str(
        "\nThis page is built from the code that checks each record. \
         The published JSON Schema, a file that other programs use to check records, comes from the same code. \
         So the fields, types, and rules here are the ones ATH checks.\n",
    );

    out.push_str("\n## Measured data and athlete reports\n\n");
    out.push_str(
        "ATH keeps two kinds of fact apart, a rule called the two-tier wall. \
         A measured record comes from a device or a provider's service, and it must name its source. \
         An athlete report is what the athlete said, and it can never name a source.\n\n",
    );
    out.push_str("| Class | What it means | Record types |\n| --- | --- | --- |\n");
    for class in CLASSES {
        let types: Vec<String> = RecordType::ALL
            .iter()
            .filter(|record_type| record_type.class() == class)
            .map(|record_type| format!("[`{record_type}`](#{})", anchor(record_type.as_str())))
            .collect();
        let _ =
            writeln!(out, "| {} | {} | {} |", class_title(class), escape_cell(class_meaning(class)), types.join(", "));
    }

    out.push_str("\n## How to read the field tables\n\n");
    out.push_str(
        "Each table lists a field's name, its type, whether it is required, and what it holds. \
         A name with a dot, such as `preferences.communication`, is a field inside another field. \
         A name with `[]`, such as `laps[].start`, is a field of each item in a list.\n\n",
    );
    out.push_str(
        "\"Required\" means the field must be there whenever the object around it is there. \
         ATH refuses a field that its table does not list. \
         Extra values go in `extensions` instead.\n\n",
    );
    out.push_str(
        "Some objects appear in many record types, such as the authorship of authored work. \
         Each of these is listed once under [Shared objects](#shared-objects), and the tables link to it.\n",
    );

    out.push_str("\n## Value types\n\n");
    out.push_str(
        "Some text fields have a fixed format. The tables name them with these types. \
         The second column is the description the JSON Schema gives.\n\n",
    );
    out.push_str("| Type | JSON Schema description | Example |\n| --- | --- | --- |\n");
    for (name, schema, example) in [
        ("record ID", record_id(), "`01890f3e-e7d3-7cc0-88c8-000000000001`"),
        ("database ID", database_id(), "`01890f3e-e7d3-7cc0-88c8-0000000000ff`"),
        ("UTC time", utc_timestamp(), "`2026-12-08T06:30:00.000Z`"),
        ("calendar date", calendar_date(), "`2026-12-08`"),
        ("time zone name", iana_time_zone(), "`Europe/London`"),
    ] {
        let _ = writeln!(out, "| {name} | {} | {example} |", escape_cell(schema.description.unwrap_or("")));
    }

    out.push_str("\n## Fields every record has\n\n");
    out.push_str(
        "Every record has these fields around its `data`. \
         The record type sections below list the fields of `data`.\n\n",
    );
    out.push_str(&field_table(current_record_variant(RecordType::AthleteProfile).fields(), &shared, None, true));

    out.push_str("\n## Fields every revision has\n\n");
    out.push_str(
        "ATH keeps each earlier version of a record as a revision. \
         A correction adds a revision, and the earlier ones stay.\n\n",
    );
    out.push_str(&field_table(revision_variant(RecordType::AthleteProfile).fields(), &shared, None, true));

    for class in CLASSES {
        let _ = write!(out, "\n## {}\n\n{}\n", class_title(class), class_meaning(class));
        for record_type in RecordType::ALL.iter().filter(|record_type| record_type.class() == class) {
            out.push_str(&record_type_section(*record_type, &shared));
        }
    }

    out.push_str("\n## Shared objects\n\n");
    out.push_str("These objects appear in more than one place. Each field that holds one links here.\n");
    for schema in &shared {
        let name = schema.name.unwrap_or_default();
        let _ = write!(out, "\n### `{name}`\n\n");
        let doc = description(schema.doc);
        if !doc.is_empty() {
            out.push_str(&escape_text(&doc));
            out.push_str("\n\n");
        }
        out.push_str(&field_table(schema.fields(), &shared, Some(*schema), false));
    }
    out
}

fn record_type_section(record_type: RecordType, shared: &[SchemaRef]) -> String {
    let mut out = format!("\n### `{record_type}`\n\n");
    let what: Vec<&str> = record_type
        .doc()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("Stored as"))
        .collect();
    if !what.is_empty() {
        out.push_str(&escape_text(&without_decision_numbers(&what.join(" "))));
        out.push(' ');
    }
    out.push_str(match record_type.class() {
        RecordClass::Measured => "Measured data: it must name its source in `source_id`.",
        RecordClass::AthleteReported => "An athlete report: it cannot name a source.",
        RecordClass::Authored => "Authored work.",
        RecordClass::Reference => "A reference record.",
    });
    if record_type.coach_may_write() {
        out.push_str(" A coach can write and change this record type.");
    }
    out.push_str("\n\n");
    out.push_str(&field_table(data_schema(record_type).fields(), shared, None, false));
    out
}

/// The named object shapes that get their own section, by name: each one that
/// appears more than once across the record envelopes and every record type's
/// data, and each one that would sit deeper than [`MAX_DEPTH`] in a table.
fn shared_shapes() -> Vec<SchemaRef> {
    let mut shared = repeated_shapes();
    loop {
        let mut tables: Vec<(Vec<Entry>, Option<SchemaRef>)> = vec![
            (entries(current_record_variant(RecordType::AthleteProfile).fields()), None),
            (entries(revision_variant(RecordType::AthleteProfile).fields()), None),
        ];
        tables.extend(RecordType::ALL.iter().map(|record_type| (entries(data_schema(*record_type).fields()), None)));
        tables.extend(shared.iter().map(|schema| (entries(schema.fields()), Some(*schema))));
        let mut deep = Vec::new();
        for (entries, own) in &tables {
            let mut stack: Vec<usize> = own.map(address).into_iter().collect();
            deep_shapes(entries, 1, own.is_none(), &mut stack, &shared, &mut deep);
        }
        if deep.is_empty() {
            break;
        }
        for schema in deep {
            if !shared.iter().any(|known| address(known) == address(schema)) {
                shared.push(schema);
            }
        }
    }
    shared.sort_by_key(|schema| schema.name.unwrap_or_default());
    shared
}

/// The named objects a table would need to show deeper than [`MAX_DEPTH`].
fn deep_shapes(
    entries: &[Entry],
    depth: usize,
    envelope: bool,
    stack: &mut Vec<usize>,
    shared: &[SchemaRef],
    out: &mut Vec<SchemaRef>,
) {
    for entry in entries {
        let [schema] = entry.schemas.as_slice() else { continue };
        if envelope && depth == 1 && entry.name == "data" {
            continue;
        }
        let Some(inner) = inner_shape(schema) else { continue };
        if stack.contains(&address(inner)) || shared.iter().any(|known| address(known) == address(inner)) {
            continue;
        }
        if depth >= MAX_DEPTH {
            if inner.name.is_some() && matches!(inner.kind, Kind::Object { .. }) {
                out.push(inner);
            }
            continue;
        }
        stack.push(address(inner));
        let (children, _) = merged_entries(inner);
        deep_shapes(&children, depth + 1, false, stack, shared, out);
        stack.pop();
    }
}

/// The named object shapes that appear more than once across the record
/// envelopes and every record type's data.
fn repeated_shapes() -> Vec<SchemaRef> {
    let mut seen: Vec<(SchemaRef, usize)> = Vec::new();
    let envelopes = [current_record_variant(RecordType::AthleteProfile), revision_variant(RecordType::AthleteProfile)];
    let mut roots: Vec<SchemaRef> = envelopes
        .iter()
        .flat_map(|envelope| envelope.fields())
        .filter(|field| field.name != "data")
        .map(|field| field.schema)
        .collect();
    roots.extend(RecordType::ALL.iter().map(|record_type| data_schema(*record_type)));
    for root in roots {
        let mut stack = Vec::new();
        match &root.kind {
            Kind::Object { fields } => {
                for field in fields {
                    count_shapes(field.schema, &mut stack, &mut seen);
                }
            }
            _ => count_shapes(root, &mut stack, &mut seen),
        }
    }
    seen.into_iter().filter(|(_, uses)| *uses > 1).map(|(schema, _)| schema).collect()
}

/// Count each named object inside `schema`, and inside those, once per use.
fn count_shapes(schema: SchemaRef, stack: &mut Vec<usize>, seen: &mut Vec<(SchemaRef, usize)>) {
    let Some(inner) = inner_shape(schema) else { return };
    if stack.contains(&address(inner)) {
        return;
    }
    if inner.name.is_some() && matches!(inner.kind, Kind::Object { .. }) {
        match seen.iter_mut().find(|(known, _)| address(known) == address(inner)) {
            Some((_, uses)) => {
                *uses += 1;
                return;
            }
            None => seen.push((inner, 1)),
        }
    }
    stack.push(address(inner));
    let (children, _) = merged_entries(inner);
    for child in &children {
        for schema in &child.schemas {
            count_shapes(schema, stack, seen);
        }
    }
    stack.pop();
}

/// One row of a field table.
struct Row {
    name: String,
    type_text: String,
    required: bool,
    description: String,
}

/// One field to show: a field of an object, or a field that one or more
/// options of a union have, listed once.
struct Entry {
    name: &'static str,
    /// The field's shapes. A field of a union can have a different shape in
    /// each option, such as a different `author_type` text.
    schemas: Vec<SchemaRef>,
    optional: bool,
    description: &'static str,
    /// The options of a discriminated union that have the field, when not
    /// every option does.
    only_when: Vec<&'static str>,
}

fn entries(fields: &[Field]) -> Vec<Entry> {
    fields
        .iter()
        .map(|field| Entry {
            name: field.name,
            schemas: vec![field.schema],
            optional: field.optional,
            description: field.description,
            only_when: Vec::new(),
        })
        .collect()
}

/// The fields of an object, or of every option of a union of objects, each
/// listed once, and the field that names the option of a discriminated union.
fn merged_entries(schema: SchemaRef) -> (Vec<Entry>, Option<&'static str>) {
    let (options, key): (Vec<(&'static str, SchemaRef)>, Option<&'static str>) = match &schema.kind {
        Kind::Object { fields } => return (entries(fields), None),
        Kind::Discriminated { key, options } => (options.clone(), Some(*key)),
        Kind::Union(options) => (options.iter().map(|option| ("", *option)).collect(), None),
        _ => return (Vec::new(), None),
    };
    let mut names: Vec<&'static str> = Vec::new();
    for (_, option) in &options {
        for field in option.fields() {
            if !names.contains(&field.name) {
                names.push(field.name);
            }
        }
    }
    let mut out = Vec::new();
    for name in names {
        let present: Vec<(&'static str, &Field)> = options
            .iter()
            .filter_map(|(tag, option)| {
                option.fields().iter().find(|field| field.name == name).map(|field| (*tag, field))
            })
            .collect();
        let every_option = present.len() == options.len();
        out.push(Entry {
            name,
            schemas: present.iter().map(|(_, field)| field.schema).collect(),
            optional: !(every_option && present.iter().all(|(_, field)| !field.optional)),
            description: present[0].1.description,
            only_when: if every_option || key.is_none() {
                Vec::new()
            } else {
                present.iter().map(|(tag, _)| *tag).collect()
            },
        });
    }
    (out, key)
}

/// What a table walk needs to carry.
struct Walk<'a> {
    shared: &'a [SchemaRef],
    /// True for an envelope table, whose `data` field is not expanded.
    envelope: bool,
    /// The shapes being expanded, so a shape inside itself is not expanded again.
    stack: Vec<usize>,
    rows: Vec<Row>,
    long_enums: Vec<(String, &'static [&'static str])>,
}

/// A field table: nested fields get their own rows, a shared shape links to
/// its section, and long enums are listed below the table. `own` is the
/// shared shape the table belongs to, which is expanded here.
fn field_table(fields: &[Field], shared: &[SchemaRef], own: Option<SchemaRef>, envelope: bool) -> String {
    let mut walk = Walk {
        shared,
        envelope,
        stack: own.map(address).into_iter().collect(),
        rows: Vec::new(),
        long_enums: Vec::new(),
    };
    collect(&entries(fields), None, "", 1, &mut walk);
    let mut out = String::from("| Field | Type | Required | What it holds |\n| --- | --- | --- | --- |\n");
    for row in &walk.rows {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} |",
            row.name,
            escape_cell(&row.type_text),
            if row.required { "Yes" } else { "No" },
            escape_cell(&row.description)
        );
    }
    for (name, values) in &walk.long_enums {
        let list = values.iter().map(|value| format!("`{value}`")).collect::<Vec<_>>().join(", ");
        let _ = write!(out, "\nValues of `{name}`: {list}.\n");
    }
    out
}

fn collect(entries: &[Entry], key: Option<&'static str>, prefix: &str, depth: usize, walk: &mut Walk) {
    for entry in entries {
        let name = format!("{prefix}{}", entry.name);
        let mut description = description(entry.description);
        if let (Some(key), false) = (key, entry.only_when.is_empty()) {
            let tags: Vec<String> = entry.only_when.iter().map(|tag| format!("`{tag}`")).collect();
            let tags = match tags.len() {
                1 => tags[0].clone(),
                count => format!("{} or {}", tags[..count - 1].join(", "), tags[count - 1]),
            };
            if !description.is_empty() {
                description.push(' ');
            }
            description.push_str(&format!("Only when `{key}` is {tags}."));
        }
        let mut types: Vec<String> = Vec::new();
        for schema in &entry.schemas {
            let text = type_text(schema, walk.shared);
            if !types.contains(&text) {
                types.push(text);
            }
        }
        walk.rows.push(Row {
            name: name.clone(),
            type_text: types.join(" or "),
            required: !entry.optional,
            description,
        });
        let [schema] = entry.schemas.as_slice() else { continue };
        if let Some(values) = long_enum(schema) {
            walk.long_enums.push((name.clone(), values));
        }
        if depth >= MAX_DEPTH || walk.envelope && depth == 1 && entry.name == "data" {
            continue;
        }
        let Some(inner) = inner_shape(schema) else { continue };
        if walk.stack.contains(&address(inner)) || walk.shared.iter().any(|known| address(known) == address(inner)) {
            continue;
        }
        let child_prefix = if is_list(schema) { format!("{name}[].") } else { format!("{name}.") };
        walk.stack.push(address(inner));
        let (children, child_key) = merged_entries(inner);
        collect(&children, child_key, &child_prefix, depth + 1, walk);
        walk.stack.pop();
    }
}

/// The enum values of a shape with more than [`ENUM_INLINE`] of them, looking
/// through lists and `null`.
fn long_enum(schema: SchemaRef) -> Option<&'static [&'static str]> {
    match &schema.kind {
        Kind::Enum(options) if options.len() > ENUM_INLINE => Some(options),
        Kind::Nullable(inner) | Kind::Array(inner) => long_enum(inner),
        _ => None,
    }
}

/// The object, or union of objects, inside a field, looking through lists and
/// `null`.
fn inner_shape(schema: SchemaRef) -> Option<SchemaRef> {
    match &schema.kind {
        Kind::Object { .. } | Kind::Discriminated { .. } => Some(schema),
        Kind::Union(options) if options.iter().all(|option| matches!(option.kind, Kind::Object { .. })) => Some(schema),
        Kind::Nullable(inner) | Kind::Array(inner) => inner_shape(inner),
        _ => None,
    }
}

/// True when the object inside a field is in a list.
fn is_list(schema: SchemaRef) -> bool {
    match &schema.kind {
        Kind::Array(_) => true,
        Kind::Nullable(inner) => is_list(inner),
        _ => false,
    }
}

/// A doc comment as one paragraph, without decision numbers.
fn description(doc: &str) -> String {
    let text = doc.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
    without_decision_numbers(&text)
}

fn number_text(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// The limits of a number shape in words, such as `, 1 to 10`.
fn range_text(minimum: Option<(f64, bool)>, maximum: Option<(f64, bool)>) -> String {
    let low = minimum.map(|(value, inclusive)| {
        if inclusive {
            format!("{} or more", number_text(value))
        } else {
            format!("above {}", number_text(value))
        }
    });
    let high = maximum.map(|(value, inclusive)| {
        if inclusive {
            format!("{} or less", number_text(value))
        } else {
            format!("below {}", number_text(value))
        }
    });
    match (minimum, maximum, low, high) {
        (Some((low, true)), Some((high, true)), _, _) => format!(", {} to {}", number_text(low), number_text(high)),
        (_, _, Some(low), Some(high)) => format!(", {low} and {high}"),
        (_, _, Some(text), None) | (_, _, None, Some(text)) => format!(", {text}"),
        _ => String::new(),
    }
}

/// The type of a shape in plain words, from the checks the JSON Schema is
/// written from. A shared shape is a link to its section.
fn type_text(schema: SchemaRef, shared: &[SchemaRef]) -> String {
    for (name, known) in [
        ("record ID", record_id()),
        ("database ID", database_id()),
        ("UTC time", utc_timestamp()),
        ("calendar date", calendar_date()),
        ("time zone name", iana_time_zone()),
    ] {
        if std::ptr::eq(schema, known) {
            return name.to_string();
        }
    }
    match &schema.kind {
        Kind::String => {
            let mut minimum = None;
            let mut maximum = None;
            for check in &schema.checks {
                match check {
                    Check::Format(StringFormat::DateTimeMillisUtc) => return "UTC time".into(),
                    Check::Format(StringFormat::Date) => return "calendar date".into(),
                    Check::MinLength(length) => minimum = Some(*length),
                    Check::MaxLength(length) => maximum = Some(*length),
                    _ => {}
                }
            }
            match (minimum, maximum) {
                (Some(1), Some(maximum)) => format!("text, 1 to {maximum} characters"),
                (Some(1), None) => "text, not empty".into(),
                (_, Some(maximum)) => format!("text, up to {maximum} characters"),
                _ => "text".into(),
            }
        }
        Kind::Number { integer } => {
            let mut minimum = None;
            let mut maximum = None;
            for check in &schema.checks {
                match check {
                    Check::Minimum { value, inclusive } => minimum = Some((*value, *inclusive)),
                    Check::Maximum { value, inclusive } => maximum = Some((*value, *inclusive)),
                    _ => {}
                }
            }
            let base = if *integer { "whole number" } else { "number" };
            format!("{base}{}", range_text(minimum, maximum))
        }
        Kind::Boolean => "true or false".into(),
        Kind::Null => "`null`".into(),
        Kind::Enum(options) if options.len() > ENUM_INLINE => format!("one of {} names, listed below", options.len()),
        Kind::Enum(options) => {
            format!("one of {}", options.iter().map(|option| format!("`{option}`")).collect::<Vec<_>>().join(", "))
        }
        Kind::Literal(value) => format!("`{value}`"),
        Kind::Object { .. } => match schema.name {
            Some(name) if shared.iter().any(|known| std::ptr::eq(*known, schema)) => {
                format!("[`{name}`](#{})", anchor(name))
            }
            _ => "object".into(),
        },
        Kind::Array(items) => format!("list of {}", type_text(items, shared)),
        Kind::Record { value, .. } => format!("object of named values, each {}", type_text(value, shared)),
        Kind::Union(options) => {
            let mut texts: Vec<String> = Vec::new();
            for option in options {
                let text = type_text(option, shared);
                if !texts.contains(&text) {
                    texts.push(text);
                }
            }
            texts.join(" or ")
        }
        Kind::Discriminated { key, options } => format!("object, one of {} shapes chosen by `{key}`", options.len()),
        Kind::Nullable(inner) => format!("{} or `null`", type_text(inner, shared)),
        Kind::Json => "any JSON value".into(),
        Kind::ExtensionValue => "extension value".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_record_type_and_its_data_fields_are_on_the_page() {
        let page = record_types_page();
        assert!(page.starts_with("---\ntitle: \"Record types\"\n"));
        for record_type in RecordType::ALL {
            assert!(page.contains(&format!("\n### `{record_type}`\n")), "{record_type}");
            for field in data_schema(*record_type).fields() {
                assert!(page.contains(&format!("| `{}` |", field.name)), "{record_type}.{}", field.name);
            }
        }
    }

    #[test]
    fn every_data_field_has_a_description() {
        for record_type in RecordType::ALL {
            for field in data_schema(*record_type).fields() {
                assert!(!field.description.trim().is_empty(), "{record_type}.{} has no doc comment", field.name);
            }
        }
    }

    #[test]
    fn shared_shapes_have_their_own_anchors() {
        let shared = shared_shapes();
        assert!(shared.iter().any(|schema| schema.name == Some("AuthoredRecordMetadata")));
        for schema in shared {
            let name = anchor(schema.name.unwrap());
            assert!(RecordType::ALL.iter().all(|record_type| anchor(record_type.as_str()) != name), "{name}");
        }
    }

    #[test]
    fn the_page_has_no_decision_numbers() {
        assert_eq!(crate::mdx::decision_numbers(&record_types_page()), Vec::<String>::new());
    }
}
