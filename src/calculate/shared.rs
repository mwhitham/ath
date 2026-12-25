//! Read-only, recipient-scoped queries used by the companion and the host.
//! Filter each input in the same snapshot as the calculation. Never run an
//! owner's command and try to strip private data from its output.

use std::cell::RefCell;
use std::collections::BTreeMap;

use super::{
    CalculateOptions, CalculationReader, Group, OneRecordCalculation, Operation, RecordKind, SqliteReader, StoredRecord,
};
use crate::access::{AccessDescription, Category, Filter, RecordLookup};
use crate::model::{time::now_utc, ProviderReportingPeriodType, RecordType};
use crate::store::Store;
use crate::{Error, Result};
use athleticstandard_core::calculate::{
    methods::Profile,
    reader::{HeartRateRequest, InputRequest, PeriodRequest, RangeInput, RelatedRequest, SampleRow},
    record::RecordedInputs,
    ThresholdRequest, ThresholdRun,
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Query {
    Counts {
        record_type: Option<String>,
    },
    Measurements {
        quantity: String,
        record_type: Option<String>,
        source_id: Option<String>,
        from: Option<String>,
        to: Option<String>,
        limit: Option<usize>,
        after: Option<String>,
    },
    Calculate {
        operation: String,
        quantity: String,
        record_kind: Option<String>,
        period_type: Option<String>,
        source_id: Option<String>,
        compare_source_id: Option<String>,
        other_quantity: Option<String>,
        workout_session_id: Option<String>,
        from: Option<String>,
        to: Option<String>,
        time_zone: Option<String>,
        group: Option<String>,
    },
}

fn denied() -> Error {
    Error::refused("Check the shared inputs and calculation settings.")
}

struct Lookup<'a>(&'a Store);
impl RecordLookup for Lookup<'_> {
    fn current(&self, id: &str) -> Option<Value> {
        self.0.get_record(id).ok().flatten().map(|row| row.to_value())
    }
}

struct Shared<'a> {
    store: &'a Store,
    filter: Filter<'a>,
    categories: RefCell<Vec<Category>>,
}

impl Shared<'_> {
    fn visible(&self, record: &Value) -> Option<Value> {
        let shown = self.filter.record(record)?;
        let mut categories = self.categories.borrow_mut();
        for category in self.filter.categories_of(record) {
            if !categories.contains(&category) {
                categories.push(category);
            }
        }
        Some(shown)
    }

    fn inputs(&self, rows: Vec<RangeInput>, quantity: &str, kind: RecordKind) -> Result<Vec<RangeInput>> {
        let mut allowed = Vec::new();
        for row in rows {
            let Some(record) = self.store.get_record(&row.record_id)? else { return Err(denied()) };
            let Some(shown) = self.visible(&record.to_value()) else { continue };
            let data = &shown["data"];
            // An athlete can share the session and withhold one of its summaries.
            let value = if kind == RecordKind::SessionSummary {
                let Some(summary) = data["source_reported_summaries"].as_array().and_then(|items| {
                    items.iter().find(|s| {
                        s["summary_type"] == quantity
                            && s["standard_value"].as_f64() == Some(row.value)
                            && s["standard_unit"] == row.unit
                    })
                }) else {
                    continue;
                };
                summary
            } else {
                &data["value"]
            };
            if data["source_id"] != row.source_id
                || value["standard_value"].as_f64() != Some(row.value)
                || value["standard_unit"] != row.unit
                || (row.period.is_none() && data["recorded_at"] != row.recorded_at)
                || row
                    .period
                    .as_ref()
                    .is_some_and(|p| !data["provider_reporting_periods"].as_array().is_some_and(|a| a.contains(p)))
            {
                continue;
            }
            allowed.push(row);
        }
        Ok(allowed)
    }
}

// Only the four reads used by the range engine are available here. In
// particular, a caller cannot infer a hidden profile's default time zone.
impl CalculationReader for Shared<'_> {
    type Error = Error;
    fn saved_time_zone(&self) -> Result<Option<String>> {
        Ok(None)
    }
    fn current_record(&self, id: &str) -> Result<Option<StoredRecord>> {
        let Some(record) = self.store.get_record(id)? else { return Ok(None) };
        Ok(self.visible(&record.to_value()).map(|mut shown| StoredRecord {
            record_id: id.to_owned(),
            record_type: record.record_type().as_str().to_owned(),
            revision: record.current_revision,
            data: shown["data"].take(),
            extensions: None,
        }))
    }
    fn range_inputs(&self, request: &InputRequest<'_>) -> Result<Vec<RangeInput>> {
        let rows = SqliteReader::new(self.store.connection()).range_inputs(request)?;
        if rows.len() >= request.limit {
            return Err(denied());
        }
        self.inputs(rows, request.quantity, request.record_kind)
    }
    fn period_inputs(&self, request: &PeriodRequest<'_>) -> Result<Vec<RangeInput>> {
        let rows = SqliteReader::new(self.store.connection()).period_inputs(request)?;
        if rows.len() >= request.limit {
            return Err(denied());
        }
        self.inputs(rows, request.quantity, request.record_kind)
    }
    fn related_records(&self, _: &RelatedRequest<'_>) -> Result<Vec<StoredRecord>> {
        Err(denied())
    }
    fn heart_rate_samples(&self, _: &HeartRateRequest<'_>) -> Result<Vec<SampleRow>> {
        Err(denied())
    }
    fn athlete_profile(&self) -> Result<Profile> {
        Err(denied())
    }
    fn recorded_inputs(&self, _: &OneRecordCalculation, _: &StoredRecord, _: &Profile) -> Result<RecordedInputs> {
        Err(denied())
    }
    fn threshold(&self, _: &ThresholdRequest<'_>, _: &Profile) -> Result<ThresholdRun> {
        Err(denied())
    }
}

/// Return only what this recipient can read, plus the categories for the host's access log.
pub fn query(store: &Store, access: &AccessDescription, request: Value) -> Result<(Value, Vec<Category>)> {
    let query: Query = serde_json::from_value(request).map_err(|_| denied())?;
    store.read_snapshot(|| {
        let lookup = Lookup(store);
        let reader = Shared { store, filter: Filter::new(access, &now_utc(), &lookup), categories: RefCell::default() };
        let result = match query {
            Query::Counts { record_type } => {
                let mut counts = BTreeMap::new();
                let kind = record_type.as_deref().map(|key| RecordType::parse(key).ok_or_else(denied)).transpose()?;
                store.each_current_record(kind, false, |record| {
                    if reader.visible(&record.to_value()).is_some() {
                        *counts.entry(record.record_type().as_str()).or_insert(0_u64) += 1;
                    }
                    Ok(())
                })?;
                json!({"counts":counts,"total":counts.values().sum::<u64>()})
            }
            Query::Measurements { quantity, record_type, source_id, from, to, limit, after } => {
                let kind =
                    RecordType::parse(record_type.as_deref().unwrap_or("measurement_sample")).ok_or_else(denied)?;
                let limit = limit.unwrap_or(20);
                if !matches!(kind, RecordType::MeasurementSample | RecordType::PointMeasurement)
                    || !(1..=100).contains(&limit)
                    || from
                        .iter()
                        .chain(to.iter())
                        .any(|t| chrono::DateTime::parse_from_rfc3339(t).is_err() || t.len() != 24 || !t.ends_with('Z'))
                    || from.as_ref().zip(to.as_ref()).is_some_and(|(a, b)| a > b)
                {
                    return Err(denied());
                }
                let mut measurements = Vec::new();
                let mut next = None;
                let mut last = String::new();
                store.each_current_record(Some(kind), false, |record| {
                    if next.is_some() {
                        return Ok(());
                    }
                    let key = format!("{}~{}", record.created_at, record.record_id);
                    if after.as_ref().is_some_and(|cursor| &key <= cursor) {
                        return Ok(());
                    }
                    let raw = record.to_value();
                    let data = &raw["data"];
                    let at = data["recorded_at"].as_str();
                    if data["quantity"] != quantity
                        || source_id.as_ref().is_some_and(|s| data["source_id"] != *s)
                        || from.as_deref().is_some_and(|t| at.is_none_or(|d| d < t))
                        || to.as_deref().is_some_and(|t| at.is_none_or(|d| d > t))
                    {
                        return Ok(());
                    }
                    if let Some(shown) = reader.visible(&raw) {
                        if measurements.len() == limit {
                            next = Some(std::mem::take(&mut last));
                        } else {
                            measurements.push(shown);
                            last = key;
                        }
                    }
                    Ok(())
                })?;
                json!({"measurements":measurements,"next":next})
            }
            Query::Calculate {
                operation,
                quantity,
                record_kind,
                period_type,
                source_id,
                compare_source_id,
                other_quantity,
                workout_session_id,
                from,
                to,
                time_zone,
                group,
            } => {
                let mut options = CalculateOptions::new(Operation::parse(&operation).ok_or_else(denied)?, quantity);
                options.record_kind =
                    RecordKind::parse(record_kind.as_deref().unwrap_or("measurement")).ok_or_else(denied)?;
                options.provider_period_type = period_type
                    .as_deref()
                    .map(|p| ProviderReportingPeriodType::parse(p).ok_or_else(denied))
                    .transpose()?;
                options.group = Group::parse(group.as_deref().unwrap_or("none")).ok_or_else(denied)?;
                options.source_id = source_id;
                options.compare_source_id = compare_source_id;
                options.other_quantity = other_quantity;
                options.workout_session_id = workout_session_id;
                options.from = from;
                options.to = to;
                options.time_zone = time_zone;
                let receipt = super::range::calculate(&reader, &options).map_err(|_| denied())?;
                crate::json::to_value(&receipt)
            }
        };
        Ok((result, reader.categories.into_inner()))
    })
}
