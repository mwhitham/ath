//! The MCP server `ath mcp serve` runs (spec sections 12.3 and 12.10).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListToolsResult, MetaObject,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};

use crate::json::{Map, Value};

use super::catalog::{self, Kind, ToolSpec, Typed, TOOLS};
use super::confirm::{self, Answer};
use super::run::{self, Call, Mode, Ran};

/// What the server tells an AI app about itself.
pub const INSTRUCTIONS: &str = "Athletic Standard keeps one athlete's training and recovery record. \
Every ath command is a tool here, and each returns the command's real result. \
To save a change, call preview first with the tool's name and inputs, show the athlete what will be saved, then call the tool itself. \
A record is health data: share only what the athlete asks for.";

/// The name of the read-only preview tool (spec section 12.4).
pub const PREVIEW: &str = "preview";

/// The connector for one AI app and one record.
#[derive(Clone)]
pub struct Connector {
    record: PathBuf,
    app: Option<String>,
    env: BTreeMap<String, String>,
    tools: Arc<Vec<Tool>>,
    /// Seals a confirmation form's request between the two calls (spec
    /// section 12.5).
    codec: Arc<rmcp::model::RequestStateCodec>,
}

impl Connector {
    pub fn new(record: PathBuf, app: Option<String>, env: BTreeMap<String, String>) -> Connector {
        Connector { record, app, env, tools: Arc::new(tool_list(false)), codec: Arc::new(confirm::new_codec()) }
    }

    /// Run one call's command on a blocking thread.
    async fn run(&self, call: Owned) -> Result<Ran, ErrorData> {
        let record = self.record.clone();
        let env = self.env.clone();
        tokio::task::spawn_blocking(move || {
            let mut services = run::services();
            services.agent_version = call.agent_version.clone();
            let borrowed = Call {
                tool: call.tool,
                inputs: &call.inputs,
                record: &record,
                mode: call.mode,
                hosted: false,
                confirmation: call.confirmation.clone(),
                agent: call.agent.clone(),
            };
            run::run(&borrowed, &env, &[], services)
        })
        .await
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))?
        .map_err(|message| ErrorData::invalid_params(message, None))
    }
}

/// A call's parts, owned so they can move to a blocking thread.
#[derive(Clone)]
struct Owned {
    tool: &'static ToolSpec,
    inputs: Map<String, Value>,
    mode: Mode,
    confirmation: Option<String>,
    agent: Option<String>,
    agent_version: Option<String>,
}

/// True for a semantic version, which a record's agent version must be.
fn is_version(text: &str) -> bool {
    let core = text.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3 && parts.iter().all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

/// True when this call needs the athlete to type an ID (spec section 12.5).
fn needs_typed(tool: &ToolSpec, inputs: &Map<String, Value>) -> bool {
    match tool.typed {
        Some(Typed::RevisionAlign) => inputs.get("from_revision").and_then(Value::as_bool).unwrap_or(false),
        Some(_) => true,
        None => false,
    }
}

/// The tools an AI app sees, in a fixed order: the commands, then `preview`.
pub fn tool_list(hosted: bool) -> Vec<Tool> {
    let mut tools: Vec<Tool> = TOOLS.iter().map(|tool| definition(tool, hosted)).collect();
    tools.push(preview_definition());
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
    if tool.large {
        let mut meta = MetaObject::new();
        meta.insert("anthropic/maxResultSizeChars".into(), Value::from(500_000));
        definition = definition.with_meta(meta);
    }
    definition
}

fn preview_definition() -> Tool {
    let saving: Vec<Value> =
        TOOLS.iter().filter(|tool| tool.kind == Kind::Save).map(|tool| Value::String(tool.name())).collect();
    let schema = serde_json::json!({
        "type": "object",
        "properties": {
            "tool": { "type": "string", "enum": saving, "description": "the saving tool to preview, such as log" },
            "inputs": { "type": "object", "description": "the same inputs you would give that tool" }
        },
        "required": ["tool"],
        "additionalProperties": false
    });
    Tool::new(
        PREVIEW,
        "Show exactly what a saving tool would save, and save nothing. Call it before every save, and show the athlete the result. It also lists any follow-up questions ath log asks, which you answer with that tool's answer input.",
        Arc::new(object(schema)),
    )
    .with_title("Preview a change")
    .with_annotations(
        ToolAnnotations::with_title("Preview a change").read_only(true).destructive(false).idempotent(true).open_world(false),
    )
}

impl ServerHandler for Connector {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("ath", crate::cli::runtime::VERSION).with_title("Athletic Standard"))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.as_ref().clone()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools.iter().find(|tool| tool.name == name).cloned()
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let inputs = request.arguments.clone().unwrap_or_default();
        let (tool, inputs, mode) = if request.name == PREVIEW {
            let name = inputs.get("tool").and_then(Value::as_str).unwrap_or_default();
            let tool = catalog::find(name).filter(|tool| tool.kind == Kind::Save).ok_or_else(|| {
                ErrorData::invalid_params(format!("preview needs the name of a saving tool, not {name:?}"), None)
            })?;
            let given = inputs.get("inputs").cloned().unwrap_or(Value::Object(Map::new()));
            (tool, object(given), Mode::Preview)
        } else {
            let tool = catalog::find(&request.name)
                .ok_or_else(|| ErrorData::invalid_params(format!("there is no tool named {}", request.name), None))?;
            let mode = if tool.kind == Kind::Save { Mode::Save } else { Mode::Run };
            (tool, inputs, mode)
        };
        let client = context.client_info();
        let agent = self.app.clone().or_else(|| client.as_ref().map(|client| client.name.clone()));
        let agent_version = client.map(|client| client.version).filter(|version| is_version(version));
        let mut call = Owned { tool, inputs, mode, confirmation: None, agent, agent_version };
        if mode == Mode::Save && needs_typed(tool, &call.inputs) {
            let preview = match self.run(Owned { mode: Mode::Preview, ..call.clone() }).await {
                Ok(ran) => ran,
                Err(error) => {
                    return Ok(CallToolResult::error(vec![ContentBlock::text(error.message.to_string())]).into())
                }
            };
            if preview.status != 0 {
                return Ok(result(tool, Mode::Preview, &preview).into());
            }
            let terminal = preview.shown.replace(" --json", "");
            let Some(expected) = parse(&preview.stdout).and_then(|value| confirm::expected_id(tool, &value)) else {
                return Ok(CallToolResult::error(vec![ContentBlock::text(
                    "The preview named no ID to confirm, so nothing was changed.",
                )])
                .into());
            };
            match confirm::ask(tool, &request, &context, &self.codec, &expected).await {
                Answer::Typed(id) if id == expected => call.confirmation = Some(id),
                Answer::Typed(_) => {
                    return Ok(CallToolResult::success(vec![ContentBlock::text(
                        "The ID the athlete typed did not match, so nothing was changed.",
                    )])
                    .into())
                }
                Answer::Declined => {
                    return Ok(CallToolResult::success(vec![ContentBlock::text(
                        "The athlete did not confirm, so nothing was changed.",
                    )])
                    .into())
                }
                Answer::NoForms => {
                    return Ok(
                        CallToolResult::error(vec![ContentBlock::text(confirm::terminal_command(&terminal))]).into()
                    )
                }
                Answer::Tampered => {
                    return Ok(CallToolResult::error(vec![ContentBlock::text(
                        "The confirmation does not match this request, so nothing was changed. Call the tool again.",
                    )])
                    .into())
                }
                Answer::Ask(input_required) => return Ok(CallToolResponse::InputRequired(input_required)),
            }
        }
        Ok(match self.run(call).await {
            Ok(ran) => result(tool, mode, &ran),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error.message.to_string())]),
        }
        .into())
    }
}

/// The tool result for what the command printed and reported: one summary line
/// and the result as JSON text, and the same result as structured content.
pub fn result(tool: &ToolSpec, mode: Mode, ran: &Ran) -> CallToolResult {
    let printed = parse(&ran.stdout);
    let value = match (mode, &ran.outcome) {
        (Mode::Save, Some(outcome)) => Some(outcome.clone()),
        _ => printed,
    };
    let failed = ran.status != 0;
    let message = ran.stderr.lines().filter(|line| !line.trim().is_empty()).collect::<Vec<_>>().join("\n");
    let summary = match (failed, mode) {
        (true, _) => format!("{} stopped: {}", ran.shown, if message.is_empty() { "it failed" } else { &message }),
        (false, Mode::Preview) => format!("Preview of {}. Nothing was saved.", ran.shown.replace(" --json", "")),
        (false, Mode::Save) => format!("Done: {}.", ran.shown),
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
        None if !ran.stdout.trim().is_empty() => {
            let mut wrapped = Map::new();
            wrapped.insert("output".into(), Value::String(ran.stdout.trim_end().to_string()));
            Some(Value::Object(wrapped))
        }
        None => None,
    };
    if let Some(structured) = &structured {
        content.push(ContentBlock::text(crate::json::to_pretty(structured)));
    }
    let _ = tool;
    let mut result = if failed { CallToolResult::error(content) } else { CallToolResult::success(content) };
    result.structured_content = structured;
    result
}

/// The JSON a command printed, when all it printed is JSON.
fn parse(stdout: &str) -> Option<Value> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str(trimmed).ok()
}

/// Run the connector on this process's standard input and output until the AI
/// app closes them.
pub fn serve(record: PathBuf, app: Option<String>, env: BTreeMap<String, String>) -> Result<(), String> {
    use rmcp::ServiceExt;
    let runtime =
        tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())?;
    runtime.block_on(async move {
        let connector = Connector::new(record, app, env);
        let service = connector.serve(rmcp::transport::stdio()).await.map_err(|error| error.to_string())?;
        service.waiting().await.map_err(|error| error.to_string())?;
        Ok(())
    })
}
