//! `ath-host report-access`: which athletes' data was read in a window, and
//! which data categories, for a breach notice (spec section 15.4).
//!
//! It joins two logs. The access log counts reads through the host API by
//! coaches, apps, and services, by day. The audit log keeps each chat app's call
//! by the hosted connector. Neither holds a value, so the report holds none.
//! Both stay after a record or a reader's account is deleted (D391,
//! D413), so the report still lists those reads. A coach whose
//! account was deleted is listed by their principal ID, which holds no name,
//! marked `(account deleted)`.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};

use crate::api::AppState;

/// One athlete in the report.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reached {
    /// The athlete ID of a copy on this host, or the record's database ID when
    /// the record is only on a linked computer.
    pub athlete: String,
    /// The person who owns it, or `deleted` when the record was deleted since.
    pub owner: String,
    pub categories: BTreeSet<String>,
    /// Who read it: `person:<id>` for a coach, `app:<client>`, `service:<client>`,
    /// `operator:<command>`, or `chat_app:<client>`. A coach whose account was
    /// deleted since is `person:<id> (account deleted)`.
    pub readers: BTreeSet<String>,
    /// The chat tools that read or changed it.
    pub tools: BTreeSet<String>,
}

/// A time as the directory writes it. A date alone means the start of that day
/// for `from`, and its end for `to`.
pub fn window_time(text: &str, end: bool) -> Result<String, String> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Ok(time.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Millis, true));
    }
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| format!("{text} is not a date (2026-12-01) or a UTC time (2026-12-01T08:00:00Z)"))?;
    let time = if end { day.and_hms_milli_opt(23, 59, 59, 999) } else { day.and_hms_milli_opt(0, 0, 0, 0) };
    Ok(time.expect("a valid time").and_utc().to_rfc3339_opts(SecondsFormat::Millis, true))
}

/// The athletes whose data was read in the window, with the categories and who
/// read them. The access log counts reads by day, so a day that overlaps the
/// window counts whole: a breach notice must not leave anyone out.
pub async fn report_access(state: &AppState, from: &str, to: &str) -> Result<Vec<Reached>, String> {
    if from > to {
        return Err("--from must come before --to".to_string());
    }
    let mut reached: BTreeMap<String, Reached> = BTreeMap::new();
    let days = state.directory.access_log_days(&from[..10], &to[..10]).await.map_err(|error| error.to_string())?;
    // Whether each coach's account was deleted, asked once for each coach.
    let mut deleted: BTreeMap<String, bool> = BTreeMap::new();
    for (athlete, entry) in days {
        let reader = match entry.recipient_kind.as_str() {
            "person" => {
                let gone = match deleted.get(&entry.recipient_id) {
                    Some(gone) => *gone,
                    None => {
                        let gone = state
                            .directory
                            .account_deleted(&entry.recipient_id)
                            .await
                            .map_err(|error| error.to_string())?;
                        deleted.insert(entry.recipient_id.clone(), gone);
                        gone
                    }
                };
                let marked = if gone { " (account deleted)" } else { "" };
                format!("person:{}{marked}", entry.recipient_id)
            }
            kind => format!("{kind}:{}", entry.client_id),
        };
        let row = reached.entry(athlete.clone()).or_insert_with(|| Reached { athlete, ..Reached::default() });
        row.categories.insert(entry.category);
        row.readers.insert(reader);
    }
    let events = state.directory.audit_between(from, to).await.map_err(|error| error.to_string())?;
    // Operator commands that copied or rewrote a record, such as a backup.
    for event in events.iter().filter(|event| event.actor == "operator") {
        let Some(athlete) = event.athlete_id.clone() else { continue };
        let row = reached.entry(athlete.clone()).or_insert_with(|| Reached { athlete, ..Reached::default() });
        row.categories.extend(event.categories.iter().cloned());
        row.readers.insert(format!("operator:{}", event.action));
    }
    for event in events.into_iter().filter(|event| event.actor == "chat_app") {
        let Some(athlete) = event.athlete_id.clone().or(event.database_id.clone()) else { continue };
        let row = reached.entry(athlete.clone()).or_insert_with(|| Reached { athlete, ..Reached::default() });
        row.categories.extend(event.categories);
        row.readers.insert(format!("chat_app:{}", event.client_id.unwrap_or_default()));
        row.tools.extend(event.tool);
        if row.owner.is_empty() {
            row.owner = event.principal_id.unwrap_or_default();
        }
    }
    for row in reached.values_mut() {
        if let Ok(Some(athlete)) = state.directory.athlete(&row.athlete).await {
            row.owner = athlete.owner_principal_id;
        } else if row.owner.is_empty() {
            row.owner = "deleted".to_string();
        }
    }
    Ok(reached.into_values().collect())
}

/// The report as tab-separated lines, with a heading line.
pub fn render(reached: &[Reached]) -> String {
    let join = |set: &BTreeSet<String>| {
        if set.is_empty() {
            "-".to_string()
        } else {
            set.iter().cloned().collect::<Vec<_>>().join(",")
        }
    };
    let mut lines = vec!["athlete\towner\tcategories\tread_by\ttools".to_string()];
    for row in reached {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            row.athlete,
            row.owner,
            join(&row.categories),
            join(&row.readers),
            join(&row.tools)
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_covers_its_whole_day() {
        assert_eq!(window_time("2026-12-01", false).unwrap(), "2026-12-01T00:00:00.000Z");
        assert_eq!(window_time("2026-12-01", true).unwrap(), "2026-12-01T23:59:59.999Z");
        assert_eq!(window_time("2026-12-01T09:30:00+01:00", false).unwrap(), "2026-12-01T08:30:00.000Z");
        assert!(window_time("yesterday", false).is_err());
    }
}
