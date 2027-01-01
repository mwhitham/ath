//! The athlete's own confirmation of a change that cannot be undone (spec
//! section 12.5, D378): `erase`, `migrate`, and `repair` with `from_revision`.
//!
//! The terminal asks the person to type the record ID or the database ID. The
//! connector asks the same in a form the chat app shows (MCP elicitation). On
//! MCP 2026-07-28 the tool returns an "input required" result, and the app calls
//! again with the answer; the request is sealed so it cannot be changed between
//! the two calls. On earlier versions the connector asks the app directly. An app
//! that shows no forms gets the terminal command instead.
//!
//! The form of `erase` says how many records and files go, and the form of
//! `repair` how many records it rebuilds. The answer holds for that list only
//! (D403). On MCP 2026-07-28 the list's code is sealed
//! beside the ID. The command gets the code with the ID and makes its own list
//! again, so a list that changed after the form changes nothing.

use std::time::Duration;

use rmcp::model::{
    CallToolRequestParams, ElicitRequest, ElicitRequestParams, ElicitResult, ElicitationAction, ElicitationSchema,
    InputRequest, InputRequests, InputRequiredResult, ProtocolVersion, RequestStateCodec, SealOptions,
};
use rmcp::service::RequestContext;
use rmcp::RoleServer;
use sha2::{Digest, Sha256};

use serde::{Deserialize, Serialize};

use crate::json::{Map, Value};
use crate::store::fingerprint;

use super::catalog::{ToolSpec, Typed};

/// The key of the one form a confirmation asks for.
const KEY: &str = "confirm";

/// How long the athlete has to answer the form.
const WAIT: Duration = Duration::from_secs(600);

/// What the form asks the athlete to confirm: the ID to type, and for `erase`
/// and `repair` the list of what goes, as the preview showed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub id: String,
    /// The code of the list (D403). `None` for
    /// `migrate`, which changes the whole record.
    pub list: Option<String>,
    /// How many records the list holds.
    pub records: u64,
    /// How many attached files the list holds.
    pub files: u64,
}

/// What the athlete answered.
pub enum Answer {
    /// The athlete typed this ID and accepted the form that showed this.
    Typed(String, Shown),
    /// The athlete declined or cancelled the form.
    Declined,
    /// The app cannot show forms.
    NoForms,
    /// The app must show the form and call again (MCP 2026-07-28).
    Ask(InputRequiredResult),
    /// The sealed request did not match this call.
    Tampered,
}

/// What the form says, and what the ID is called.
pub fn wording(tool: &ToolSpec, shown: &Shown) -> (String, &'static str) {
    let id = &shown.id;
    match tool.typed {
        Some(Typed::RecordId) if shown.records <= 1 => (
            format!(
                "Type the record ID {id} to erase this record permanently: {}. This cannot be undone.",
                counted(shown.records, shown.files)
            ),
            "Record ID",
        ),
        Some(Typed::RecordId) => (
            format!(
                "Type the record ID {id} to erase this record and every record that depends on it permanently: {}. This cannot be undone.",
                counted(shown.records, shown.files)
            ),
            "Record ID",
        ),
        Some(Typed::Migration) => (
            format!("Type the database ID {id} to update this record to the current layout. ath makes a checked backup first."),
            "Database ID",
        ),
        Some(Typed::RevisionAlign) => (
            format!(
                "Type the database ID {id} to rebuild {} from {} saved version{}. ath makes a checked backup first.",
                records(shown.records),
                if shown.records == 1 { "its" } else { "their" },
                if shown.records == 1 { "" } else { "s" }
            ),
            "Database ID",
        ),
        None => (String::new(), "ID"),
    }
}

/// "1 record", or "9 records".
fn records(count: u64) -> String {
    format!("{count} record{}", if count == 1 { "" } else { "s" })
}

/// "9 records and no files", or "3 records and 1 file": what an erasure
/// removes, as the form and `ath erase` say it.
pub fn counted(records_count: u64, files: u64) -> String {
    let files = match files {
        0 => "no files".to_string(),
        1 => "1 file".to_string(),
        count => format!("{count} files"),
    };
    format!("{} and {files}", records(records_count))
}

/// What the preview asks the athlete to confirm, or `None` when it names no
/// ID, or for `erase` and `repair` no list.
pub fn shown(tool: &ToolSpec, preview: &Value) -> Option<Shown> {
    let id = expected_id(tool, preview)?;
    match tool.typed? {
        Typed::RecordId => {
            let records: Vec<(&str, u64)> = preview
                .get("records")?
                .as_array()?
                .iter()
                .map(|record| Some((record.get("record_id")?.as_str()?, record.get("current_revision")?.as_u64()?)))
                .collect::<Option<_>>()?;
            let files: Vec<&str> = preview
                .get("attachments")?
                .as_array()?
                .iter()
                .map(|file| file.get("record_id").and_then(Value::as_str))
                .collect::<Option<_>>()?;
            Some(Shown {
                list: Some(fingerprint::erasure(records.iter().copied(), files.iter().copied())),
                records: records.len() as u64,
                files: files.len() as u64,
                id,
            })
        }
        Typed::RevisionAlign => {
            let records: Vec<&str> = preview
                .get("revision_align_record_ids")?
                .as_array()?
                .iter()
                .map(Value::as_str)
                .collect::<Option<_>>()?;
            Some(Shown {
                list: Some(fingerprint::revision_align(records.iter().copied())),
                records: records.len() as u64,
                files: 0,
                id,
            })
        }
        Typed::Migration => Some(Shown { id, list: None, records: 0, files: 0 }),
    }
}

/// The refusal when what the change covers is not the list the form showed.
pub fn changed(tool: &ToolSpec, before: &Shown, now: &Shown) -> String {
    let (what, then, after) = match tool.typed {
        Some(Typed::RevisionAlign) => ("records to rebuild", records(before.records), records(now.records)),
        _ => ("records and files to erase", counted(before.records, before.files), counted(now.records, now.files)),
    };
    format!(
        "The {what} changed after the athlete saw the form, so nothing was changed. The form named {then}, and there are now {after}. Call {} again so the athlete can confirm the new list.",
        tool.name()
    )
}

/// The ID the preview says the athlete must type.
pub fn expected_id(tool: &ToolSpec, preview: &Value) -> Option<String> {
    let key = match tool.typed? {
        Typed::RecordId => "root_record_id",
        Typed::Migration | Typed::RevisionAlign => "database_id",
    };
    preview.get(key).and_then(Value::as_str).map(str::to_string)
}

/// True when the preview shows the change would change nothing, so there is
/// nothing for the athlete to confirm: a record that needs no migration, or a
/// repair with no record to rebuild from its revision.
pub fn nothing_to_confirm(tool: &ToolSpec, preview: &Value) -> bool {
    match tool.typed {
        Some(Typed::Migration) => preview.get("migration_needed").and_then(Value::as_bool) == Some(false),
        Some(Typed::RevisionAlign) => preview.get("revision_align_candidates").and_then(Value::as_u64) == Some(0),
        _ => false,
    }
}

/// A fresh key for sealing requests, kept for this process only.
pub fn new_codec() -> RequestStateCodec {
    let mut key = uuid::Uuid::new_v4().as_bytes().to_vec();
    key.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    RequestStateCodec::try_new(key).expect("two random UUIDs make a 32-byte key")
}

/// The bytes a sealed request is bound to: the tool, its inputs, and the ID.
pub(super) fn binding(request: &CallToolRequestParams, expected: &str) -> Vec<u8> {
    let arguments = request.arguments.clone().map(Value::Object).unwrap_or(Value::Null);
    let mut digest = Sha256::new();
    digest.update(request.name.as_bytes());
    digest.update([0]);
    digest.update(crate::json::to_string(&arguments).as_bytes());
    digest.update([0]);
    digest.update(expected.as_bytes());
    digest.finalize().to_vec()
}

pub(super) fn modern(context: &RequestContext<RoleServer>) -> bool {
    context.protocol_version().is_some_and(|version| version.as_str() >= ProtocolVersion::V_2026_07_28.as_str())
}

fn shows_forms(context: &RequestContext<RoleServer>) -> bool {
    context
        .client_capabilities()
        .and_then(|capabilities| capabilities.elicitation)
        .is_some_and(|elicitation| elicitation.supports_form())
}

fn form(message: String, label: &'static str) -> ElicitRequestParams {
    let schema = ElicitationSchema::builder()
        .required_string_property("id", |property| property.title(label).description("Type it exactly as shown."))
        .build()
        .expect("a form with one text field is a valid schema");
    ElicitRequestParams::FormElicitationParams { meta: None, message, requested_schema: schema }
}

/// Ask the athlete to confirm what `now` names, or read their answer on a
/// retry. On a retry the answer holds for what the first call's form showed,
/// sealed with the request, which can differ from `now`.
pub async fn ask(
    tool: &ToolSpec,
    request: &CallToolRequestParams,
    context: &RequestContext<RoleServer>,
    codec: &RequestStateCodec,
    now: &Shown,
) -> Answer {
    if !shows_forms(context) {
        return Answer::NoForms;
    }
    let (message, label) = wording(tool, now);
    let bound = binding(request, &now.id);
    if modern(context) {
        if let (Some(responses), Some(state)) = (&request.input_responses, &request.request_state) {
            let Some(shown) = codec.open_json_with::<Shown>(state, &bound).ok().filter(|shown| shown.id == now.id)
            else {
                return Answer::Tampered;
            };
            let Some(response) = responses.get(KEY) else { return Answer::Declined };
            return match serde_json::from_value::<ElicitResult>(response.clone()) {
                Ok(result) => read(result, shown),
                Err(_) => Answer::Declined,
            };
        }
        let mut requests = InputRequests::new();
        requests.insert(KEY.into(), InputRequest::Elicitation(ElicitRequest::new(form(message, label))));
        let options = SealOptions::new().associated_data(&bound).ttl(WAIT);
        return match codec.seal_json_with(now, &options) {
            Ok(state) => Answer::Ask(InputRequiredResult::new(Some(requests), Some(state))),
            Err(_) => Answer::NoForms,
        };
    }
    match context.peer.create_elicitation_with_timeout(form(message, label), Some(WAIT)).await {
        Ok(result) => read(result, now.clone()),
        Err(_) => Answer::Declined,
    }
}

fn read(result: ElicitResult, shown: Shown) -> Answer {
    match result.action {
        ElicitationAction::Accept => {
            let typed = result
                .content
                .as_ref()
                .and_then(|content| content.get("id"))
                .and_then(Value::as_str)
                .map(|id| id.trim().to_string());
            match typed {
                Some(id) => Answer::Typed(id, shown),
                None => Answer::Declined,
            }
        }
        // Decline, cancel, and any answer a later protocol adds change nothing.
        _ => Answer::Declined,
    }
}

/// The terminal command for an app that shows no forms.
pub fn terminal_command(shown: &str) -> String {
    format!(
        "This change cannot be undone, so the athlete confirms it by typing an ID in a form, and this app cannot show forms. Nothing was changed. The athlete can run it in a terminal instead: {shown}"
    )
}

/// The inputs of the original call, for a retry.
pub fn arguments(request: &CallToolRequestParams) -> Map<String, Value> {
    request.arguments.clone().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::catalog::find;
    use super::*;

    #[test]
    fn the_form_reads_its_list_from_the_preview_and_names_the_counts() {
        let erase = find("erase").unwrap();
        let preview = json!({
            "root_record_id": "a",
            "records": [{ "record_id": "a", "current_revision": 2 }, { "record_id": "b", "current_revision": 1 }],
            "attachments": [{ "record_id": "b", "path": "/photos/b.png", "present": false }]
        });
        let two = shown(erase, &preview).unwrap();
        assert_eq!((two.id.as_str(), two.records, two.files), ("a", 2, 1));
        assert_eq!(two.list, Some(fingerprint::erasure([("a", 2), ("b", 1)], ["b"])));
        let (message, _) = wording(erase, &two);
        assert!(message.contains("every record that depends on it permanently: 2 records and 1 file."), "{message}");
        // A preview that does not list what goes names nothing to confirm.
        assert!(shown(erase, &json!({ "root_record_id": "a" })).is_none());

        let repair = find("repair").unwrap();
        let one = shown(repair, &json!({ "database_id": "d", "revision_align_record_ids": ["a"] })).unwrap();
        assert!(
            wording(repair, &one).0.contains("rebuild 1 record from its saved version."),
            "{:?}",
            wording(repair, &one)
        );
        let more = Shown { records: 2, list: Some("another list".into()), ..one.clone() };
        let said = changed(repair, &one, &more);
        assert!(said.contains("The form named 1 record, and there are now 2 records."), "{said}");
        assert!(said.ends_with("Call repair again so the athlete can confirm the new list."), "{said}");
        let migrate = find("migrate").unwrap();
        assert_eq!(shown(migrate, &json!({ "database_id": "d" })).unwrap().list, None);
    }
}
