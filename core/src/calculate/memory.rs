//! Calculations on records an app supplied (D326).
//!
//! A [`SnapshotBuilder`] takes batches of current records, checks each one as
//! a complete current record, and refuses a batch with an invalid record or an
//! ID it already holds. A refused batch leaves the builder as it was.
//! [`SnapshotBuilder::finish`] gives an immutable [`RecordSnapshot`] that
//! answers every calculation request the way the SQLite reader does: the same
//! filters on the same typed fields, and the same order.
//!
//! The supplied records are all the data a calculation sees. A missing source,
//! linked record, or athlete profile has the effect it has in a database that
//! lacks that record: a range input whose source is missing is left out, as
//! the SQL join leaves it out, and a missing profile means no saved timezone.
//! Deleted records may be supplied. They are never inputs, but a deleted
//! source still names its type, as its typed row does in a database.
//!
//! A snapshot does not hold the readings of device recordings yet. A
//! calculation that reads recordings or the intensity reference in effect,
//! such as the 3.0.0 workout operations and the threshold methods, is refused
//! with a message that says to run it on a database.

use std::collections::{HashMap, HashSet};

use super::definition::OneRecordCalculation;
use super::methods::Profile;
use super::range::RecordKind;
use super::reader::{
    CalculationReader, HeartRateRequest, InputRequest, MeasurementType, PeriodRequest, RangeInput, RelatedRequest,
    SampleRow, SessionType,
};
use super::record::{RecordedInputs, StoredRecord};
use super::window::{ThresholdRequest, ThresholdRun};
use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::model::{CurrentRecord, PathSegment, RecordData, SourceType};

/// One supplied record: what a calculation reads, and the typed record its
/// filters read, as the store's typed tables hold it.
#[derive(Debug, Clone)]
struct Entry {
    stored: StoredRecord,
    created_at: String,
    is_deleted: bool,
    record: RecordData,
}

impl Entry {
    fn new(record: CurrentRecord) -> Result<Entry> {
        // The same JSON text the store writes and a calculation reads back.
        let data = json::parse(&record.data.to_json())?;
        let extensions = match &record.extensions {
            Some(map) => Some(json::parse(&json::to_string(&Value::Object(map.0.clone())))?),
            None => None,
        };
        Ok(Entry {
            stored: StoredRecord {
                record_id: record.record_id.clone(),
                record_type: record.record_type().as_str().to_string(),
                revision: record.current_revision,
                data,
                extensions,
            },
            created_at: record.created_at,
            is_deleted: record.is_deleted,
            record: record.data,
        })
    }

    fn id(&self) -> &str {
        &self.stored.record_id
    }

    /// The typed value row of a measurement, score, or summary record.
    fn value_row(&self) -> Option<ValueRow<'_>> {
        Some(match &self.record {
            RecordData::PointMeasurement(d) => ValueRow {
                table: Table::Points,
                source_id: &d.source_id,
                key: d.quantity.as_str(),
                recorded_at: d.recorded_at.as_deref(),
                value: d.value.standard_value,
                unit: &d.value.standard_unit,
            },
            RecordData::MeasurementSample(d) => ValueRow {
                table: Table::Samples,
                source_id: &d.source_id,
                key: d.quantity.as_str(),
                recorded_at: Some(&d.recorded_at),
                value: d.value.standard_value,
                unit: &d.value.standard_unit,
            },
            RecordData::ProviderScore(d) => ValueRow {
                table: Table::Scores,
                source_id: &d.source_id,
                key: &d.metric,
                recorded_at: d.recorded_at.as_deref(),
                value: d.value.standard_value,
                unit: &d.value.standard_unit,
            },
            RecordData::ProviderSummary(d) => ValueRow {
                table: Table::Summaries,
                source_id: &d.source_id,
                key: &d.summary_type,
                recorded_at: d.recorded_at.as_deref(),
                value: d.value.standard_value,
                unit: &d.value.standard_unit,
            },
            _ => return None,
        })
    }

    fn input(&self, source_id: &str, recorded_at: &str, value: f64, unit: &str, period: Option<Value>) -> RangeInput {
        RangeInput {
            record_id: self.id().to_string(),
            revision: self.stored.revision,
            source_id: source_id.to_string(),
            recorded_at: recorded_at.to_string(),
            value,
            unit: unit.to_string(),
            period,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Table {
    Points,
    Samples,
    Scores,
    Summaries,
}

/// The typed columns a range filter reads.
struct ValueRow<'a> {
    table: Table,
    source_id: &'a str,
    /// The quantity, metric, or summary type.
    key: &'a str,
    recorded_at: Option<&'a str>,
    value: f64,
    unit: &'a str,
}

/// Collects batches of current records for a [`RecordSnapshot`].
#[derive(Debug, Default)]
pub struct SnapshotBuilder {
    entries: Vec<Entry>,
    ids: HashSet<String>,
}

impl SnapshotBuilder {
    /// An empty builder.
    pub fn new() -> Self {
        SnapshotBuilder::default()
    }

    /// The number of records added so far.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no record has been added.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Add one batch: a JSON array of current records, the shape
    /// `ath records list --json` prints and a package holds. Every record is
    /// checked as a complete current record. A batch with an invalid record,
    /// or a record ID already added, is refused, and nothing in it is added.
    /// Returns the number of records held after the batch.
    pub fn add_batch(&mut self, batch: &Value) -> Result<usize> {
        let Value::Array(items) = batch else {
            return Err(Error::other("a batch of records must be a JSON array of current records"));
        };
        let mut staged = Vec::with_capacity(items.len());
        let mut seen = HashSet::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let record = CurrentRecord::from_value(item)
                .map_err(|error| Error::Invalid(error.under(&[PathSegment::Index(index)])))?;
            if self.ids.contains(&record.record_id) || !seen.insert(record.record_id.clone()) {
                return Err(Error::refused(format!(
                    "record {} is already in this snapshot; each current record is supplied once",
                    record.record_id
                )));
            }
            staged.push(Entry::new(record)?);
        }
        self.ids.extend(seen);
        self.entries.extend(staged);
        Ok(self.entries.len())
    }

    /// The finished snapshot. It cannot change.
    pub fn finish(self) -> RecordSnapshot {
        let by_id = self.entries.iter().enumerate().map(|(index, entry)| (entry.id().to_string(), index)).collect();
        let source_types = self
            .entries
            .iter()
            .filter_map(|entry| match &entry.record {
                RecordData::Source(source) => Some((entry.id().to_string(), source.source_type)),
                _ => None,
            })
            .collect();
        RecordSnapshot { entries: self.entries, by_id, source_types }
    }
}

/// Records an app supplied, ready for calculations. Immutable and safe to share
/// between threads.
#[derive(Debug)]
pub struct RecordSnapshot {
    entries: Vec<Entry>,
    by_id: HashMap<String, usize>,
    /// Every supplied source, deleted ones included, by record ID.
    source_types: HashMap<String, SourceType>,
}

impl RecordSnapshot {
    /// The number of records supplied, deleted ones included.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no record was supplied.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn current(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| !entry.is_deleted)
    }

    /// A range input's source must exist and must not be a manual source, as
    /// the SQL join on `sources` requires.
    fn device_source(&self, source_id: &str) -> bool {
        self.source_types.get(source_id).is_some_and(|source_type| *source_type != SourceType::Manual)
    }

    fn first_profile(&self) -> Option<&Entry> {
        self.current()
            .filter(|entry| matches!(entry.record, RecordData::AthleteProfile(_)))
            .min_by(|left, right| (&left.created_at, left.id()).cmp(&(&right.created_at, right.id())))
    }
}

/// Sort by a text key that may be absent (absent first, as SQL sorts NULL),
/// then by record ID. The sort is stable.
fn sort_by_key_then_id<T>(items: &mut [T], key: impl Fn(&T) -> (Option<&str>, &str)) {
    items.sort_by(|left, right| key(left).cmp(&key(right)));
}

fn within(at: &str, from: &str, to: &str) -> bool {
    at >= from && at <= to
}

/// The refusal for a calculation that reads device recordings or intensity
/// references, which a snapshot does not hold yet (D326).
fn needs_database(operation: &str) -> Error {
    Error::refused(format!(
        "{operation} reads device recordings and intensity references, which a record snapshot does not hold; run it on a database"
    ))
}

impl CalculationReader for RecordSnapshot {
    type Error = Error;

    fn current_record(&self, record_id: &str) -> Result<Option<StoredRecord>> {
        Ok(self
            .by_id
            .get(record_id)
            .map(|index| &self.entries[*index])
            .filter(|entry| !entry.is_deleted)
            .map(|entry| entry.stored.clone()))
    }

    fn related_records(&self, request: &RelatedRequest<'_>) -> Result<Vec<StoredRecord>> {
        let mut found: Vec<(Option<&str>, &Entry)> = Vec::new();
        for entry in self.current() {
            let key = match (request, &entry.record) {
                (RelatedRequest::PointsOfQuantity { source_id, quantity }, RecordData::PointMeasurement(d))
                    if d.source_id == *source_id && d.quantity.as_str() == *quantity =>
                {
                    Some(d.recorded_at.as_deref())
                }
                (
                    RelatedRequest::SessionsOfSource { session_type: SessionType::Sleep, source_id },
                    RecordData::SleepSession(d),
                ) if d.source_id == *source_id => Some(Some(entry.created_at.as_str())),
                (
                    RelatedRequest::SessionsOfSource { session_type: SessionType::Workout, source_id },
                    RecordData::WorkoutSession(d),
                ) if d.source_id == *source_id => Some(Some(entry.created_at.as_str())),
                (
                    RelatedRequest::MeasurementsInWindow {
                        measurement_type: MeasurementType::Point,
                        source_id,
                        quantity,
                        from,
                        to,
                    },
                    RecordData::PointMeasurement(d),
                ) if d.source_id == *source_id
                    && d.quantity.as_str() == *quantity
                    && d.recorded_at.as_deref().is_some_and(|at| within(at, from, to)) =>
                {
                    Some(d.recorded_at.as_deref())
                }
                (
                    RelatedRequest::MeasurementsInWindow {
                        measurement_type: MeasurementType::Sample,
                        source_id,
                        quantity,
                        from,
                        to,
                    },
                    RecordData::MeasurementSample(d),
                ) if d.source_id == *source_id
                    && d.quantity.as_str() == *quantity
                    && within(&d.recorded_at, from, to) =>
                {
                    Some(Some(d.recorded_at.as_str()))
                }
                (RelatedRequest::SleepStartingInWindow { source_id, from, to }, RecordData::SleepSession(d))
                    if d.source_id == *source_id && within(&d.start_at, from, to) =>
                {
                    Some(Some(d.start_at.as_str()))
                }
                _ => None,
            };
            if let Some(key) = key {
                found.push((key, entry));
            }
        }
        sort_by_key_then_id(&mut found, |(key, entry)| (*key, entry.id()));
        Ok(found.into_iter().map(|(_, entry)| entry.stored.clone()).collect())
    }

    fn heart_rate_samples(&self, request: &HeartRateRequest<'_>) -> Result<Vec<SampleRow>> {
        let mut rows: Vec<SampleRow> = self
            .current()
            .filter_map(|entry| match &entry.record {
                RecordData::MeasurementSample(d)
                    if d.source_id == request.source_id
                        && d.quantity.as_str() == "heart_rate"
                        && within(&d.recorded_at, request.start_at, request.end_at) =>
                {
                    Some(SampleRow {
                        recorded_at: d.recorded_at.clone(),
                        value: d.value.standard_value,
                        record_id: entry.id().to_string(),
                        revision: entry.stored.revision,
                    })
                }
                _ => None,
            })
            .collect();
        sort_by_key_then_id(&mut rows, |row| (Some(row.recorded_at.as_str()), row.record_id.as_str()));
        Ok(rows)
    }

    fn athlete_profile(&self) -> Result<Profile> {
        let Some(profile) = self.first_profile() else {
            return Ok(Profile::default());
        };
        let text = |key: &str| profile.stored.data.get(key).and_then(Value::as_str).map(str::to_string);
        Ok(Profile {
            time_zone: text("default_time_zone"),
            sex: text("sex"),
            birth_year: profile.stored.data.get("birth_year").and_then(Value::as_i64).map(|year| year as i32),
        })
    }

    fn saved_time_zone(&self) -> Result<Option<String>> {
        Ok(self.first_profile().and_then(|profile| match &profile.record {
            RecordData::AthleteProfile(d) => d.default_time_zone.clone(),
            _ => None,
        }))
    }

    fn range_inputs(&self, request: &InputRequest<'_>) -> Result<Vec<RangeInput>> {
        let tables: &[Table] = match request.record_kind {
            RecordKind::ProviderScore => &[Table::Scores],
            RecordKind::ProviderSummary => &[Table::Summaries],
            _ => &[Table::Points, Table::Samples],
        };
        let mut rows = Vec::new();
        for entry in self.current() {
            let Some(row) = entry.value_row() else {
                continue;
            };
            let Some(at) = row.recorded_at else {
                continue;
            };
            if !tables.contains(&row.table)
                || row.key != request.quantity
                || request.source_id.is_some_and(|source| row.source_id != source)
                || request.from.is_some_and(|from| at < from)
                || request.to.is_some_and(|to| at > to)
                || !self.device_source(row.source_id)
            {
                continue;
            }
            rows.push(entry.input(row.source_id, at, row.value, row.unit, None));
        }
        rows.sort_by(|left, right| {
            (&left.source_id, &left.recorded_at, &left.record_id).cmp(&(
                &right.source_id,
                &right.recorded_at,
                &right.record_id,
            ))
        });
        rows.truncate(request.limit);
        Ok(rows)
    }

    fn period_inputs(&self, request: &PeriodRequest<'_>) -> Result<Vec<RangeInput>> {
        // Each base row: the record, its source, and one value, in the order
        // of the SQL union.
        let mut base: Vec<(&Entry, &str, f64, String)> = Vec::new();
        match request.record_kind {
            RecordKind::SessionSummary => {
                for wanted in [SessionType::Sleep, SessionType::Workout] {
                    for entry in &self.entries {
                        let source_id = match (&entry.record, wanted) {
                            (RecordData::SleepSession(d), SessionType::Sleep) => &d.source_id,
                            (RecordData::WorkoutSession(d), SessionType::Workout) => &d.source_id,
                            _ => continue,
                        };
                        let summaries = entry.stored.data.get("source_reported_summaries").and_then(Value::as_array);
                        for summary in summaries.into_iter().flatten() {
                            if summary.get("summary_type").and_then(Value::as_str) != Some(request.quantity) {
                                continue;
                            }
                            let value = summary.get("standard_value").and_then(Value::as_f64).unwrap_or(0.0);
                            let unit = summary.get("standard_unit").and_then(Value::as_str).unwrap_or("").to_string();
                            base.push((entry, source_id, value, unit));
                        }
                    }
                }
            }
            kind => {
                let tables: &[Table] = match kind {
                    RecordKind::ProviderScore => &[Table::Scores],
                    RecordKind::ProviderSummary => &[Table::Summaries],
                    _ => &[Table::Points, Table::Samples],
                };
                for table in tables {
                    for entry in &self.entries {
                        if let Some(row) = entry.value_row() {
                            if row.table == *table && row.key == request.quantity {
                                base.push((entry, row.source_id, row.value, row.unit.to_string()));
                            }
                        }
                    }
                }
            }
        }
        let mut rows: Vec<(Option<String>, RangeInput)> = Vec::new();
        for (entry, source_id, value, unit) in base {
            if entry.is_deleted
                || !self.device_source(source_id)
                || request.source_id.is_some_and(|source| source_id != source)
            {
                continue;
            }
            for period in entry.record.provider_reporting_periods() {
                if period.period_type != request.period_type {
                    continue;
                }
                let key = period.provider_date.clone().or_else(|| period.start_at.clone());
                let inside = |bound: Option<&str>, keep: fn(&str, &str) -> bool| match bound {
                    None => true,
                    Some(bound) => key.as_deref().is_some_and(|key| keep(key, bound)),
                };
                if !inside(request.from, |key, from| key >= from) || !inside(request.to, |key, to| key <= to) {
                    continue;
                }
                // The same JSON text the store keeps for the period.
                let period_value = json::parse(&json::encode(period))?;
                rows.push((key, entry.input(source_id, "", value, &unit, Some(period_value))));
            }
        }
        rows.sort_by(|left, right| {
            (&left.1.source_id, &left.0, &left.1.record_id).cmp(&(&right.1.source_id, &right.0, &right.1.record_id))
        });
        rows.truncate(request.limit);
        Ok(rows.into_iter().map(|(_, row)| row).collect())
    }

    fn recorded_inputs(
        &self,
        calculation: &OneRecordCalculation,
        _record: &StoredRecord,
        _profile: &Profile,
    ) -> Result<RecordedInputs> {
        Err(needs_database(calculation.operation()))
    }

    fn threshold(&self, request: &ThresholdRequest<'_>, _profile: &Profile) -> Result<ThresholdRun> {
        Err(needs_database(request.operation))
    }
}
