//! The athlete's own confirmation of a change that cannot be undone (spec
//! section 12.5, D378): `erase`, `migrate`, and `repair` with `from_revision`.
//!
//! The terminal asks the person to type the record ID or the database ID. The
//! connector asks the same in a form the chat app shows (MCP elicitation). On
//! MCP 2026-07-28 the tool returns an "input required" result, and the app calls
//! again with the answer; the request is sealed so it cannot be changed between
//! the two calls. On earlier versions the connector asks the app directly. An app
//! that shows no forms gets the terminal command instead.

use std::time::Duration;

use rmcp::model::{
    CallToolRequestParams, ElicitRequest, ElicitRequestParams, ElicitResult, ElicitationAction, ElicitationSchema,
    InputRequest, InputRequests, InputRequiredResult, ProtocolVersion, RequestStateCodec, SealOptions,
};
use rmcp::service::RequestContext;
use rmcp::RoleServer;
use sha2::{Digest, Sha256};

use crate::json::{Map, Value};

use super::catalog::{ToolSpec, Typed};

/// The key of the one form a confirmation asks for.
const KEY: &str = "confirm";

/// How long the athlete has to answer the form.
const WAIT: Duration = Duration::from_secs(600);

/// What the athlete answered.
pub enum Answer {
    /// The athlete typed this ID and accepted.
    Typed(String),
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
pub fn wording(tool: &ToolSpec, id: &str) -> (String, &'static str) {
    match tool.typed {
        Some(Typed::RecordId) => (
            format!("Type the record ID {id} to erase this record permanently. This cannot be undone."),
            "Record ID",
        ),
        Some(Typed::Migration) => (
            format!("Type the database ID {id} to update this record to the current layout. ath makes a checked backup first."),
            "Database ID",
        ),
        Some(Typed::RevisionAlign) => (
            format!("Type the database ID {id} to rebuild the copies of records from their saved versions. ath makes a checked backup first."),
            "Database ID",
        ),
        None => (String::new(), "ID"),
    }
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

/// Ask the athlete to type `expected`, or read their answer on a retry.
pub async fn ask(
    tool: &ToolSpec,
    request: &CallToolRequestParams,
    context: &RequestContext<RoleServer>,
    codec: &RequestStateCodec,
    expected: &str,
) -> Answer {
    if !shows_forms(context) {
        return Answer::NoForms;
    }
    let (message, label) = wording(tool, expected);
    let bound = binding(request, expected);
    if modern(context) {
        if let (Some(responses), Some(state)) = (&request.input_responses, &request.request_state) {
            if codec.open_json_with::<String>(state, &bound).ok().as_deref() != Some(expected) {
                return Answer::Tampered;
            }
            let Some(response) = responses.get(KEY) else { return Answer::Declined };
            return match serde_json::from_value::<ElicitResult>(response.clone()) {
                Ok(result) => read(result),
                Err(_) => Answer::Declined,
            };
        }
        let mut requests = InputRequests::new();
        requests.insert(KEY.into(), InputRequest::Elicitation(ElicitRequest::new(form(message, label))));
        let options = SealOptions::new().associated_data(&bound).ttl(WAIT);
        return match codec.seal_json_with(&expected.to_string(), &options) {
            Ok(state) => Answer::Ask(InputRequiredResult::new(Some(requests), Some(state))),
            Err(_) => Answer::NoForms,
        };
    }
    match context.peer.create_elicitation_with_timeout(form(message, label), Some(WAIT)).await {
        Ok(result) => read(result),
        Err(_) => Answer::Declined,
    }
}

fn read(result: ElicitResult) -> Answer {
    match result.action {
        ElicitationAction::Accept => {
            let typed = result
                .content
                .as_ref()
                .and_then(|content| content.get("id"))
                .and_then(Value::as_str)
                .map(|id| id.trim().to_string());
            match typed {
                Some(id) => Answer::Typed(id),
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
