//! The portable JSON package: the main document, measurement-series files, and
//! the export manifest.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use sha2::{Digest, Sha256};

use super::common::*;
use super::data::SeriesQuantity;
use super::record::*;
use super::schema::{
    custom, leak, nonnegative_int, Field, Issue, IssueCode, Kind, PathSegment, Schema, SchemaRef, Shape,
};
use crate::json::{self, Value};
use crate::{model_enum, model_object};

/// The software version: the version of `ath`, `ath-host`, the libraries, and
/// the npm, Swift, and Android packages built from this repository. Use it
/// where a value names the program or a package, as `ath --version` and a
/// record's `tool_version` do. A patch release changes only this number
/// (D366).
pub const SOFTWARE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The record format version: what new records, packages, and databases
/// declare in `athleticstandard_version`. Use it where a value names the data.
/// A minor or major release sets it to the release's version. A patch release
/// leaves it alone, so it can be lower than [`SOFTWARE_VERSION`] (D152, D290,
/// D366).
pub const ATHLETIC_STANDARD_VERSION: &str = "3.3.0";

/// Record files this software can read. New writes use `ATHLETIC_STANDARD_VERSION`.
pub const ACCEPTED_RECORD_VERSIONS: &[&str] =
    &["1.0.0", "2.0.0", "2.1.0", "2.1.1", "2.1.2", "2.1.3", "3.0.0", "3.1.0", "3.2.0", "3.3.0"];

/// Package versions `ath import` restores. 2.1.x and 2.0.0 packages share the
/// same fields. 3.0.0 adds record types and fields, and every 2.x package
/// stays valid (D290). 3.1.0 packages have the 3.0.0 fields (D334). 3.2.0
/// packages have them too; an older package's routes move into recordings
/// after the import (D337, D350). 3.3.0 adds a record type and profile
/// fields, and every earlier package stays valid (D369).
pub const IMPORTABLE_PACKAGE_VERSIONS: &[&str] =
    &["2.0.0", "2.1.0", "2.1.1", "2.1.2", "2.1.3", "3.0.0", "3.1.0", "3.2.0", "3.3.0"];

model_enum! {
    /// A version of the record format, as written in `athleticstandard_version`.
    pub enum RecordFormatVersion {
        /// Stored as `1.0.0`.
        V1_0_0 = "1.0.0",
        /// Stored as `2.0.0`.
        V2_0_0 = "2.0.0",
        /// Stored as `2.1.0`.
        V2_1_0 = "2.1.0",
        /// Stored as `2.1.1`.
        V2_1_1 = "2.1.1",
        /// Stored as `2.1.2`.
        V2_1_2 = "2.1.2",
        /// Stored as `2.1.3`.
        V2_1_3 = "2.1.3",
        /// Stored as `3.0.0`.
        V3_0_0 = "3.0.0",
        /// Stored as `3.1.0`.
        V3_1_0 = "3.1.0",
        /// Stored as `3.2.0`.
        V3_2_0 = "3.2.0",
        /// Stored as `3.3.0`.
        V3_3_0 = "3.3.0",
    }
}

impl RecordFormatVersion {
    /// The version new records, packages, and manifests are written with.
    pub fn current() -> RecordFormatVersion {
        RecordFormatVersion::parse(ATHLETIC_STANDARD_VERSION).expect("the current version is a record format version")
    }
}

model_object! {
    /// The main package document's entry for one generated measurement-series file. A
    /// series file holds the samples of one source and quantity.
    pub struct MeasurementSeriesFileReference {
        /// The file's path inside the package, such as
        /// `series/<source-id>-<quantity>-000001.ath-series.json`.
        file: String = package_relative_path(),
        /// The SHA-256 hash of the file, 64 lowercase hexadecimal digits.
        sha256: String = sha256(),
        /// The ID of the source whose samples the file holds.
        source_id: String = record_id(),
        /// The sample quantity the file holds, such as `heart_rate`.
        quantity: SeriesQuantity,
        /// The start of the file's time bounds, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. Every current sample falls inside the bounds.
        start_at: String = utc_timestamp(),
        /// The end of the file's time bounds, a UTC instant. It cannot be before `start_at`.
        end_at: String = utc_timestamp(),
        /// How many current samples the file holds.
        sample_count: u64 = nonnegative_int(),
        /// How many retained revisions of those samples the file holds.
        revision_count: u64 = nonnegative_int(),
        /// How many deletions of those samples the file holds.
        deletion_count: u64 = nonnegative_int(),
        /// How many provider import keys of those samples the file holds.
        import_key_count: u64 = nonnegative_int(),
    }
}

model_object! {
    /// One package file the export manifest lists.
    pub struct ManifestFile {
        /// The file's path inside the package.
        file: String = package_relative_path(),
        /// The SHA-256 hash of the file, 64 lowercase hexadecimal digits.
        sha256: String = sha256(),
        /// The file's size in bytes.
        byte_count: u64 = nonnegative_int(),
    }
}

model_object! {
    /// How many items of one record type the package holds.
    pub struct ManifestRecordCount {
        /// The record type counted.
        record_type: RecordType,
        /// How many current records of this type, including normally deleted ones.
        current_record_count: u64 = nonnegative_int(),
        /// How many retained revisions of records of this type.
        revision_count: u64 = nonnegative_int(),
        /// How many normal deletions of records of this type.
        deletion_count: u64 = nonnegative_int(),
        /// How many provider import keys of records of this type.
        import_key_count: u64 = nonnegative_int(),
    }
}

model_object! {
    /// The manifest is written last. It names every package file and its hash.
    pub struct ExportManifest {
        /// The format version the package was written with.
        athleticstandard_version: RecordFormatVersion,
        /// The ID of the database the package was exported from.
        source_database_id: String = database_id(),
        /// The database revision when the package was exported, 0 or more.
        database_revision: u64 = nonnegative_int(),
        /// When the export ran, a UTC instant such as `2026-01-02T03:04:05.678Z`. Absent
        /// by default, so two exports of the same database revision are byte-identical.
        exported_at?: String = utc_timestamp(),
        /// Every other file in the package, with its hash and size. The manifest does not
        /// list itself.
        files: Vec<ManifestFile>,
        /// One count entry per record type.
        record_counts: Vec<ManifestRecordCount>,
        /// How many privacy erasure markers the package holds.
        erasure_marker_count: u64 = nonnegative_int(),
        /// True when the package holds only some records of its database, as a
        /// sync sends them (D313). It merges only into the database it came
        /// from; it never restores an empty one.
        partial?: bool,
    }
}

fn field(name: &'static str, schema: SchemaRef) -> Field {
    Field { name, schema, optional: false, description: "" }
}

/// The main package document shape.
pub fn package_schema() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        Schema::new(Kind::Object {
            fields: vec![
                field("athleticstandard_version", RecordFormatVersion::schema()),
                field("database_id", database_id()),
                field("database_revision", nonnegative_int()),
                field("records", leak(Schema::new(Kind::Array(non_sample_record_schema())))),
                field("record_revisions", leak(Schema::new(Kind::Array(non_sample_revision_schema())))),
                field("record_deletions", Vec::<RecordDeletion>::schema()),
                field("record_erasure_markers", Vec::<RecordErasureMarker>::schema()),
                field("record_import_keys", Vec::<RecordImportKey>::schema()),
                field("measurement_series_files", Vec::<MeasurementSeriesFileReference>::schema()),
            ],
        })
        .refine(refine_package)
    });
    &SCHEMA
}

/// One measurement-series file shape.
pub fn measurement_series_file_schema() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        Schema::new(Kind::Object {
            fields: vec![
                field("athleticstandard_version", RecordFormatVersion::schema()),
                field("source_id", record_id()),
                field("quantity", SeriesQuantity::schema()),
                field("start_at", utc_timestamp()),
                field("end_at", utc_timestamp()),
                field("records", leak(Schema::new(Kind::Array(measurement_sample_record_schema())))),
                field("record_revisions", leak(Schema::new(Kind::Array(measurement_sample_revision_schema())))),
                field("record_deletions", Vec::<RecordDeletion>::schema()),
                field("record_import_keys", Vec::<RecordImportKey>::schema()),
            ],
        })
        .refine(refine_series_file)
    });
    &SCHEMA
}

fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn int(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

fn issue(issues: &mut Vec<Issue>, path: Vec<PathSegment>, message: &str) {
    issues.push(Issue { path, code: IssueCode::Custom, message: message.into() });
}

fn at(parts: &[&str], index: usize, tail: &[&str]) -> Vec<PathSegment> {
    let mut path: Vec<PathSegment> = parts.iter().map(|part| PathSegment::Key((*part).into())).collect();
    path.push(PathSegment::Index(index));
    path.extend(tail.iter().map(|part| PathSegment::Key((*part).into())));
    path
}

/// What the history rules read from one current record of a package file.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordFacts {
    /// The record's `record_id`. Empty when missing.
    pub record_id: String,
    /// The record's `record_type` text. Empty when missing.
    pub record_type: String,
    /// The record's `current_revision`. Absent when missing or not a number.
    pub current_revision: Option<f64>,
    /// The record's `is_deleted`. False when missing.
    pub is_deleted: bool,
    /// The SHA-256 of the data as its record type outputs it.
    pub data_digest: Option<DataDigest>,
    /// `data.source_id`, `data.quantity`, and `data.recorded_at`, which the
    /// series rules read.
    pub data_source_id: String,
    /// `data.quantity`. Empty when missing.
    pub data_quantity: String,
    /// `data.recorded_at`. Empty when missing.
    pub data_recorded_at: String,
}

impl RecordFacts {
    /// The facts of one current record, given as JSON.
    pub fn of(record: &Value) -> Self {
        let data = record.get("data").unwrap_or(&Value::Null);
        RecordFacts {
            record_id: text(record, "record_id").to_string(),
            record_type: text(record, "record_type").to_string(),
            current_revision: int(record, "current_revision"),
            is_deleted: record.get("is_deleted").and_then(Value::as_bool).unwrap_or(false),
            data_digest: data_digest(record),
            data_source_id: text(data, "source_id").to_string(),
            data_quantity: text(data, "quantity").to_string(),
            data_recorded_at: text(data, "recorded_at").to_string(),
        }
    }
}

/// What the history rules read from one retained revision.
#[derive(Debug, Clone, PartialEq)]
pub struct RevisionFacts {
    /// The revision's `record_id`. Empty when missing.
    pub record_id: String,
    /// The revision's `record_type` text. Empty when missing.
    pub record_type: String,
    /// The `revision` value as JSON text, which identifies a repeated revision.
    pub revision_text: String,
    /// The `revision` value. Absent when missing or not a number.
    pub revision: Option<f64>,
    /// The SHA-256 of the data as its record type outputs it. Absent when the record
    /// type is unknown or the data is missing.
    pub data_digest: Option<DataDigest>,
}

impl RevisionFacts {
    /// The facts of one retained revision, given as JSON.
    pub fn of(revision: &Value) -> Self {
        RevisionFacts {
            record_id: text(revision, "record_id").to_string(),
            record_type: text(revision, "record_type").to_string(),
            revision_text: json::to_string(revision.get("revision").unwrap_or(&Value::Null)),
            revision: int(revision, "revision"),
            data_digest: data_digest(revision),
        }
    }
}

/// What the history rules read from one deletion record.
#[derive(Debug, Clone, PartialEq)]
pub struct DeletionFacts {
    /// The deleted record's `record_id`. Empty when missing.
    pub record_id: String,
    /// The deletion's `record_revision`. Absent when missing or not a number.
    pub record_revision: Option<f64>,
}

/// What the history rules read from one provider import key.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportKeyFacts {
    /// The key's `record_id`. Empty when missing.
    pub record_id: String,
    /// The key's `match_key_method`. Empty when missing.
    pub match_key_method: String,
    /// The key's `match_key`. Empty when missing.
    pub match_key: String,
}

/// The parts of a package file that the history rules read. A series file
/// can be reduced to these one item at a time, so its whole JSON tree need
/// not be held to check it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryFacts {
    /// One entry per item of `records`, in file order.
    pub records: Vec<RecordFacts>,
    /// One entry per item of `record_revisions`, in file order.
    pub revisions: Vec<RevisionFacts>,
    /// One entry per item of `record_deletions`, in file order.
    pub deletions: Vec<DeletionFacts>,
    /// One entry per item of `record_import_keys`, in file order.
    pub import_keys: Vec<ImportKeyFacts>,
}

impl HistoryFacts {
    /// The facts of a package document or series file.
    pub fn of(value: &Value) -> Self {
        let mut facts = HistoryFacts {
            records: array(value, "records").iter().map(RecordFacts::of).collect(),
            revisions: array(value, "record_revisions").iter().map(RevisionFacts::of).collect(),
            ..HistoryFacts::default()
        };
        facts.add_deletions_and_import_keys(value);
        facts
    }

    /// Add the deletion records and import keys of a file.
    pub fn add_deletions_and_import_keys(&mut self, value: &Value) {
        self.deletions = array(value, "record_deletions")
            .iter()
            .map(|deletion| DeletionFacts {
                record_id: text(deletion, "record_id").to_string(),
                record_revision: int(deletion, "record_revision"),
            })
            .collect();
        self.import_keys = array(value, "record_import_keys")
            .iter()
            .map(|key| ImportKeyFacts {
                record_id: text(key, "record_id").to_string(),
                match_key_method: text(key, "match_key_method").to_string(),
                match_key: text(key, "match_key").to_string(),
            })
            .collect();
    }
}

/// The SHA-256 of a record's or revision's data, written as JSON text the way
/// its record type outputs it.
pub type DataDigest = [u8; 32];

/// The history rules compare the data of a record with its latest revision
/// as text, as the published check does: key order inside supplied fields is
/// part of the value. Each text is kept as its SHA-256, so a 50,000-sample
/// series file needs 32 bytes per item for this rule instead of the text.
fn data_digest(value: &Value) -> Option<DataDigest> {
    let shape = RecordType::parse(text(value, "record_type")).map(data_schema)?;
    let text = json::to_string(&shape.output(value.get("data")?));
    Some(Sha256::digest(text.as_bytes()).into())
}

/// The history rules shared by the main document and series files.
fn validate_complete_record_history(value: &Value, issues: &mut Vec<Issue>) {
    history_issues(&HistoryFacts::of(value), issues);
}

fn history_issues(facts: &HistoryFacts, issues: &mut Vec<Issue>) {
    let mut records_by_id: HashMap<&str, usize> = HashMap::new();
    for (index, record) in facts.records.iter().enumerate() {
        let id = record.record_id.as_str();
        if records_by_id.contains_key(id) {
            issue(
                issues,
                at(&["records"], index, &["record_id"]),
                "A package cannot contain the same current record twice",
            );
            continue;
        }
        records_by_id.insert(id, index);
    }

    let mut revisions_by_record: HashMap<&str, Vec<&RevisionFacts>> = HashMap::new();
    let mut revision_keys: HashSet<(&str, &str)> = HashSet::new();
    for (index, revision) in facts.revisions.iter().enumerate() {
        let id = revision.record_id.as_str();
        let key = (id, revision.revision_text.as_str());
        if revision_keys.contains(&key) {
            issue(
                issues,
                at(&["record_revisions"], index, &[]),
                "A package cannot contain the same record revision twice",
            );
        }
        revision_keys.insert(key);
        match records_by_id.get(id) {
            None => issue(
                issues,
                at(&["record_revisions"], index, &["record_id"]),
                "A retained revision needs its current record",
            ),
            Some(owner) if facts.records[*owner].record_type != revision.record_type => issue(
                issues,
                at(&["record_revisions"], index, &["record_type"]),
                "A revision must keep its record type",
            ),
            _ => {}
        }
        revisions_by_record.entry(id).or_default().push(revision);
    }

    let mut deletion_by_record: HashMap<&str, &DeletionFacts> = HashMap::new();
    for (index, deletion) in facts.deletions.iter().enumerate() {
        let id = deletion.record_id.as_str();
        if !records_by_id.contains_key(id) {
            issue(
                issues,
                at(&["record_deletions"], index, &["record_id"]),
                "A deletion record needs its retained current record",
            );
        }
        if deletion_by_record.contains_key(id) {
            issue(
                issues,
                at(&["record_deletions"], index, &["record_id"]),
                "A record can have only one current deletion record",
            );
        }
        deletion_by_record.insert(id, deletion);
    }

    // Records are checked in first-appearance order, as a JavaScript Map iterates.
    let mut seen: HashSet<&str> = HashSet::new();
    for record in &facts.records {
        let id = record.record_id.as_str();
        if !seen.insert(id) {
            continue;
        }
        let index = records_by_id[id];
        let record = &facts.records[index];
        let current = record.current_revision.unwrap_or(f64::NAN);
        let mut group: Vec<&RevisionFacts> = revisions_by_record.get(id).cloned().unwrap_or_default();
        group.sort_by(|left, right| {
            let left = left.revision.unwrap_or(f64::NAN);
            let right = right.revision.unwrap_or(f64::NAN);
            left.partial_cmp(&right).unwrap_or(std::cmp::Ordering::Equal)
        });
        if group.len() as f64 != current {
            issue(
                issues,
                at(&["records"], index, &["current_revision"]),
                "A complete package needs every revision through current_revision",
            );
        }
        for (position, revision) in group.iter().enumerate() {
            if revision.revision != Some((position + 1) as f64) {
                issue(
                    issues,
                    at(&["records"], index, &["current_revision"]),
                    "Record revision numbers must be complete and consecutive",
                );
            }
        }
        if let Some(latest) = group.last() {
            let same_revision = latest.revision == Some(current);
            let same_data =
                matches!((&latest.data_digest, &record.data_digest), (Some(left), Some(right)) if left == right);
            if !same_revision || !same_data {
                issue(
                    issues,
                    at(&["records"], index, &["data"]),
                    "The current record must equal its current retained revision",
                );
            }
        }
        let deleted = record.is_deleted;
        let deletion = deletion_by_record.get(id);
        if deleted && deletion.is_none() {
            issue(
                issues,
                at(&["records"], index, &["is_deleted"]),
                "A deleted current record needs its deletion record",
            );
        }
        if !deleted && deletion.is_some() {
            issue(issues, at(&["records"], index, &["is_deleted"]), "A current deletion record requires is_deleted");
        }
        if let Some(deletion) = deletion {
            if deletion.record_revision != Some(current) {
                issue(
                    issues,
                    at(&["records"], index, &["current_revision"]),
                    "A deletion record must name the current retained revision",
                );
            }
        }
    }

    // The published check joins method and key with U+0000, so two pairs that
    // join to the same text count as the same key.
    let mut owners: HashMap<String, &str> = HashMap::new();
    for (index, key) in facts.import_keys.iter().enumerate() {
        let id = key.record_id.as_str();
        if !records_by_id.contains_key(id) {
            issue(
                issues,
                at(&["record_import_keys"], index, &["record_id"]),
                "A provider import key needs its current record",
            );
        }
        let pair = format!("{}\u{0}{}", key.match_key_method, key.match_key);
        if let Some(existing) = owners.get(&pair) {
            if *existing != id {
                issue(
                    issues,
                    at(&["record_import_keys"], index, &["match_key"]),
                    "One provider import key cannot identify two records",
                );
            }
        }
        owners.insert(pair, id);
    }
}

fn refine_package(value: &Value, issues: &mut Vec<Issue>) {
    validate_complete_record_history(value, issues);
    let mut files: HashSet<&str> = HashSet::new();
    for (index, file) in array(value, "measurement_series_files").iter().enumerate() {
        let name = text(file, "file");
        if !files.insert(name) {
            issue(
                issues,
                at(&["measurement_series_files"], index, &["file"]),
                "A package cannot reference the same measurement-series file twice",
            );
        }
    }
    let record_ids: HashSet<&str> = array(value, "records").iter().map(|record| text(record, "record_id")).collect();
    for (index, marker) in array(value, "record_erasure_markers").iter().enumerate() {
        if record_ids.contains(text(marker, "record_id")) {
            issue(
                issues,
                at(&["record_erasure_markers"], index, &["record_id"]),
                "An erased record cannot remain in current package records",
            );
        }
    }
    coach_version_issues(value, issues);
    version_3_issues(value, issues);
    version_3_3_issues(value, issues);
}

/// A coach author or actor first appears in 2.1.3 (D255). A package that
/// declares an earlier version cannot contain one, because a program of that
/// version does not know the variant.
fn coach_version_issues(value: &Value, issues: &mut Vec<Issue>) {
    let declared = text(value, "athleticstandard_version");
    if !RecordFormatVersion::parse(declared).is_some_and(|version| version < RecordFormatVersion::V2_1_3) {
        return;
    }
    let message = format!("A coach author needs Athletic Standard 2.1.3 or later; this package declares {declared}");
    for list in ["records", "record_revisions", "record_deletions"] {
        for (index, item) in array(value, list).iter().enumerate() {
            for path in coach_paths(item) {
                issue(issues, at(&[list], index, path), &message);
            }
        }
    }
}

/// The record types that first appear in 3.0.0. A package that declares an
/// earlier version cannot contain one, because a program of that version does
/// not know the type (D290).
pub const RECORD_TYPES_FROM_3_0_0: &[RecordType] = &[
    RecordType::IntensityReference,
    RecordType::Event,
    RecordType::Approval,
    RecordType::CalculationResult,
    RecordType::DeviceRecording,
];

/// Fields that first appear in 3.0.0 on record types that existed before it.
const FIELDS_FROM_3_0_0: &[&str] = &[
    "preferences",
    "sport",
    "machine",
    "machine_details",
    "environment",
    "original_file",
    "side",
    "onset",
    "onset_date",
    "problem_status",
    "training_impact",
    "first_report_id",
    "score_duration_s",
    "event_id",
    "power_w",
    "distance_m",
    "energy_kcal",
    "group_format",
    "round_count",
    "time_cap_s",
    "round_interval_s",
    "block_role",
    "reps_by_round",
    "planned_energy_kcal",
    "ends_by",
    "targets",
    "after",
];

/// List values that first appear in 3.0.0.
const VALUES_FROM_3_0_0: &[(&str, &str)] = &[
    ("report_type", "injury"),
    ("report_type", "illness"),
    ("score_type", "power"),
    ("score_type", "distance"),
    ("score_type", "energy"),
];

/// The paths of 3.0.0 fields and values inside the data of an earlier type.
/// A block's `movement` and a block inside a block are new; a strength set's
/// `movement` (2.1.2) and a session's `blocks` are not.
fn fields_from_3_0_0(value: &Value, path: &mut Vec<String>, found: &mut Vec<Vec<String>>) {
    match value {
        Value::Object(map) => {
            let in_block = path.iter().any(|segment| segment == "blocks");
            for (key, item) in map {
                let new_key =
                    FIELDS_FROM_3_0_0.contains(&key.as_str()) || (in_block && (key == "movement" || key == "blocks"));
                let new_value =
                    VALUES_FROM_3_0_0.iter().any(|(field, text)| key == field && item.as_str() == Some(text));
                path.push(key.clone());
                if new_key || new_value {
                    found.push(path.clone());
                } else {
                    fields_from_3_0_0(item, path, found);
                }
                path.pop();
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                path.push(index.to_string());
                fields_from_3_0_0(item, path, found);
                path.pop();
            }
        }
        _ => {}
    }
}

fn version_3_issues(value: &Value, issues: &mut Vec<Issue>) {
    let declared = text(value, "athleticstandard_version");
    if !RecordFormatVersion::parse(declared).is_some_and(|version| version < RecordFormatVersion::V3_0_0) {
        return;
    }
    for list in ["records", "record_revisions"] {
        for (index, item) in array(value, list).iter().enumerate() {
            let record_type = item.get("record_type").and_then(Value::as_str).and_then(RecordType::parse);
            if let Some(record_type) = record_type.filter(|record_type| RECORD_TYPES_FROM_3_0_0.contains(record_type)) {
                let message = format!(
                    "A {} record needs Athletic Standard 3.0.0 or later; this package declares {declared}",
                    record_type.as_str()
                );
                issue(issues, at(&[list], index, &["record_type"]), &message);
                continue;
            }
            let Some(data) = item.get("data") else { continue };
            let mut found = Vec::new();
            fields_from_3_0_0(data, &mut Vec::new(), &mut found);
            for path in found {
                let name = path.last().cloned().unwrap_or_default();
                let message =
                    format!("{name} needs Athletic Standard 3.0.0 or later; this package declares {declared}");
                let mut full = vec!["data".to_string()];
                full.extend(path);
                let tail: Vec<&str> = full.iter().map(String::as_str).collect();
                issue(issues, at(&[list], index, &tail), &message);
            }
        }
    }
}

/// The record types that first appear in 3.3.0 (D369, D371). A package that
/// declares an earlier version cannot contain one.
pub const RECORD_TYPES_FROM_3_3_0: &[RecordType] = &[RecordType::NutritionTarget];

/// The athlete profile fields that first appear in 3.3.0 (D370).
pub const PROFILE_FIELDS_FROM_3_3_0: &[&str] = &["equipment", "training_schedule", "nutrition"];

/// A package that declares a version before 3.3.0 cannot hold a 3.3.0 record
/// type or profile field, because a program of that version would refuse it.
fn version_3_3_issues(value: &Value, issues: &mut Vec<Issue>) {
    let declared = text(value, "athleticstandard_version");
    if !RecordFormatVersion::parse(declared).is_some_and(|version| version < RecordFormatVersion::V3_3_0) {
        return;
    }
    for list in ["records", "record_revisions"] {
        for (index, item) in array(value, list).iter().enumerate() {
            let record_type = item.get("record_type").and_then(Value::as_str).and_then(RecordType::parse);
            if let Some(record_type) = record_type.filter(|record_type| RECORD_TYPES_FROM_3_3_0.contains(record_type)) {
                let message = format!(
                    "A {} record needs Athletic Standard 3.3.0 or later; this package declares {declared}",
                    record_type.as_str()
                );
                issue(issues, at(&[list], index, &["record_type"]), &message);
                continue;
            }
            if record_type != Some(RecordType::AthleteProfile) {
                continue;
            }
            for field in PROFILE_FIELDS_FROM_3_3_0 {
                if item.get("data").and_then(|data| data.get(*field)).is_some() {
                    let message =
                        format!("{field} needs Athletic Standard 3.3.0 or later; this package declares {declared}");
                    issue(issues, at(&[list], index, &["data", field]), &message);
                }
            }
        }
    }
}

fn refine_series_file(value: &Value, issues: &mut Vec<Issue>) {
    series_issues(value, &HistoryFacts::of(value), issues);
}

/// The series-file rules: complete history, then the time bounds, then each
/// sample's source, quantity, and time. `file` supplies the declared
/// `source_id`, `quantity`, `start_at`, and `end_at`; `facts` hold the items.
pub fn series_issues(file: &Value, facts: &HistoryFacts, issues: &mut Vec<Issue>) {
    history_issues(facts, issues);
    let start = js_date_parse(text(file, "start_at"));
    let end = js_date_parse(text(file, "end_at"));
    if let (Some(start), Some(end)) = (start, end) {
        if end < start {
            custom(issues, &["end_at"], "Series file end cannot precede its start");
        }
    }
    let source_id = text(file, "source_id");
    let quantity = text(file, "quantity");
    for (index, record) in facts.records.iter().enumerate() {
        if record.data_source_id != source_id || record.data_quantity != quantity {
            issue(issues, at(&["records"], index, &[]), "Every sample must match the series source and quantity");
        }
        let recorded = js_date_parse(&record.data_recorded_at);
        let outside = match (recorded, start, end) {
            (Some(recorded), Some(start), Some(end)) => recorded < start || recorded > end,
            _ => false,
        };
        if outside {
            issue(
                issues,
                at(&["records"], index, &["data", "recorded_at"]),
                "Every current sample must fall inside the series time bounds",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(version: &str) -> Vec<u64> {
        version.split('.').map(|part| part.parse().expect("a version is three numbers")).collect()
    }

    /// A patch release changes the software version only (D366). So the record
    /// format version has the same major and minor numbers, is never higher,
    /// and is one this software reads and imports.
    #[test]
    fn the_record_format_version_follows_the_patch_rule() {
        let software = numbers(SOFTWARE_VERSION);
        let format = numbers(ATHLETIC_STANDARD_VERSION);
        assert_eq!((software.len(), format.len()), (3, 3));
        assert_eq!(software[..2], format[..2], "{SOFTWARE_VERSION} and {ATHLETIC_STANDARD_VERSION}");
        assert!(format[2] <= software[2], "{ATHLETIC_STANDARD_VERSION} is newer than {SOFTWARE_VERSION}");
        assert!(ACCEPTED_RECORD_VERSIONS.contains(&ATHLETIC_STANDARD_VERSION));
        assert!(IMPORTABLE_PACKAGE_VERSIONS.contains(&ATHLETIC_STANDARD_VERSION));
    }
}
