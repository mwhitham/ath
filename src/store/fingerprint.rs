//! The fingerprint of the list a change that cannot be undone covers: the
//! records `ath erase` removes, with their revisions and attached files, or the
//! records `ath repair --from-revision` rebuilds (D403).
//!
//! The MCP connector shows the athlete a form that names the list, and passes
//! its fingerprint to the command. The command makes the list again and changes
//! nothing when the two differ. The connector reads the list from the preview
//! the command prints as JSON, and the command from its own preview, so both
//! make the same entries here.
//!
//! The database revision is left out. A change elsewhere in the record, such as
//! a wearable sync, then leaves the athlete's answer in force.

use sha2::{Digest, Sha256};

/// The fingerprint of an erasure: each record with its current revision, and
/// the attachment record of each file.
pub fn erasure<'a>(
    records: impl IntoIterator<Item = (&'a str, u64)>,
    files: impl IntoIterator<Item = &'a str>,
) -> String {
    let mut entries: Vec<String> =
        records.into_iter().map(|(record_id, revision)| format!("record {record_id} {revision}")).collect();
    entries.extend(files.into_iter().map(|record_id| format!("file {record_id}")));
    of(entries)
}

/// The fingerprint of a repair from the saved versions: each record it
/// rebuilds.
pub fn revision_align<'a>(records: impl IntoIterator<Item = &'a str>) -> String {
    of(records.into_iter().map(|record_id| format!("record {record_id}")).collect())
}

/// SHA-256 of the entries in sorted order, one per line, in hexadecimal.
fn of(mut entries: Vec<String>) -> String {
    entries.sort();
    let mut digest = Sha256::new();
    for entry in &entries {
        digest.update(entry.as_bytes());
        digest.update(b"\n");
    }
    digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_does_not_matter_and_every_part_does() {
        let one = erasure([("a", 1), ("b", 2)], ["b"]);
        assert_eq!(one, erasure([("b", 2), ("a", 1)], ["b"]), "the same list in another order");
        assert_ne!(one, erasure([("a", 1), ("b", 3)], ["b"]), "a new revision");
        assert_ne!(one, erasure([("a", 1), ("b", 2), ("c", 1)], ["b"]), "one more record");
        assert_ne!(one, erasure([("a", 1), ("b", 2)], [] as [&str; 0]), "one file fewer");
        assert_eq!(one.len(), 64);
        assert_ne!(revision_align(["a"]), revision_align(["a", "b"]));
        assert_eq!(revision_align(["b", "a"]), revision_align(["a", "b"]));
    }
}
