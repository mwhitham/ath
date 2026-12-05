//! The SQLite reader for calculations (D326).
//!
//! Each request runs the indexed query the desktop has always run: typed
//! columns only, with the source and window filters inside each union branch
//! so each branch uses its lookup index. The caller holds one read snapshot
//! around a calculation, so every request sees the same database state. The
//! arithmetic and receipts live in the core.

use rusqlite::types::Value as Sql;
use rusqlite::{params, Connection, OptionalExtension};

use athleticstandard_core::calculate::methods::Profile;
use athleticstandard_core::calculate::reader::{
    CalculationReader, HeartRateRequest, InputRequest, MeasurementType, PeriodRequest, RangeInput, RelatedRequest,
    SampleRow, SessionType,
};
use athleticstandard_core::calculate::record::RecordedInputs;
use athleticstandard_core::calculate::window::{ThresholdRequest, ThresholdRun};
use athleticstandard_core::calculate::{OneRecordCalculation, RecordKind, StoredRecord};

use crate::error::{Error, Result};
use crate::json::{self, Value};

/// A current, not deleted record, or the published refusal. The desktop's
/// own 3.0.0 reads (recordings, plans, threshold windows) use it.
pub(crate) fn stored_record(connection: &Connection, record_id: &str) -> Result<StoredRecord> {
    athleticstandard_core::calculate::record::stored_record(&SqliteReader::new(connection), record_id)
}

/// Calculation requests answered from one open database connection.
pub struct SqliteReader<'c> {
    connection: &'c Connection,
}

impl<'c> SqliteReader<'c> {
    pub fn new(connection: &'c Connection) -> Self {
        SqliteReader { connection }
    }

    /// A current, not deleted record's stored data.
    fn stored_record(&self, record_id: &str) -> Result<Option<StoredRecord>> {
        let row: Option<(String, String, i64, String, Option<String>)> = self
            .connection
            .query_row(
                "SELECT records.record_id, records.record_type, records.current_revision, record_revisions.record_json,
                        record_revisions.extensions_json
                 FROM records
                 JOIN record_revisions
                   ON record_revisions.record_id = records.record_id
                  AND record_revisions.revision = records.current_revision
                 WHERE records.record_id = ?1 AND records.is_deleted = 0",
                [record_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()?;
        let Some((record_id, record_type, revision, record_json, extensions_json)) = row else {
            return Ok(None);
        };
        let extensions = extensions_json.map(|text| json::parse(&text)).transpose()?;
        Ok(Some(StoredRecord {
            record_id,
            record_type,
            revision: revision as u64,
            data: json::parse(&record_json)?,
            extensions,
        }))
    }

    fn stored_records(&self, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<StoredRecord>> {
        let mut statement = self.connection.prepare(sql)?;
        let ids =
            statement.query_map(args, |row| row.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(ids.iter().map(|id| self.stored_record(id)).collect::<Result<Vec<_>>>()?.into_iter().flatten().collect())
    }
}

impl CalculationReader for SqliteReader<'_> {
    type Error = Error;

    fn current_record(&self, record_id: &str) -> Result<Option<StoredRecord>> {
        self.stored_record(record_id)
    }

    fn related_records(&self, request: &RelatedRequest<'_>) -> Result<Vec<StoredRecord>> {
        match *request {
            RelatedRequest::PointsOfQuantity { source_id, quantity } => self.stored_records(
                "SELECT records.record_id
                 FROM point_measurements
                 JOIN records ON records.record_id = point_measurements.record_id
                 WHERE point_measurements.source_id = ?1
                   AND point_measurements.quantity = ?2
                   AND records.is_deleted = 0
                 ORDER BY point_measurements.recorded_at, records.record_id",
                params![source_id, quantity],
            ),
            RelatedRequest::SessionsOfSource { session_type, source_id } => {
                let table = match session_type {
                    SessionType::Sleep => "sleep_sessions",
                    SessionType::Workout => "workout_sessions",
                };
                self.stored_records(
                    &format!(
                        "SELECT records.record_id
                         FROM {table}
                         JOIN records ON records.record_id = {table}.record_id
                         WHERE {table}.source_id = ?1 AND records.is_deleted = 0
                         ORDER BY records.created_at, records.record_id"
                    ),
                    params![source_id],
                )
            }
            RelatedRequest::MeasurementsInWindow { measurement_type, source_id, quantity, from, to } => {
                let table = match measurement_type {
                    MeasurementType::Point => "point_measurements",
                    MeasurementType::Sample => "measurement_samples",
                };
                self.stored_records(
                    &format!(
                        "SELECT records.record_id
                         FROM {table}
                         JOIN records ON records.record_id = {table}.record_id
                         WHERE {table}.source_id = ?1 AND {table}.quantity = ?2
                           AND {table}.recorded_at >= ?3 AND {table}.recorded_at <= ?4
                           AND records.is_deleted = 0
                         ORDER BY {table}.recorded_at, records.record_id"
                    ),
                    params![source_id, quantity, from, to],
                )
            }
            RelatedRequest::SleepStartingInWindow { source_id, from, to } => self.stored_records(
                "SELECT records.record_id
                 FROM sleep_sessions
                 JOIN records ON records.record_id = sleep_sessions.record_id
                 WHERE sleep_sessions.source_id = ?1
                   AND sleep_sessions.start_at >= ?2 AND sleep_sessions.start_at <= ?3
                   AND records.is_deleted = 0
                 ORDER BY sleep_sessions.start_at, records.record_id",
                params![source_id, from, to],
            ),
        }
    }

    fn heart_rate_samples(&self, request: &HeartRateRequest<'_>) -> Result<Vec<SampleRow>> {
        let mut statement = self.connection.prepare(
            "SELECT measurement_samples.recorded_at, measurement_samples.standard_value,
                    records.record_id, records.current_revision
             FROM measurement_samples
             JOIN records ON records.record_id = measurement_samples.record_id
             WHERE measurement_samples.source_id = ?1 AND measurement_samples.quantity = 'heart_rate'
               AND measurement_samples.recorded_at >= ?2 AND measurement_samples.recorded_at <= ?3
               AND records.is_deleted = 0
             ORDER BY measurement_samples.recorded_at, records.record_id",
        )?;
        let rows = statement
            .query_map(params![request.source_id, request.start_at, request.end_at], |row| {
                Ok(SampleRow {
                    recorded_at: row.get(0)?,
                    value: row.get(1)?,
                    record_id: row.get(2)?,
                    revision: row.get::<_, i64>(3)? as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn athlete_profile(&self) -> Result<Profile> {
        let json: Option<String> = self
            .connection
            .query_row(
                "SELECT record_revisions.record_json
                 FROM records
                 JOIN record_revisions
                   ON record_revisions.record_id = records.record_id
                  AND record_revisions.revision = records.current_revision
                 WHERE records.record_type = 'athlete_profile' AND records.is_deleted = 0
                 ORDER BY records.created_at, records.record_id
                 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let Some(json) = json else {
            return Ok(Profile::default());
        };
        let data = json::parse(&json)?;
        let text = |key: &str| data.get(key).and_then(Value::as_str).map(str::to_string);
        Ok(Profile {
            time_zone: text("default_time_zone"),
            sex: text("sex"),
            birth_year: data.get("birth_year").and_then(Value::as_i64).map(|year| year as i32),
        })
    }

    fn saved_time_zone(&self) -> Result<Option<String>> {
        crate::view::calendar::saved_time_zone(self.connection)
    }

    fn range_inputs(&self, request: &InputRequest<'_>) -> Result<Vec<RangeInput>> {
        let (sql, args) = inputs_sql(request);
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement
            .query_map(rusqlite::params_from_iter(args), |row| {
                Ok(RangeInput {
                    record_id: row.get(0)?,
                    revision: row.get::<_, i64>(1)? as u64,
                    source_id: row.get(2)?,
                    recorded_at: row.get(3)?,
                    value: row.get(4)?,
                    unit: row.get(5)?,
                    period: None,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn period_inputs(&self, request: &PeriodRequest<'_>) -> Result<Vec<RangeInput>> {
        let quantity = request.quantity;
        let (values_sql, mut args): (&str, Vec<Sql>) = match request.record_kind {
            RecordKind::ProviderScore => (
                "SELECT provider_scores.record_id, provider_scores.source_id, provider_scores.standard_value, provider_scores.standard_unit
                 FROM provider_scores WHERE provider_scores.metric = ?",
                vec![Sql::Text(quantity.into())],
            ),
            RecordKind::ProviderSummary => (
                "SELECT provider_summaries.record_id, provider_summaries.source_id, provider_summaries.standard_value, provider_summaries.standard_unit
                 FROM provider_summaries WHERE provider_summaries.summary_type = ?",
                vec![Sql::Text(quantity.into())],
            ),
            RecordKind::SessionSummary => (
                "SELECT sleep_sessions.record_id, sleep_sessions.source_id,
                        CAST(json_extract(summary.value, '$.standard_value') AS REAL) AS standard_value,
                        CAST(json_extract(summary.value, '$.standard_unit') AS TEXT) AS standard_unit
                 FROM sleep_sessions JOIN json_each(sleep_sessions.data_json, '$.source_reported_summaries') AS summary
                 WHERE json_extract(summary.value, '$.summary_type') = ?
                 UNION ALL
                 SELECT workout_sessions.record_id, workout_sessions.source_id,
                        CAST(json_extract(summary.value, '$.standard_value') AS REAL),
                        CAST(json_extract(summary.value, '$.standard_unit') AS TEXT)
                 FROM workout_sessions JOIN json_each(workout_sessions.data_json, '$.source_reported_summaries') AS summary
                 WHERE json_extract(summary.value, '$.summary_type') = ?",
                vec![Sql::Text(quantity.into()), Sql::Text(quantity.into())],
            ),
            RecordKind::Measurement => (
                "SELECT point_measurements.record_id, point_measurements.source_id, point_measurements.standard_value, point_measurements.standard_unit
                 FROM point_measurements WHERE point_measurements.quantity = ?
                 UNION ALL
                 SELECT measurement_samples.record_id, measurement_samples.source_id, measurement_samples.standard_value, measurement_samples.standard_unit
                 FROM measurement_samples WHERE measurement_samples.quantity = ?",
                vec![Sql::Text(quantity.into()), Sql::Text(quantity.into())],
            ),
        };
        let mut conditions = vec![
            "records.is_deleted = 0".to_string(),
            "sources.source_type <> 'manual'".to_string(),
            "provider_reporting_periods.period_type = ?".to_string(),
        ];
        args.push(Sql::Text(request.period_type.as_str().into()));
        if let Some(source) = request.source_id {
            conditions.push("values_by_record.source_id = ?".into());
            args.push(Sql::Text(source.to_string()));
        }
        let period_key = "COALESCE(provider_reporting_periods.provider_date, provider_reporting_periods.start_at)";
        if let Some(from) = request.from {
            conditions.push(format!("{period_key} >= ?"));
            args.push(Sql::Text(from.to_string()));
        }
        if let Some(to) = request.to {
            conditions.push(format!("{period_key} <= ?"));
            args.push(Sql::Text(to.to_string()));
        }
        args.push(Sql::Integer(request.limit as i64));
        let sql = format!(
            "WITH values_by_record AS ({values_sql})
             SELECT values_by_record.record_id, records.current_revision, values_by_record.source_id,
                    values_by_record.standard_value, values_by_record.standard_unit, provider_reporting_periods.period_json
             FROM values_by_record
             JOIN records ON records.record_id = values_by_record.record_id
             JOIN sources ON sources.record_id = values_by_record.source_id
             JOIN provider_reporting_periods ON provider_reporting_periods.owner_record_id = values_by_record.record_id
             WHERE {}
             ORDER BY values_by_record.source_id, {period_key}, values_by_record.record_id
             LIMIT ?",
            conditions.join(" AND ")
        );
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement
            .query_map(rusqlite::params_from_iter(args), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(record_id, revision, source_id, value, unit, period_json)| {
                Ok(RangeInput {
                    record_id,
                    revision: revision as u64,
                    source_id,
                    recorded_at: String::new(),
                    value,
                    unit,
                    period: Some(json::parse(&period_json)?),
                })
            })
            .collect()
    }

    fn recorded_inputs(
        &self,
        calculation: &OneRecordCalculation,
        record: &StoredRecord,
        profile: &Profile,
    ) -> Result<RecordedInputs> {
        super::recorded_inputs::read(self.connection, calculation, record, profile)
    }

    fn threshold(&self, request: &ThresholdRequest<'_>, profile: &Profile) -> Result<ThresholdRun> {
        super::window::run(self.connection, request, profile)
    }

    fn after_target_read(&self) -> Result<()> {
        crate::package::failpoint!("calculate.apply_after_target");
        Ok(())
    }

    fn after_inputs_read(&self) -> Result<()> {
        crate::package::failpoint!("calculate.after_inputs");
        Ok(())
    }
}

/// One branch of the union: a typed table's rows for a quantity, with the
/// source and window filters inside the branch so each uses its lookup index.
fn branch(
    table: &str,
    quantity_column: &str,
    require_instant: bool,
    request: &InputRequest<'_>,
    args: &mut Vec<Sql>,
) -> String {
    let mut conditions = vec![format!("{table}.{quantity_column} = ?")];
    args.push(Sql::Text(request.quantity.to_string()));
    if require_instant {
        conditions.push(format!("{table}.recorded_at IS NOT NULL"));
    }
    if let Some(source) = request.source_id {
        conditions.push(format!("{table}.source_id = ?"));
        args.push(Sql::Text(source.to_string()));
    }
    if let Some(from) = request.from {
        conditions.push(format!("{table}.recorded_at >= ?"));
        args.push(Sql::Text(from.to_string()));
    }
    if let Some(to) = request.to {
        conditions.push(format!("{table}.recorded_at <= ?"));
        args.push(Sql::Text(to.to_string()));
    }
    format!(
        "SELECT {table}.record_id, {table}.source_id, {table}.recorded_at, {table}.standard_value, {table}.standard_unit
         FROM {table} WHERE {}",
        conditions.join(" AND ")
    )
}

/// The SQL and arguments that read instant inputs. Only typed columns are
/// read, and each union branch filters inside itself so it can use its
/// lookup index; no stored record JSON is scanned.
fn inputs_sql(request: &InputRequest<'_>) -> (String, Vec<Sql>) {
    let mut args = Vec::new();
    let values_sql = match request.record_kind {
        RecordKind::ProviderScore => branch("provider_scores", "metric", true, request, &mut args),
        RecordKind::ProviderSummary => branch("provider_summaries", "summary_type", true, request, &mut args),
        _ => {
            let points = branch("point_measurements", "quantity", true, request, &mut args);
            let samples = branch("measurement_samples", "quantity", false, request, &mut args);
            format!("{points} UNION ALL {samples}")
        }
    };
    args.push(Sql::Integer(request.limit as i64));
    let sql = format!(
        "SELECT values_by_record.record_id, records.current_revision, values_by_record.source_id,
                values_by_record.recorded_at, values_by_record.standard_value, values_by_record.standard_unit
         FROM ({values_sql}) AS values_by_record
         JOIN records ON records.record_id = values_by_record.record_id
         JOIN sources ON sources.record_id = values_by_record.source_id
         WHERE records.is_deleted = 0 AND sources.source_type <> 'manual'
         ORDER BY values_by_record.source_id, values_by_record.recorded_at, values_by_record.record_id
         LIMIT ?"
    );
    (sql, args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calculate::MAX_RUNTIME_INPUTS;
    use crate::store::{CreateOptions, Store};

    fn query_plan(connection: &Connection, sql: &str, args: Vec<Sql>) -> Vec<String> {
        let mut statement = connection.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        statement
            .query_map(rusqlite::params_from_iter(args), |row| row.get::<_, String>(3))
            .unwrap()
            .map(std::result::Result::unwrap)
            .collect()
    }

    #[test]
    fn bounded_inputs_use_lookup_indexes_and_never_read_stored_json() {
        let directory = crate::files::make_temporary_directory("ath-plan-").unwrap();
        let store = Store::create(directory.join("plan.ath.sqlite"), CreateOptions::default()).unwrap();
        for (kind, quantity, tables) in [
            (RecordKind::Measurement, "hrv_rmssd", vec!["point_measurements", "measurement_samples"]),
            (RecordKind::ProviderScore, "recovery", vec!["provider_scores"]),
            (RecordKind::ProviderSummary, "sleep_need", vec!["provider_summaries"]),
        ] {
            for (source, from, to) in
                [(None, None, None), (Some("s"), Some("2026-01-01T00:00:00.000Z"), Some("2026-02-01T00:00:00.000Z"))]
            {
                let request = InputRequest {
                    record_kind: kind,
                    quantity,
                    source_id: source,
                    from,
                    to,
                    limit: MAX_RUNTIME_INPUTS + 1,
                };
                let (sql, args) = inputs_sql(&request);
                let plan = query_plan(store.connection(), &sql, args);
                let text = plan.join("\n");
                for table in &tables {
                    assert!(
                        plan.iter()
                            .any(|step| step.starts_with(&format!("SEARCH {table} USING INDEX {table}_lookup_idx"))),
                        "{table} does not use its lookup index:\n{text}"
                    );
                    assert!(
                        !plan.iter().any(|step| step.starts_with(&format!("SCAN {table}"))),
                        "{table} is scanned:\n{text}"
                    );
                }
                assert!(!text.contains("record_revisions"), "stored JSON is read:\n{text}");
            }
        }
        drop(store);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
