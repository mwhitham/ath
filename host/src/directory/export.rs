//! The host's rows about one person, for the account page's download (spec
//! section 15.4, D402). Each table's rows go as they are
//! stored, with every column, except the hashes of codes and page session
//! keys, which say nothing about the person and must not be shown again.

use athleticstandard::store::replica::SqlValue;
use serde_json::{Map, Value};

use super::{t, Directory};
use crate::db::DbResult;

/// Columns that hold a hash of a code or a key, or a page's form token.
const SECRET_COLUMNS: &[&str] =
    &["code_hash", "session_hash", "csrf", "activation_hash", "state_hash", "browser_hash", "verifier"];

/// Each table, the name it has in the download, and which of its rows are
/// about the person: `?1` is the person's ID, `?2` their coach ID, and
/// `{athletes}` the list of their athlete IDs. The grants and read counts of
/// their own records, the chat app approvals, consents, computer links, and
/// the audit log have their own parts of the download.
const TABLES: &[(&str, &str, &str)] = &[
    ("app_connections", "app_connections", "resource_id IN ({athletes})"),
    ("invitations", "invitations", "resource_id IN ({athletes}) OR created_by = ?1 OR used_by = ?1"),
    ("grants_held", "grants", "coach_principal_id = ?1"),
    ("reads_made", "access_log", "recipient_id IN (?1, ?2)"),
    ("guardians", "guardians", "resource_id IN ({athletes}) OR guardian_principal_id = ?1"),
    ("guardian_invitations", "guardian_invitations", "resource_id IN ({athletes}) OR created_by = ?1 OR used_by = ?1"),
    ("notices", "notices", "resource_id IN ({athletes})"),
    ("access_reviews", "access_reviews", "resource_id IN ({athletes})"),
    ("connection_status", "connection_status", "resource_id IN ({athletes})"),
    ("service_records", "service_records", "resource_id IN ({athletes})"),
    ("transfers", "transfers", "resource_id IN ({athletes})"),
    ("erasure_intents", "erasure_intents", "resource_id IN ({athletes})"),
    ("host_requests", "host_requests", "principal_id = ?1"),
    ("chat_app_requests", "chat_app_requests", "principal_id = ?1"),
    ("deletions", "deletions", "principal_id = ?1"),
    ("deletion_requests", "deletion_requests", "principal_id = ?1"),
];

/// The highest `?N` in a statement, or 0 when it has none.
fn highest_number(sql: &str) -> usize {
    sql.split('?')
        .skip(1)
        .filter_map(|rest| rest.split(|c: char| !c.is_ascii_digit()).next().and_then(|digits| digits.parse().ok()))
        .max()
        .unwrap_or(0)
}

fn json(value: &SqlValue) -> Value {
    match value {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(number) => Value::from(*number),
        SqlValue::Real(number) => serde_json::Number::from_f64(*number).map_or(Value::Null, Value::Number),
        SqlValue::Text(text) => Value::String(text.clone()),
    }
}

impl Directory {
    /// The rows about this person in the tables of [`TABLES`], by the name
    /// each has in the download. `athlete_ids` are every copy they own.
    pub async fn rows_about(&self, principal_id: &str, athlete_ids: &[String]) -> DbResult<Map<String, Value>> {
        let coach_id = self
            .principal_by_id(principal_id)
            .await?
            .map(|principal| principal.coach_id)
            .unwrap_or_else(|| principal_id.to_string());
        let athletes = if athlete_ids.is_empty() {
            "NULL".to_string()
        } else {
            (0..athlete_ids.len()).map(|index| format!("?{}", index + 3)).collect::<Vec<_>>().join(", ")
        };
        let mut params = vec![t(principal_id), t(&coach_id)];
        params.extend(athlete_ids.iter().map(|id| t(id)));
        let mut found = Map::new();
        for (name, table, filter) in TABLES {
            let columns: Vec<String> = self
                .db
                .query(&format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid"), Vec::new())
                .await?
                .iter()
                .filter_map(|row| row.first().and_then(crate::db::text).map(str::to_string))
                .filter(|column| !SECRET_COLUMNS.contains(&column.as_str()))
                .collect();
            let selected = columns.iter().map(|column| format!("\"{column}\"")).collect::<Vec<_>>().join(", ");
            // A statement takes as many values as its highest number.
            let filter = filter.replace("{athletes}", &athletes);
            let highest = highest_number(&filter);
            let rows = self
                .db
                .query(
                    &format!("SELECT {selected} FROM {table} WHERE {filter} ORDER BY rowid"),
                    params[..highest].to_vec(),
                )
                .await?;
            let rows: Vec<Value> = rows
                .iter()
                .map(|row| Value::Object(columns.iter().cloned().zip(row.iter().map(json)).collect()))
                .collect();
            found.insert((*name).to_string(), Value::Array(rows));
        }
        Ok(found)
    }
}
