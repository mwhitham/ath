//! A standard reference to a record, and what a lookup finds (D311).
//!
//! A reference from outside a record has three pieces: the database ID, the
//! record ID, and the revision. Its text form is
//! `athleticstandard:<database_id>/<record_id>@<revision>`. Inside a record a
//! reference stays `{record_id, revision}`. Nothing enforces a link across
//! databases, so a lookup says plainly what it found:
//!
//! - `available`: the revision is the record's current one.
//! - `changed_since`: a later revision exists; the referenced one is kept.
//! - `deleted`: the record was deleted; its revisions are kept.
//! - `erased`: the record was erased; only a value-free marker is left.
//! - `not_found`: no such record, or no such revision of it.
//! - `wrong_database`: the reference names another database.

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use crate::error::{Error, Result};

/// The text form's prefix.
pub const PREFIX: &str = "athleticstandard:";

/// A reference to one revision of one record in one database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StandardReference {
    pub database_id: String,
    pub record_id: String,
    pub revision: u64,
}

fn is_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase(),
        })
}

impl StandardReference {
    /// Read the text form. Anything else is refused with the form it needs.
    pub fn parse(text: &str) -> Result<StandardReference> {
        let refuse = || {
            Error::refused(format!(
                "a reference is written {PREFIX}<database_id>/<record_id>@<revision>; could not read {text}"
            ))
        };
        let rest = text.trim().strip_prefix(PREFIX).ok_or_else(refuse)?;
        let (database_id, rest) = rest.split_once('/').ok_or_else(refuse)?;
        let (record_id, revision) = rest.split_once('@').ok_or_else(refuse)?;
        let revision: u64 = revision.parse().ok().filter(|revision| *revision > 0).ok_or_else(refuse)?;
        if !is_id(database_id) || !is_id(record_id) {
            return Err(refuse());
        }
        Ok(StandardReference { database_id: database_id.into(), record_id: record_id.into(), revision })
    }

    pub fn text(&self) -> String {
        format!("{PREFIX}{}/{}@{}", self.database_id, self.record_id, self.revision)
    }
}

/// What a lookup found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Available,
    ChangedSince,
    Deleted,
    Erased,
    NotFound,
    WrongDatabase,
}

/// A lookup's answer and what it can say about the record.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lookup {
    pub reference: String,
    pub answer: Answer,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_revision: Option<u64>,
    /// When the referenced revision became known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision_known_at: Option<String>,
    /// For `changed_since`: when the current revision became known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erased_at: Option<String>,
    /// This database's ID, for `wrong_database`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub this_database_id: Option<String>,
}

impl super::Store {
    /// Look a reference up in this database.
    pub fn lookup(&self, reference: &StandardReference) -> Result<Lookup> {
        let connection = self.connection();
        let mut out = Lookup {
            reference: reference.text(),
            answer: Answer::NotFound,
            record_type: None,
            current_revision: None,
            revision_known_at: None,
            changed_at: None,
            deleted_at: None,
            erased_at: None,
            this_database_id: None,
        };
        if reference.database_id != self.metadata().database_id {
            out.answer = Answer::WrongDatabase;
            out.this_database_id = Some(self.metadata().database_id.clone());
            return Ok(out);
        }
        let erased: Option<String> = connection
            .query_row(
                "SELECT erased_at FROM record_erasure_markers WHERE record_id = ?1",
                [&reference.record_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(erased_at) = erased {
            out.answer = Answer::Erased;
            out.erased_at = Some(erased_at);
            return Ok(out);
        }
        let record: Option<(String, i64, i64)> = connection
            .query_row(
                "SELECT record_type, current_revision, is_deleted FROM records WHERE record_id = ?1",
                [&reference.record_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((record_type, current, deleted)) = record else { return Ok(out) };
        let known = |revision: u64| -> Result<Option<String>> {
            Ok(connection
                .query_row(
                    "SELECT became_known_at FROM record_revisions WHERE record_id = ?1 AND revision = ?2",
                    params![reference.record_id, revision as i64],
                    |row| row.get(0),
                )
                .optional()?)
        };
        let Some(known_at) = known(reference.revision)? else { return Ok(out) };
        out.record_type = Some(record_type);
        out.current_revision = Some(current as u64);
        out.revision_known_at = Some(known_at);
        if deleted != 0 {
            out.answer = Answer::Deleted;
            out.deleted_at = connection
                .query_row(
                    "SELECT deleted_at FROM record_deletions WHERE record_id = ?1",
                    [&reference.record_id],
                    |row| row.get(0),
                )
                .optional()?;
        } else if (current as u64) > reference.revision {
            out.answer = Answer::ChangedSince;
            out.changed_at = known(current as u64)?;
        } else {
            out.answer = Answer::Available;
        }
        Ok(out)
    }

    /// The reference to a record in this database, at a revision or its current one.
    pub fn reference_to(&self, record_id: &str, revision: Option<u64>) -> Result<StandardReference> {
        let current: Option<i64> = self
            .connection()
            .query_row("SELECT current_revision FROM records WHERE record_id = ?1", [record_id], |row| row.get(0))
            .optional()?;
        let current = current.ok_or_else(|| Error::not_found(format!("record not found: {record_id}")))?;
        Ok(StandardReference {
            database_id: self.metadata().database_id.clone(),
            record_id: record_id.to_string(),
            revision: revision.unwrap_or(current as u64),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_form_reads_back() {
        let text = "athleticstandard:01890f3e-e7d3-7cc0-88c8-000000000001/01890f3e-e7d3-7cc0-88c8-000000000002@3";
        let reference = StandardReference::parse(text).unwrap();
        assert_eq!(reference.revision, 3);
        assert_eq!(reference.text(), text);
        for bad in [
            "01890f3e-e7d3-7cc0-88c8-000000000002@3",
            "athleticstandard:01890f3e-e7d3-7cc0-88c8-000000000001/01890f3e-e7d3-7cc0-88c8-000000000002",
            "athleticstandard:01890f3e-e7d3-7cc0-88c8-000000000001/01890f3e-e7d3-7cc0-88c8-000000000002@0",
            "athleticstandard:db/01890f3e-e7d3-7cc0-88c8-000000000002@1",
        ] {
            assert!(StandardReference::parse(bad).is_err(), "{bad}");
        }
    }
}
