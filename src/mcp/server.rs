//! The MCP server `ath mcp serve` runs over standard input and output (spec
//! sections 12.3 and 12.10).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, Implementation, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};

use super::confirm;
use super::handler::{Handler, INSTRUCTIONS};
use super::local::Local;
use super::settings::{self, Access};
use super::views;

/// The handler and the tool list it gives, for the settings last read.
type Held = (Arc<Handler<Local>>, Arc<Vec<Tool>>);

/// The connector for one AI app and one record on this computer.
#[derive(Clone)]
pub struct Connector {
    current: Arc<Mutex<Held>>,
    /// Where to read the app's settings again before each request; `None` for a
    /// connector made for a test with a fixed access.
    source: Option<Arc<Source>>,
}

/// True when the tool list changed since the last request.
type Changed = bool;

/// What the connector needs to read the app's settings again.
struct Source {
    file: Option<PathBuf>,
    cwd: PathBuf,
    app: Option<String>,
    env: BTreeMap<String, String>,
}

/// The record and access the app's settings give now. An app with no settings
/// was set up by hand, and has full access, as the terminal does. `Err` for any
/// app whose settings `ath mcp remove` took out, whether ath knows the app or it
/// was set up by hand (D392, D399).
fn current(source: &Source) -> Result<(PathBuf, Access), String> {
    let settings = settings::load(&source.env)?;
    if let Some(app) =
        source.app.as_deref().filter(|app| settings.removed.contains(*app) && !settings.apps.contains_key(*app))
    {
        // With no settings it would have full access, which the athlete never chose.
        let again = if super::apps::find(app).is_some() {
            format!("To use it again, run ath mcp install {app}")
        } else {
            format!("Take its entry named ath out of the app, or run ath mcp access {app} --access <level> to set it up again")
        };
        return Err(format!(
            "ath mcp remove took {app}'s settings out, so the connector does not start for it. {again}"
        ));
    }
    let found = source.app.as_deref().and_then(|app| settings.apps.get(app)).cloned();
    let access = found.as_ref().map_or(Access::Full, |found| found.access.clone());
    let record = source
        .file
        .clone()
        .or_else(|| found.map(|found| found.record))
        .unwrap_or_else(|| source.cwd.join(crate::cli::runtime::DEFAULT_FILENAME));
    Ok((record, access))
}

impl Connector {
    /// The connector for `app` on `record`, with this access. An app with no
    /// settings was set up by hand, and has full access, as the terminal does.
    pub fn new(record: PathBuf, app: Option<String>, env: BTreeMap<String, String>, access: Access) -> Connector {
        let codec = Arc::new(confirm::new_codec());
        let handler = build(record, app, env, access, codec);
        let tools = Arc::new(handler.tools());
        Connector { current: Arc::new(Mutex::new((Arc::new(handler), tools))), source: None }
    }

    fn reading_settings(source: Source) -> Result<Connector, String> {
        let (record, access) = current(&source)?;
        let mut connector = Connector::new(record, source.app.clone(), source.env.clone(), access);
        connector.source = Some(Arc::new(source));
        Ok(connector)
    }

    /// The handler and tools for the settings as they are now, and whether the
    /// tool list changed since the last request. An `ath mcp access` change
    /// reaches an app that keeps the connector running, from its next request.
    fn now(&self) -> Result<(Held, Changed), String> {
        let mut held = self.current.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(source) = &self.source {
            let (record, access) = current(source)?;
            if access != held.0.access || record != held.0.backend.record {
                let handler = build(record, source.app.clone(), source.env.clone(), access, held.0.codec.clone());
                let tools = Arc::new(handler.tools());
                let changed = tools.iter().map(|tool| &tool.name).ne(held.1.iter().map(|tool| &tool.name));
                *held = (Arc::new(handler), tools);
                return Ok((held.clone(), changed));
            }
        }
        Ok((held.clone(), false))
    }
}

fn build(
    record: PathBuf,
    app: Option<String>,
    env: BTreeMap<String, String>,
    access: Access,
    codec: Arc<rmcp::model::RequestStateCodec>,
) -> Handler<Local> {
    Handler { backend: Arc::new(Local { record, env, hosted: false }), access, app, hosted: false, codec }
}

/// The server's identity and instructions. It offers the views as resources,
/// and names the MCP Apps extension (spec section 12.9).
pub fn info() -> ServerConfig {
    let capabilities = ServerCapabilities::builder()
        .enable_extensions_with(views::extensions())
        .enable_resources()
        .enable_tools()
        .enable_tool_list_changed()
        .build();
    ServerConfig::new(capabilities)
        .with_server_info(Implementation::new("ath", crate::cli::runtime::VERSION).with_title("Athletic Standard"))
        .with_instructions(INSTRUCTIONS)
}

impl ServerHandler for Connector {
    fn get_info(&self) -> ServerConfig {
        info()
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let ((_, tools), _) = self.now().map_err(|message| ErrorData::invalid_request(message, None))?;
        Ok(ListToolsResult::with_all_items(tools.as_ref().clone()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        let ((_, tools), _) = self.now().ok()?;
        tools.iter().find(|tool| tool.name == name).cloned()
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let handler = self.handler(&context).await?;
        handler.call(&request, &context).await
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        self.handler(&context).await?;
        Ok(views::list())
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        self.handler(&context).await?;
        views::read(&request.uri).map(ReadResourceResponse::from)
    }
}

impl Connector {
    /// The handler for the settings as they are now. When the tool list
    /// changed, the app is told, so it asks for the list again and sees what
    /// it may use now. An app whose settings were taken out is refused.
    async fn handler(&self, context: &RequestContext<RoleServer>) -> Result<Arc<Handler<Local>>, ErrorData> {
        let ((handler, _), changed) = self.now().map_err(|message| ErrorData::invalid_request(message, None))?;
        if changed {
            let _ = context.peer.notify_tool_list_changed().await;
        }
        Ok(handler)
    }
}

/// Run the connector on this process's standard input and output until the AI
/// app closes them. The record is `file` when given, else the one the app's
/// settings name, else `athlete.ath.sqlite` in `cwd`.
pub fn serve(
    file: Option<PathBuf>,
    cwd: PathBuf,
    app: Option<String>,
    env: BTreeMap<String, String>,
) -> Result<(), String> {
    use rmcp::ServiceExt;
    let runtime =
        tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())?;
    let connector = Connector::reading_settings(Source { file, cwd, app, env })?;
    let served = runtime.block_on(async move {
        let service = connector.serve(rmcp::transport::stdio()).await.map_err(|error| error.to_string())?;
        service.waiting().await.map_err(|error| error.to_string())?;
        Ok(())
    });
    // The app closed the connection, so nothing waits on a page any more, and a
    // command still running cannot hold the process (spec section 14.3).
    super::person::decline_all();
    runtime.shutdown_timeout(Duration::from_secs(2));
    served
}
