//! The sync table as a page and as command output (D353).
//!
//! `docs/sync.md` and `ath connect list` both come from
//! [`crate::providers::SYNC_TABLE`], so they cannot disagree.

use serde_json::{json, Value};

use crate::providers::{ProviderId, SyncRow, Syncs, CALLBACK_PATH, CALLBACK_PORT, FIRST_PULL_DAYS, LOOK_BACK_DAYS};

fn syncs_text(syncs: Syncs) -> &'static str {
    match syncs {
        Syncs::Yes => "Yes",
        Syncs::FileImport => "No: file import",
        Syncs::No => "No",
    }
}

/// The last column: who decided, then why.
fn why_text(row: &SyncRow) -> String {
    match (row.decided_by, row.reason) {
        (Some(decided), Some(reason)) => format!("{}. {reason}", decided.as_str()),
        (Some(decided), None) => decided.as_str().to_string(),
        _ => "—".to_string(),
    }
}

/// `docs/sync.md`.
pub fn page() -> String {
    let mut out = String::new();
    out.push_str("# Which providers sync\n\n");
    out.push_str(
        "This page is generated from the provider table in `connect/src/providers.rs`.\n\
         Run `ATH_WRITE_GENERATED=1 cargo test --test generated` to write it again.\n\
         `ath connect list` prints the same table.\n\n",
    );
    out.push_str(
        "A provider that syncs is read with your own credentials: your own developer app,\n\
         or for Garmin your own Personal API key (D352). No shared app is used.\n\
         `ath connect <provider>` saves them in the computer's password store and signs in.\n\
         `ath pull <provider>` reads new data, and `ath sync on <provider>` reads it on a\n\
         schedule after you confirm (D356). A provider that does not sync still imports\n\
         its files where it has them, and the last column says why it does not sync and\n\
         who decided (D353).\n\n",
    );
    out.push_str("| Provider | Syncs automatically | How | What you need | If not, why, and who decided |\n");
    out.push_str("|---|---|---|---|---|\n");
    for row in crate::providers::SYNC_TABLE {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            row.provider,
            syncs_text(row.syncs),
            row.how,
            row.need,
            why_text(row)
        ));
    }
    out.push_str("\n## What each connection reads\n\n");
    out.push_str(&format!(
        "The first pull reads {FIRST_PULL_DAYS} days, or fewer where the provider keeps less. Each later\n\
         pull starts {LOOK_BACK_DAYS} days before the newest record stored from that provider and kind of\n\
         data, so late nights and re-scored sleep arrive. A record read twice is matched,\n\
         not stored twice. Where a provider allows a local address, the browser comes back to\n\
         `http://127.0.0.1:{CALLBACK_PORT}{CALLBACK_PATH}`; register that address with your app.\n"
    ));
    for id in ProviderId::ALL {
        let connection = id.connection();
        out.push_str(&format!("\n### {}\n\n", connection.label));
        for kind in connection.data {
            let line = match kind.history_days {
                Some(1) => format!("- {}: the values in effect now", kind.description),
                Some(days) => {
                    format!("- {}: {}-day windows, {days} days back at most", kind.description, kind.window_days)
                }
                None => format!("- {}: {}-day windows", kind.description, kind.window_days),
            };
            out.push_str(&line);
            out.push_str(".\n");
        }
        out.push_str(&format!(
            "- Paced to {} requests every {} seconds.\n",
            connection.rate.requests, connection.rate.per_seconds
        ));
        for note in connection.notes {
            out.push_str(&format!("- {note}\n"));
        }
    }
    out
}

/// The text `ath connect list` prints.
pub fn text() -> String {
    let mut lines = Vec::new();
    for row in crate::providers::SYNC_TABLE {
        let syncs = match row.syncs {
            Syncs::Yes => "syncs",
            Syncs::FileImport => "file import",
            Syncs::No => "no",
        };
        lines.push(format!("{:<21} {:<12} {}", row.provider, syncs, row.how.replace('`', "")));
        if row.need != "—" {
            lines.push(format!("{:<34} needs: {}", "", row.need));
        }
        if let (Some(decided), Some(reason)) = (row.decided_by, row.reason) {
            lines.push(format!("{:<34} why not: {} ({})", "", reason, decided.as_str().to_lowercase()));
        }
        if let Some(id) = row.connection {
            lines.push(format!("{:<34} connect: ath connect {id}", ""));
        }
    }
    lines.join("\n")
}

/// The rows as JSON, for `ath connect list --json`.
pub fn rows_json() -> Value {
    Value::Array(
        crate::providers::SYNC_TABLE
            .iter()
            .map(|row| {
                json!({
                    "provider": row.provider,
                    "syncs_automatically": row.syncs == Syncs::Yes,
                    "file_import": row.syncs == Syncs::FileImport,
                    "how": row.how.replace('`', ""),
                    "what_you_need": row.need,
                    "who_decided": row.decided_by.map(|decided| decided.as_str()),
                    "why": row.reason,
                    "connect": row.connection.map(|id| id.as_str()),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_has_every_row_in_order() {
        let page = page();
        let mut at = 0;
        for row in crate::providers::SYNC_TABLE {
            let found = page[at..].find(&format!("| {} |", row.provider)).expect(row.provider);
            at += found;
        }
        assert!(page.contains("| Strava | No: file import |"));
        assert!(page.contains("The provider's terms. Its API agreement from 1 June 2026"));
        assert!(page.contains("The provider has no cloud API"));
        assert!(page.contains("The provider shut its API"));
    }

    #[test]
    fn the_text_names_each_connect_command() {
        let text = text();
        for id in ProviderId::ALL {
            assert!(text.contains(&format!("ath connect {id}")), "{id}");
        }
        assert_eq!(rows_json().as_array().unwrap().len(), crate::providers::SYNC_TABLE.len());
    }
}
