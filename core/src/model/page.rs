//! The record type pages of the docs site,
//! `docs/reference/format/record-types/*.mdx`, generated from the record model
//! (D365).
//!
//! `index.mdx` says what a record type is, explains the four classes, and
//! lists every record type by class. Each record type gets its own page, named
//! with hyphens, such as `workout-session.mdx`: what it is, its class, and a
//! list of the fields of its `data`. `fields-every-record-has.mdx` lists the
//! fields around the data of every record and every revision, the value types
//! the lists use, and how to read the lists.
//!
//! Each field is a Mintlify `ResponseField`: its name, its type in plain words,
//! a "required" mark, and what it holds. A field list fits a phone, where a
//! table of four columns would scroll sideways.
//!
//! The text comes from the model itself: the record type's doc comment, each
//! field's doc comment (`Field::description`), and the same shapes, checks,
//! and descriptions the JSON Schema is written from. So the pages cannot say
//! something different from the validator or the schema.
//!
//! A named shape used in more than one place, such as the authorship of an
//! authored record, gets one section of its own on `shared-objects.mdx`, and
//! each use links to it.

use std::fmt::Write;

use super::common::{calendar_date, database_id, iana_time_zone, record_id, utc_timestamp, RecordType};
use super::record::{current_record_variant, data_schema, revision_variant, RecordClass};
use super::schema::{Check, Field, Kind, SchemaRef, StringFormat};
use crate::mdx::{
    anchor, escape_cell, escape_text, fits_table, frontmatter, frontmatter_with_sidebar, generated_note, name_list,
    name_table, sentence, without_decision_numbers, Page, DESCRIPTION_LIMIT,
};

/// The folder the pages are written to, from the repository root.
pub const PAGES_FOLDER: &str = "docs/reference/format/record-types";

/// Where the pages live on the site.
const SITE_FOLDER: &str = "/reference/format/record-types";

/// The page file name of the overview.
pub const INDEX_NAME: &str = "index";

/// The page file name of the fields around every record's data.
pub const FIELDS_NAME: &str = "fields-every-record-has";

/// The page file name of the shared objects.
pub const SHARED_NAME: &str = "shared-objects";

/// The deepest a nested field is shown, counting the top level as 1. A named
/// shape that would go deeper gets its own section on the shared objects page.
const MAX_DEPTH: usize = 2;

/// The classes in the order the pages list them.
const CLASSES: [RecordClass; 4] =
    [RecordClass::Measured, RecordClass::AthleteReported, RecordClass::Authored, RecordClass::Reference];

/// The class's heading on the overview, and the menu group of its pages.
pub fn class_title(class: RecordClass) -> &'static str {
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

/// The class sentence on a record type's page, with a link to the class on
/// the overview.
fn class_sentence(class: RecordClass) -> String {
    let link = format!("{SITE_FOLDER}#{}", anchor(class_title(class)));
    match class {
        RecordClass::Measured => format!("It is [measured data]({link}), so it must name its source in `source_id`."),
        RecordClass::AthleteReported => format!("It is an [athlete report]({link}), so it cannot name a source."),
        RecordClass::Authored => format!("It is [authored work]({link}): someone wrote it."),
        RecordClass::Reference => format!("It is a [reference record]({link})."),
    }
}

fn address(schema: SchemaRef) -> usize {
    schema as *const _ as usize
}

/// The page file name of a record type: its name with hyphens, such as
/// `workout-session`.
pub fn page_name(record_type: RecordType) -> String {
    record_type.as_str().replace('_', "-")
}

/// The site path of a record type's page, such as
/// `/reference/format/record-types/workout-session`.
pub fn page_link(record_type: RecordType) -> String {
    format!("{SITE_FOLDER}/{}", page_name(record_type))
}

/// The site path of a page in the folder, with an optional heading anchor.
fn site_link(name: &str, heading: Option<&str>) -> String {
    match heading {
        Some(heading) => format!("{SITE_FOLDER}/{name}#{}", anchor(heading)),
        None => format!("{SITE_FOLDER}/{name}"),
    }
}

fn page(name: &str, text: String) -> Page {
    Page { path: format!("{PAGES_FOLDER}/{name}.mdx"), text }
}

fn note() -> String {
    generated_note("the record model in `core/src/model/`", "the doc comments and shapes in `core/src/model/`")
}

/// What a record type holds: its doc comment without the `Stored as` line and
/// without decision numbers, as one paragraph.
fn what_it_holds(record_type: RecordType) -> String {
    let what: Vec<&str> = record_type
        .doc()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("Stored as"))
        .collect();
    without_decision_numbers(&what.join(" "))
}

/// Every record type page, the overview, the page of fields every record
/// has, and the shared objects page.
pub fn record_type_pages() -> Vec<Page> {
    let shared = shared_shapes();
    let mut pages = vec![
        page(INDEX_NAME, index_page()),
        page(FIELDS_NAME, fields_page(&shared)),
        page(SHARED_NAME, shared_objects_page(&shared)),
    ];
    for class in CLASSES {
        for record_type in RecordType::ALL.iter().filter(|record_type| record_type.class() == class) {
            pages.push(page(&page_name(*record_type), record_type_page(*record_type, &shared)));
        }
    }
    pages
}

/// The record types of each class, in the order the overview and the menu
/// list them.
pub fn record_types_by_class() -> Vec<(RecordClass, Vec<RecordType>)> {
    CLASSES
        .iter()
        .map(|class| {
            (*class, RecordType::ALL.iter().copied().filter(|record_type| record_type.class() == *class).collect())
        })
        .collect()
}

/// The text of `index.mdx`.
fn index_page() -> String {
    let count = RecordType::ALL.len();
    // "Overview" in the menu: the group above it is already "Record types".
    let mut out = frontmatter_with_sidebar(
        "Record types",
        "Overview",
        "Every Athletic Standard record type, grouped by class: measured data, athlete reports, authored work, and reference records.",
        &[
            "record types".to_string(),
            "record format".to_string(),
            "data model".to_string(),
            "two-tier wall".to_string(),
            "measured data".to_string(),
            "athlete reports".to_string(),
        ],
    );
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    let _ = writeln!(
        out,
        "Athletic Standard stores your training data as records, and each record has one of {count} record types. \
         The type says what the record holds and which fields its `data` has. \
         Each record type has its own page that lists every field."
    );
    out.push_str(
        "\nThese pages are built from the code that checks each record. \
         The published JSON Schema, a file that other programs use to check records, comes from the same code. \
         So the fields, types, and rules on these pages are the ones that code checks.\n",
    );

    out.push_str("\n## Measured data and athlete reports\n\n");
    out.push_str(
        "Athletic Standard keeps two kinds of fact apart, a rule called the two-tier wall. \
         A measured record comes from a device or a provider's service, and it must name its source. \
         An athlete report is what the athlete said, and it can never name a source.\n\n",
    );
    out.push_str(
        "Every record type belongs to one of four classes. \
         Besides measured data and athlete reports, authored work is what someone wrote, such as a plan or a prediction. \
         Reference records describe the athlete, or where measured data came from.\n",
    );

    // Every class takes one layout: a table when every record type name fits
    // a phone's first column, or else a list.
    let classes: Vec<(RecordClass, Vec<(String, String)>)> = record_types_by_class()
        .into_iter()
        .map(|(class, record_types)| {
            let rows = record_types
                .into_iter()
                .map(|record_type| {
                    (format!("[`{record_type}`]({})", page_link(record_type)), escape_cell(&what_it_holds(record_type)))
                })
                .collect();
            (class, rows)
        })
        .collect();
    let as_tables = classes.iter().all(|(_, rows)| fits_table(rows));
    for (class, rows) in &classes {
        let _ = write!(out, "\n## {}\n\n{}\n\n", class_title(*class), class_meaning(*class));
        let lines = if as_tables { name_table("Record type", "What it holds", rows) } else { name_list(rows) };
        out.push_str(&lines.join("\n"));
        out.push('\n');
    }

    out.push_str("\n## Fields every record shares\n\n");
    let _ = writeln!(
        out,
        "Every record has the same fields around its `data`, such as its ID and its revision number. \
         [Fields every record has]({}) lists them, with the value types the field lists use. \
         [Shared objects]({}) lists the objects that appear in more than one record type, such as the authorship of authored work.",
        site_link(FIELDS_NAME, None),
        site_link(SHARED_NAME, None)
    );
    out
}

/// The text of `fields-every-record-has.mdx`.
fn fields_page(shared: &[SchemaRef]) -> String {
    let mut out = frontmatter(
        "Fields every record has",
        "The fields around the data of every Athletic Standard record and revision, the value types the field lists use, and how to read those lists.",
        &[
            "record fields".to_string(),
            "revision fields".to_string(),
            "record ID".to_string(),
            "revisions".to_string(),
            "value types".to_string(),
            "field lists".to_string(),
        ],
    );
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    let _ = writeln!(
        out,
        "Every Athletic Standard record has the same fields around its `data`, such as its ID and its revision number. \
         Each [record type's page]({SITE_FOLDER}) lists the fields of its `data`. \
         This page lists the fields around it, the fields of each earlier version, and the value types that every field list uses."
    );

    out.push_str("\n## Fields of every record\n\n");
    out.push_str("Every record has these fields around its `data`.\n\n");
    out.push_str(&field_table(current_record_variant(RecordType::AthleteProfile).fields(), shared, None, true));

    out.push_str("\n## Fields of every revision\n\n");
    out.push_str(
        "Athletic Standard keeps each earlier version of a record as a revision. \
         A correction adds a revision, and the earlier ones stay.\n\n",
    );
    out.push_str(&field_table(revision_variant(RecordType::AthleteProfile).fields(), shared, None, true));

    out.push_str("\n## Value types\n\n");
    out.push_str(
        "Some text fields have a fixed format. The field lists name them with these types. \
         Each type's text is the description the JSON Schema gives, then an example.\n\n",
    );
    let rows: Vec<(String, String)> = [
        ("record ID", record_id(), "`01890f3e-e7d3-7cc0-88c8-000000000001`"),
        ("database ID", database_id(), "`01890f3e-e7d3-7cc0-88c8-0000000000ff`"),
        ("UTC time", utc_timestamp(), "`2026-12-08T06:30:00.000Z`"),
        ("calendar date", calendar_date(), "`2026-12-08`"),
        ("time zone name", iana_time_zone(), "`Europe/London`"),
    ]
    .into_iter()
    .map(|(name, schema, example)| {
        (name.to_string(), format!("{} Example: {example}.", escape_cell(&sentence(schema.description.unwrap_or("")))))
    })
    .collect();
    out.push_str(&name_table("Type", "JSON Schema description", &rows).join("\n"));
    out.push('\n');

    out.push_str("\n## How to read the field lists\n\n");
    out.push_str(
        "Each field shows its name, its type in plain words, and what it holds. \
         A name with a dot, such as `preferences.communication`, is a field inside another field. \
         A name with `[]`, such as `laps[].start`, is a field of each item in a list.\n\n",
    );
    out.push_str(
        "A field marked \"required\" must be there whenever the object around it is there. \
         A field without the mark is optional. \
         The record check refuses a field that its list does not include. \
         Extra values go in `extensions` instead.\n\n",
    );
    let _ = writeln!(
        out,
        "Some objects appear in many record types, such as the authorship of authored work. \
         Each of these is listed once on [Shared objects]({}), and the field lists link to it.",
        site_link(SHARED_NAME, None)
    );
    out
}

/// The text of `shared-objects.mdx`.
fn shared_objects_page(shared: &[SchemaRef]) -> String {
    let mut out = frontmatter(
        "Shared objects",
        "The objects that appear in more than one Athletic Standard record type, such as the authorship of authored work, with every field of each.",
        &[
            "shared objects".to_string(),
            "authorship".to_string(),
            "evidence reference".to_string(),
            "nested fields".to_string(),
            "record format".to_string(),
        ],
    );
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    let _ = writeln!(
        out,
        "Some objects appear in more than one place in an Athletic Standard record, such as the authorship of authored work. \
         Each one is listed once here, and every field that holds one links to it. \
         [Fields every record has]({}) explains how to read the field lists.",
        site_link(FIELDS_NAME, Some("How to read the field lists"))
    );
    for schema in shared {
        let name = schema.name.unwrap_or_default();
        let _ = write!(out, "\n## `{name}`\n\n");
        let doc = description(schema.doc);
        if !doc.is_empty() {
            out.push_str(&escape_text(&doc));
            out.push_str("\n\n");
        }
        out.push_str(&field_table(schema.fields(), shared, Some(*schema), false));
    }
    out
}

/// One sentence of [`DESCRIPTION_LIMIT`] characters or fewer for a record
/// type's page.
fn record_type_description(record_type: RecordType) -> String {
    let article = if record_type.as_str().starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    let long = format!(
        "What {article} {record_type} record holds, which kind of record it is, and every field of its data, with each field's type and whether it is required."
    );
    if long.chars().count() <= DESCRIPTION_LIMIT {
        long
    } else {
        format!("What {article} {record_type} record holds, which kind of record it is, and every field of its data.")
    }
}

/// The text of one record type's page.
fn record_type_page(record_type: RecordType, shared: &[SchemaRef]) -> String {
    let class = record_type.class();
    let mut keywords = vec![record_type.as_str().to_string()];
    let spaced = record_type.as_str().replace('_', " ");
    keywords.push(format!("{spaced} record"));
    keywords.push(class_title(class).to_lowercase());
    keywords.push("record fields".to_string());
    let mut out = frontmatter(record_type.as_str(), &record_type_description(record_type), &keywords);
    out.push('\n');
    out.push_str(&note());
    out.push_str("\n\n");
    let what = what_it_holds(record_type);
    if !what.is_empty() {
        out.push_str(&escape_text(&what));
        out.push(' ');
    }
    out.push_str(&class_sentence(class));
    if record_type.coach_may_write() {
        out.push_str(" A coach can write and change this record type.");
    }
    out.push_str("\n\n## Fields\n\n");
    let _ = writeln!(
        out,
        "These are the fields of the record's `data`. \
         Every record also has the [fields around its data]({}). \
         [How to read the field lists]({}) explains how each field is shown, and [value types]({}) explains types such as UTC time.\n",
        site_link(FIELDS_NAME, None),
        site_link(FIELDS_NAME, Some("How to read the field lists")),
        site_link(FIELDS_NAME, Some("Value types"))
    );
    out.push_str(&field_table(data_schema(record_type).fields(), shared, None, false));
    out
}

/// The named object shapes that get their own section, by name: each one that
/// appears more than once across the record envelopes and every record type's
/// data, and each one that would sit deeper than [`MAX_DEPTH`] in a list.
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

/// The named objects a list would need to show deeper than [`MAX_DEPTH`].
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

/// One field of a field list.
struct Row {
    name: String,
    /// The type in plain words, for the label beside the name.
    type_label: String,
    /// What the description adds about the type: the values of a list of
    /// names, and a link to each shared object.
    type_notes: Vec<String>,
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

/// What a field list walk needs to carry.
struct Walk<'a> {
    shared: &'a [SchemaRef],
    /// True for an envelope list, whose `data` field is not expanded.
    envelope: bool,
    /// The shapes being expanded, so a shape inside itself is not expanded again.
    stack: Vec<usize>,
    rows: Vec<Row>,
}

/// A field list: one `ResponseField` for each field, nested fields after the
/// field that holds them, and a link from each shared shape to its section.
/// `own` is the shared shape the list belongs to, which is expanded here.
fn field_table(fields: &[Field], shared: &[SchemaRef], own: Option<SchemaRef>, envelope: bool) -> String {
    let mut walk = Walk { shared, envelope, stack: own.map(address).into_iter().collect(), rows: Vec::new() };
    collect(&entries(fields), None, "", 1, &mut walk);
    let mut out = String::new();
    for row in &walk.rows {
        let required = if row.required { " required" } else { "" };
        let _ = writeln!(
            out,
            "<ResponseField name=\"{}\" type=\"{}\"{required}>",
            row.name,
            row.type_label.replace('"', "&quot;")
        );
        let mut body = vec![escape_text(&row.description)];
        body.extend(row.type_notes.iter().cloned());
        let body = body.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        if !body.is_empty() {
            let _ = writeln!(out, "  {body}");
        }
        out.push_str("</ResponseField>\n\n");
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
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
        let mut notes: Vec<String> = Vec::new();
        let mut literals: Vec<&str> = Vec::new();
        for schema in &entry.schemas {
            if let Kind::Literal(value) = schema.kind {
                if !literals.contains(&value) {
                    literals.push(value);
                }
            }
        }
        if literals.len() > 1 && entry.schemas.iter().all(|schema| matches!(schema.kind, Kind::Literal(_))) {
            // Each option of a union names itself in this field.
            types.push(format!("one of {} names", literals.len()));
            notes.push(values_note(&literals));
        } else {
            for schema in &entry.schemas {
                let label = type_label(schema, walk.shared, &mut notes);
                if !types.contains(&label) {
                    types.push(label);
                }
            }
        }
        // An envelope list is written from one record type's envelope, but
        // its `record_type` holds any record type's name.
        if walk.envelope && depth == 1 && entry.name == "record_type" {
            types = vec![format!("one of the {} record type names", RecordType::ALL.len())];
            notes.clear();
        }
        walk.rows.push(Row {
            name: name.clone(),
            type_label: types.join(" or "),
            type_notes: notes,
            required: !entry.optional,
            description,
        });
        let [schema] = entry.schemas.as_slice() else { continue };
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

/// Add a note to a field's description once.
fn add_note(notes: &mut Vec<String>, note: String) {
    if !notes.contains(&note) {
        notes.push(note);
    }
}

/// The values of a list of names, as a note for the description.
fn values_note(values: &[&str]) -> String {
    format!("Values: {}.", values.iter().map(|value| format!("`{value}`")).collect::<Vec<_>>().join(", "))
}

/// The type of a shape in plain words, from the checks the JSON Schema is
/// written from, for the label beside a field's name. A label has no
/// Markdown, so what needs code or a link goes in `notes`: the values of a
/// list of names, and a link to the section of a shared shape.
fn type_label(schema: SchemaRef, shared: &[SchemaRef], notes: &mut Vec<String>) -> String {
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
        Kind::Null => "null".into(),
        Kind::Enum(options) if options.len() == 1 => {
            add_note(notes, values_note(options));
            "one name".into()
        }
        Kind::Enum(options) => {
            add_note(notes, values_note(options));
            format!("one of {} names", options.len())
        }
        Kind::Literal(value) => {
            add_note(notes, format!("Always `{value}`."));
            "text".into()
        }
        Kind::Object { .. } => match schema.name {
            Some(name) if shared.iter().any(|known| std::ptr::eq(*known, schema)) => {
                add_note(notes, format!("[`{name}`]({}) lists its fields.", site_link(SHARED_NAME, Some(name))));
                name.to_string()
            }
            _ => "object".into(),
        },
        Kind::Array(items) => match &items.kind {
            Kind::Enum(options) => {
                add_note(notes, values_note(options));
                format!("list of names, each one of {}", options.len())
            }
            // An object without a name is described by its fields, which
            // follow it with `[]` names.
            _ => match type_label(items, shared, notes).as_str() {
                "object" => "list of objects".into(),
                label => format!("list of {label}"),
            },
        },
        Kind::Record { value, .. } => format!("object of named values, each {}", type_label(value, shared, notes)),
        Kind::Union(options) if options.iter().all(|option| matches!(option.kind, Kind::Literal(_))) => {
            let values: Vec<&str> = options
                .iter()
                .filter_map(|option| if let Kind::Literal(value) = option.kind { Some(value) } else { None })
                .collect();
            add_note(notes, values_note(&values));
            format!("one of {} names", values.len())
        }
        Kind::Union(options) => {
            let mut labels: Vec<String> = Vec::new();
            for option in options {
                let label = type_label(option, shared, notes);
                if !labels.contains(&label) {
                    labels.push(label);
                }
            }
            labels.join(" or ")
        }
        Kind::Discriminated { key, options } => format!("object, one of {} shapes chosen by {key}", options.len()),
        Kind::Nullable(inner) => format!("{} or null", type_label(inner, shared, notes)),
        Kind::Json => "any JSON value".into(),
        Kind::ExtensionValue => "extension value".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(pages: &[Page], name: &str) -> String {
        let path = format!("{PAGES_FOLDER}/{name}.mdx");
        pages.iter().find(|page| page.path == path).unwrap_or_else(|| panic!("no page {path}")).text.clone()
    }

    #[test]
    fn every_record_type_has_a_page_with_its_data_fields() {
        let pages = record_type_pages();
        assert_eq!(pages.len(), RecordType::ALL.len() + 3);
        let index = text_of(&pages, INDEX_NAME);
        assert!(index.starts_with("---\ntitle: \"Record types\"\n"));
        for record_type in RecordType::ALL {
            assert!(index.contains(&format!("[`{record_type}`]({})", page_link(*record_type))), "{record_type}");
            let page = text_of(&pages, &page_name(*record_type));
            assert!(page.starts_with(&format!("---\ntitle: \"{record_type}\"\n")), "{record_type}");
            for field in data_schema(*record_type).fields() {
                assert!(
                    page.contains(&format!("<ResponseField name=\"{}\"", field.name)),
                    "{record_type}.{}",
                    field.name
                );
            }
        }
    }

    #[test]
    fn no_record_type_page_has_the_name_of_another_page() {
        for record_type in RecordType::ALL {
            assert!(![INDEX_NAME, FIELDS_NAME, SHARED_NAME].contains(&page_name(*record_type).as_str()));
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
    fn shared_shapes_have_their_own_sections() {
        let shared = shared_shapes();
        assert!(shared.iter().any(|schema| schema.name == Some("AuthoredRecordMetadata")));
        let page = text_of(&record_type_pages(), SHARED_NAME);
        let mut anchors = Vec::new();
        for schema in shared {
            let name = schema.name.unwrap();
            assert!(page.contains(&format!("\n## `{name}`\n")), "{name}");
            assert!(!anchors.contains(&anchor(name)), "{name}");
            anchors.push(anchor(name));
        }
    }

    #[test]
    fn every_page_has_a_short_description_and_no_decision_numbers() {
        for page in record_type_pages() {
            let description = page
                .text
                .lines()
                .find_map(|line| line.strip_prefix("description: \""))
                .and_then(|line| line.strip_suffix('"'))
                .unwrap_or_default();
            assert!(!description.is_empty() && description.chars().count() <= DESCRIPTION_LIMIT, "{}", page.path);
            assert_eq!(crate::mdx::decision_numbers(&page.text), Vec::<String>::new(), "{}", page.path);
        }
    }
}
