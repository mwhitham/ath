//! What every MCP connector does with a tool call, wherever the record is: the
//! tool list, the access check, the preview, the typed confirmation, and the
//! result (spec sections 12 and 13).
//!
//! A [`Backend`] runs the call where the record lives. `ath mcp serve` runs it in
//! this process (`local`). `ath-host` runs it on a linked computer or on its own
//! copy (spec section 15). Each backend gets the same [`ToolCall`] and returns the
//! same [`Executed`], so every connector answers the same way.

use std::future::Future;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, MetaObject, RequestStateCodec, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer};
use serde::{Deserialize, Serialize};

use crate::cli::runtime::AskPerson;
use crate::json::{Map, Value};

use super::access;
use super::catalog::{self, Kind, ToolSpec, Typed, TOOLS};
use super::confirm::{self, Answer};
use super::run::{Mode, Ran};
use super::settings::Access;

/// What the connector tells an AI app about itself.
pub const INSTRUCTIONS: &str = "Athletic Standard keeps one athlete's training and recovery record. \
Every ath command is a tool here, and each returns the command's real result. \
To save a change, call preview first with the tool's name and inputs, show the athlete what will be saved, then call the tool itself. \
A record is health data: share only what the athlete asks for.";

/// The name of the read-only preview tool (spec section 12.4).
pub const PREVIEW: &str = "preview";

/// A file the athlete sent in a hosted chat, which the host downloaded and passes
/// to the computer (spec section 12.7). See [`super::files`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallFile {
    /// The file's name as the chat app gave it, such as `whiteboard.jpg`.
    pub name: String,
    /// The file's bytes, in standard base64.
    pub data: String,
}

/// One tool call, as a backend runs it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// The tool's name, such as `log`.
    pub tool: String,
    pub inputs: Map<String, Value>,
    pub mode: Mode,
    /// The ID the athlete typed to confirm a change that cannot be undone.
    pub confirmation: Option<String>,
    /// For `erase`, and `repair` from the saved versions: the code of the list
    /// the form named, which the athlete confirmed with that ID. The command
    /// changes nothing when its own list differs, and a confirmation without
    /// this code is refused (D403). Older calls leave
    /// it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_list: Option<String>,
    /// The AI app, recorded as the agent of what it saves.
    pub agent: Option<String>,
    /// The app's version, when it is a version number.
    pub agent_version: Option<String>,
    /// Files the athlete sent in a hosted chat, for `log` and `correct`. Only a
    /// hosted connector fills it, from the `photos` input.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<CallFile>,
}

impl ToolCall {
    /// The tool in the catalog.
    pub fn spec(&self) -> Result<&'static ToolSpec, String> {
        catalog::find(&self.tool).ok_or_else(|| format!("there is no tool named {}", self.tool))
    }
}

/// What one call produced: what the command printed and reported, and the
/// result as the app may see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Executed {
    pub ran: Ran,
    pub value: Option<Value>,
}

/// Where a connector's calls run.
pub trait Backend: Send + Sync + 'static {
    /// The record's path on this computer, for a command the athlete runs in a
    /// terminal. `None` where the record is not on this computer.
    fn record_shown(&self) -> Option<String> {
        None
    }

    /// Run one call with this access. An error is a refusal the app reads.
    fn execute(&self, call: ToolCall, access: Access) -> impl Future<Output = Result<Executed, String>> + Send;

    /// The first result of a change that needs a typed ID, when this call
    /// repeats one this backend already made, such as an erase on a host's copy
    /// whose reply was lost (D389). The athlete confirmed it then, and nothing
    /// changes now, so no form is shown. `None` when the call repeats nothing.
    fn repeated(&self, call: &ToolCall) -> impl Future<Output = Result<Option<Executed>, String>> + Send {
        let _ = call;
        std::future::ready(Ok(None))
    }

    /// The refusal for a tool that never runs where this backend's record is,
    /// with any access, such as `pull` on a copy on a host. It comes before
    /// the access refusal, so an app is never sent to ask for more access for
    /// a tool that no access can use here (D428). `None` when the
    /// tool runs here.
    fn refused_here(&self, tool: &ToolSpec) -> Option<String> {
        let _ = tool;
        None
    }

    /// The refusal for an app that cannot show the form a change needs, when
    /// no terminal reaches the record, as for a copy on a host
    /// (D427). `None` gives the terminal command.
    fn without_forms(&self, tool: &ToolSpec) -> Option<String> {
        let _ = tool;
        None
    }

    /// Run a call that needs the athlete, such as a secret or a sign-in, with
    /// pages to ask on (spec section 12.6). Only a backend on the athlete's own
    /// computer can: a hosted connector never handles one (D384).
    fn execute_person(
        &self,
        call: ToolCall,
        access: Access,
        person: Arc<dyn AskPerson>,
    ) -> impl Future<Output = Result<Executed, String>> + Send {
        let _ = (call, access, person);
        std::future::ready(Err(
            "a secret or a sign-in is handled only by the connector on the athlete's computer".to_string()
        ))
    }
}

/// The connector's handling of calls, for one AI app with one access.
pub struct Handler<B: Backend> {
    pub backend: Arc<B>,
    pub access: Access,
    /// The app's name from the install, or `None` when it named none.
    pub app: Option<String>,
    /// Calls reach the record through a hosted connector (D384).
    pub hosted: bool,
    /// Seals a confirmation form's request between the two calls.
    pub codec: Arc<RequestStateCodec>,
}

impl<B: Backend> Handler<B> {
    /// The tools this app sees.
    pub fn tools(&self) -> Vec<Tool> {
        tool_list(self.hosted, &self.access)
    }

    /// Answer one `tools/call`.
    pub async fn call(
        &self,
        request: &CallToolRequestParams,
        context: &RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let inputs = request.arguments.clone().unwrap_or_default();
        let (tool, inputs, mode) = if request.name == PREVIEW {
            let name = inputs.get("tool").and_then(Value::as_str).unwrap_or_default();
            let tool = catalog::find(name).filter(|tool| tool.kind == Kind::Save).ok_or_else(|| {
                ErrorData::invalid_params(format!("preview needs the name of a saving tool, not {name:?}"), None)
            })?;
            let mut given = object(inputs.get("inputs").cloned().unwrap_or(Value::Object(Map::new())));
            if given.contains_key(super::files::PHOTOS) {
                return Err(ErrorData::invalid_params(
                    "give preview's photos beside tool and inputs, not inside inputs".to_string(),
                    None,
                ));
            }
            // A hosted connector downloads the photos for the tool it previews,
            // so the preview shows the attachments the save adds.
            if let Some(photos) = inputs.get(super::files::PHOTOS).filter(|_| self.hosted) {
                given.insert(super::files::PHOTOS.into(), photos.clone());
            }
            (tool, given, Mode::Preview)
        } else {
            let tool = catalog::find(&request.name)
                .ok_or_else(|| ErrorData::invalid_params(format!("there is no tool named {}", request.name), None))?;
            let mode = if tool.kind == Kind::Save { Mode::Save } else { Mode::Run };
            (tool, inputs, mode)
        };
        // What no access can use where the record is gets its own refusal
        // first: a secret or a sign-in through a hosted connector, and a tool
        // that does not run on the record's home (D428).
        if self.hosted && tool.person.is_some() {
            return Ok(refusal(format!(
                "{} needs a secret or a sign-in on the athlete's computer, which a hosted connector never handles. The athlete can run `ath {}` on the computer instead.",
                tool.name(),
                tool.path.join(" ")
            )));
        }
        if let Some(refused) = self.backend.refused_here(tool) {
            return Ok(refusal(refused));
        }
        let listed = if mode == Mode::Preview { access::allows_preview(&self.access) } else { true };
        if !listed || !access::allows(&self.access, tool) {
            let refused = access::not_allowed(&tool.name(), self.app.as_deref(), self.hosted);
            // An owner's tool, such as `erase`, says which access has it (D343,
            // D427). Read only lists the owner's tools that only
            // read, such as `check`.
            if tool.owner && self.access != Access::Full {
                let levels = if tool.kind == Kind::Read { "full access or read-only access" } else { "full access" };
                return Ok(refusal(format!(
                    "{} is for the record's owner, so only an app with {levels} can use it. {refused}",
                    tool.name()
                )));
            }
            return Ok(refusal(refused));
        }
        let client = context.client_info();
        let agent = self.app.clone().or_else(|| client.as_ref().map(|client| client.name.clone()));
        // Only a version the record can hold: one that fails the model's own
        // check would make the revision unreadable later.
        let agent_version = client.map(|client| client.version).filter(|version| crate::model::is_semver(version));
        let mut call = ToolCall {
            tool: tool.name(),
            inputs,
            mode,
            confirmation: None,
            confirmed_list: None,
            agent,
            agent_version,
            files: Vec::new(),
        };
        if tool.person.is_some() && mode == Mode::Run {
            return Ok(super::person::call(self, tool, call, request, context).await);
        }
        if mode == Mode::Save && needs_typed(tool, &call.inputs) {
            match self.backend.repeated(&call).await {
                Ok(Some(executed)) => return Ok(result(mode, &executed).into()),
                Ok(None) => {}
                Err(message) => return Ok(refusal(message)),
            }
            let preview = match self.preview(&call).await {
                Ok(executed) => executed,
                Err(response) => return Ok(*response),
            };
            if preview.value.as_ref().is_some_and(|value| confirm::nothing_to_confirm(tool, value)) {
                // Nothing would change, so the command says so without an ID.
                return Ok(match self.backend.execute(call, self.access.clone()).await {
                    Ok(executed) => result(mode, &executed),
                    Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
                }
                .into());
            }
            let Some(now) = preview.value.as_ref().and_then(|value| confirm::shown(tool, value)) else {
                return Ok(refusal("The preview named no ID to confirm, so nothing was changed."));
            };
            let shown =
                match confirm::ask(tool, request, context, &self.codec, &now).await {
                    Answer::Typed(id, shown) if id == shown.id => shown,
                    Answer::Typed(..) => {
                        return Ok(said("The ID the athlete typed did not match, so nothing was changed."))
                    }
                    Answer::Declined => return Ok(said("The athlete did not confirm, so nothing was changed.")),
                    Answer::NoForms => {
                        if let Some(refused) = self.backend.without_forms(tool) {
                            return Ok(refusal(refused));
                        }
                        let record = self.backend.record_shown();
                        return Ok(refusal(no_forms(tool, &call.inputs, record.as_deref(), self.hosted)));
                    }
                    Answer::Tampered => return Ok(refusal(
                        "The confirmation does not match this request, so nothing was changed. Call the tool again.",
                    )),
                    Answer::Ask(input_required) => return Ok(CallToolResponse::InputRequired(input_required)),
                };
            // The answer holds for the list the form showed. On MCP 2026-07-28
            // this second call made its own preview, `now`. On earlier versions
            // the form was open while this call waited, so the list is made
            // again (D403).
            let now = if confirm::modern(context) || shown.list.is_none() {
                now
            } else {
                let again = match self.preview(&call).await {
                    Ok(executed) => executed,
                    Err(response) => return Ok(*response),
                };
                let Some(again) = again.value.as_ref().and_then(|value| confirm::shown(tool, value)) else {
                    return Ok(refusal("The preview named no ID to confirm, so nothing was changed."));
                };
                again
            };
            if now.list != shown.list {
                return Ok(refusal(confirm::changed(tool, &shown, &now)));
            }
            // The command gets the list's code with the ID, and makes its own
            // list again in the step that changes the record. So a list that
            // changed after this check changes nothing either.
            call.confirmed_list = shown.list;
            call.confirmation = Some(shown.id);
        }
        Ok(match self.backend.execute(call, self.access.clone()).await {
            Ok(executed) => result(mode, &executed),
            Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
        }
        .into())
    }
}

impl<B: Backend> Handler<B> {
    /// The preview of a save, or the response that ends the call when it
    /// cannot be made.
    async fn preview(&self, call: &ToolCall) -> Result<Executed, Box<CallToolResponse>> {
        let preview = ToolCall { mode: Mode::Preview, ..call.clone() };
        match self.backend.execute(preview, self.access.clone()).await {
            Ok(executed) if executed.ran.status == 0 => Ok(executed),
            Ok(executed) => Err(Box::new(result(Mode::Preview, &executed).into())),
            Err(message) => Err(Box::new(refusal(message))),
        }
    }
}

fn refusal(message: impl Into<String>) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(message.into())]).into()
}

fn said(message: &str) -> CallToolResponse {
    CallToolResult::success(vec![ContentBlock::text(message)]).into()
}

/// The refusal for an app that cannot show the form a change that cannot be
/// undone needs: the command the athlete can run in a terminal instead (spec
/// section 12.5, D418). The athlete may run it in another folder, so it names
/// the record the chat was about when `record` gives its path on this
/// computer. A hosted connector does not know that path (D384), so its command
/// names no file, and the refusal says where to run it. Without `--file`, ath
/// finds only `athlete.ath.sqlite` in the folder, so the refusal also says
/// when to add `--file` (D425).
fn no_forms(tool: &'static ToolSpec, inputs: &Map<String, Value>, record: Option<&str>, hosted: bool) -> String {
    match super::run::terminal(tool, inputs, record.map(std::path::Path::new), hosted) {
        Ok(command) if record.is_none() => format!(
            "{}\nThe command names no file, because this connector does not know where the record is on the athlete's computer. Run it in the folder that holds the record. If the record's file is not named athlete.ath.sqlite, add --file with its path.",
            confirm::terminal_command(&command)
        ),
        Ok(command) => confirm::terminal_command(&command),
        Err(message) => message,
    }
}

/// True when this call needs the athlete to type an ID (spec section 12.5).
fn needs_typed(tool: &ToolSpec, inputs: &Map<String, Value>) -> bool {
    match tool.typed {
        Some(Typed::RevisionAlign) => inputs.get("from_revision").and_then(Value::as_bool).unwrap_or(false),
        Some(_) => true,
        None => false,
    }
}

/// The tools an AI app with this access sees, in a fixed order: the commands,
/// then `preview`.
pub fn tool_list(hosted: bool, access: &Access) -> Vec<Tool> {
    let mut tools: Vec<Tool> =
        TOOLS.iter().filter(|tool| access::allows(access, tool)).map(|tool| definition(tool, hosted)).collect();
    if access::allows_preview(access) {
        tools.push(preview_definition(access, hosted));
    }
    tools
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn definition(tool: &ToolSpec, hosted: bool) -> Tool {
    let annotations = ToolAnnotations::with_title(tool.title)
        .read_only(tool.read_only())
        .destructive(tool.destructive)
        .idempotent(tool.read_only())
        .open_world(tool.open_world);
    let mut definition =
        Tool::new(tool.name(), catalog::description(tool), Arc::new(object(catalog::input_schema(tool, hosted))))
            .with_title(tool.title)
            .with_annotations(annotations);
    let mut meta = MetaObject::new();
    if tool.large {
        meta.insert("anthropic/maxResultSizeChars".into(), Value::from(500_000));
    }
    // ChatGPT passes the athlete's uploaded files to the inputs listed here.
    if hosted && super::files::attaches(tool) {
        meta.insert("openai/fileParams".into(), Value::from(vec![super::files::PHOTOS]));
    }
    // An app that shows views draws this one beside the result (spec section
    // 12.9). The result itself stays whole, for every other app.
    if let Some(view) = tool.view {
        super::views::point(&mut meta, view);
    }
    if !meta.is_empty() {
        definition = definition.with_meta(meta);
    }
    definition
}

fn preview_definition(access: &Access, hosted: bool) -> Tool {
    let saving: Vec<Value> = TOOLS
        .iter()
        .filter(|tool| tool.kind == Kind::Save && access::allows(access, tool))
        .map(|tool| Value::String(tool.name()))
        .collect();
    let mut schema = serde_json::json!({
        "type": "object",
        "properties": {
            "tool": { "type": "string", "enum": saving, "description": "the saving tool to preview, such as log" },
            "inputs": { "type": "object", "description": "the same inputs you would give that tool" }
        },
        "required": ["tool"],
        "additionalProperties": false
    });
    // ChatGPT passes uploaded files only to a top-level input it is told of, so
    // a hosted preview of log or correct takes the photos beside the inputs.
    if hosted {
        schema["properties"][super::files::PHOTOS] = super::files::photos_schema();
    }
    let definition = Tool::new(
        PREVIEW,
        "Show exactly what a saving tool would save, and save nothing. Call it before every save, and show the athlete the result. It also lists any follow-up questions ath log asks, which you answer with that tool's answer input.",
        Arc::new(object(schema)),
    )
    .with_title("Preview a change")
    .with_annotations(
        ToolAnnotations::with_title("Preview a change").read_only(true).destructive(false).idempotent(true).open_world(false),
    );
    if !hosted {
        return definition;
    }
    let mut meta = MetaObject::new();
    meta.insert("openai/fileParams".into(), Value::from(vec![super::files::PHOTOS]));
    definition.with_meta(meta)
}

/// The tool result for what the command printed and reported: one summary line
/// and the result as JSON text, and the same result as structured content.
pub fn result(mode: Mode, executed: &Executed) -> CallToolResult {
    let ran = &executed.ran;
    let value = executed.value.clone();
    let failed = ran.status != 0;
    let message = ran.stderr.lines().filter(|line| !line.trim().is_empty()).collect::<Vec<_>>().join("\n");
    let summary = match (failed, mode) {
        (true, _) => format!("{} stopped: {}", ran.shown, if message.is_empty() { "it failed" } else { &message }),
        (false, Mode::Preview) => format!("Preview of {}. Nothing was saved.", ran.shown),
        (false, Mode::Save) => {
            let printed = if value.is_none() { leading_object(&ran.stdout) } else { None };
            save_summary(&ran.shown, value.as_ref().or(printed.as_ref()))
        }
        (false, Mode::Run) => format!("Ran {}.", ran.shown),
    };
    let mut content = vec![ContentBlock::text(summary)];
    let structured = match value {
        Some(Value::Object(map)) => Some(Value::Object(map)),
        Some(other) => {
            let mut wrapped = Map::new();
            wrapped.insert("result".into(), other);
            Some(Value::Object(wrapped))
        }
        None if !ran.stdout.trim().is_empty() && !failed => {
            let mut wrapped = Map::new();
            wrapped.insert("output".into(), Value::String(ran.stdout.trim_end().to_string()));
            Some(Value::Object(wrapped))
        }
        None => None,
    };
    if let Some(structured) = &structured {
        content.push(ContentBlock::text(crate::json::to_pretty(structured)));
    }
    let mut result = if failed { CallToolResult::error(content) } else { CallToolResult::success(content) };
    result.structured_content = structured;
    result
}

/// The JSON object at the start of what a command printed, when a sentence
/// follows it. `ath migrate` on a record that is current, and `ath repair`
/// with nothing to repair, print their preview and then a sentence, and report
/// nothing. The preview says `write_confirmed: false`.
fn leading_object(stdout: &str) -> Option<Value> {
    let first = serde_json::Deserializer::from_str(stdout.trim_start()).into_iter::<Value>().next()?;
    first.ok().filter(Value::is_object)
}

/// The summary of a save that ran to the end, from what its result says it
/// did. The result is what the command reported, or else the JSON it printed
/// first. A result that says it wrote nothing, with `write_confirmed` or
/// `sync_on` false, or that it was `already_on`, never says "Done" (D406). A
/// save that writes reports what it wrote, so its own preview never decides the
/// line.
fn save_summary(shown: &str, value: Option<&Value>) -> String {
    let says = |name: &str| value.and_then(|value| value.get(name)).and_then(Value::as_bool);
    if says("already_on") == Some(true) {
        format!("Nothing changed: {shown}. It was already on.")
    } else if says("write_confirmed") == Some(false) || says("sync_on") == Some(false) {
        format!("Nothing was saved: {shown}.")
    } else {
        format!("Done: {shown}.")
    }
}

/// The JSON a command printed, when all it printed is JSON.
pub fn parse(stdout: &str) -> Option<Value> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str(trimmed).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01890f3e-e7d3-7cc0-88c8-000000000018";

    /// The sentences a hosted connector adds to its terminal command.
    const RUN_IT_THERE: &str = "Run it in the folder that holds the record.";
    const OTHER_NAME: &str = "If the record's file is not named athlete.ath.sqlite, add --file with its path.";

    fn erase_inputs() -> Map<String, Value> {
        serde_json::json!({ "record_id": ID, "revision": 2 }).as_object().unwrap().clone()
    }

    /// A hosted connector does not know where the record is on the computer,
    /// so its command names no file, and the refusal says where to run it
    /// (D418). On the athlete's computer the command names the record, so it
    /// runs in any folder.
    #[test]
    fn a_terminal_command_with_no_file_says_where_to_run_it() {
        let erase = catalog::find("erase").unwrap();
        let hosted = no_forms(erase, &erase_inputs(), None, true);
        // The command is on the first line; the sentences after it may name --file.
        let command = hosted.lines().next().unwrap();
        assert!(command.ends_with(&format!("ath erase --revision 2 {ID}")), "{hosted}");
        assert!(!command.contains("--file"), "{hosted}");
        assert!(hosted.contains(RUN_IT_THERE), "{hosted}");
        // Without --file, ath finds only athlete.ath.sqlite in the folder.
        assert!(hosted.contains(OTHER_NAME), "{hosted}");

        let record = "/athlete/athlete.ath.sqlite";
        let local = no_forms(erase, &erase_inputs(), Some(record), false);
        assert!(local.contains(&format!("--file {record}")), "{local}");
        assert!(!local.contains(RUN_IT_THERE), "{local}");
        assert!(!local.contains(OTHER_NAME), "{local}");
    }
}
