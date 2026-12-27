//! The MCP server `ath mcp serve` runs over standard input and output (spec
//! sections 12.3 and 12.10).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};

use super::confirm;
use super::handler::{Handler, INSTRUCTIONS};
use super::local::Local;
use super::settings::{self, Access};

/// The connector for one AI app and one record on this computer.
#[derive(Clone)]
pub struct Connector {
    handler: Arc<Handler<Local>>,
    tools: Arc<Vec<Tool>>,
}

impl Connector {
    /// The connector for `app` on `record`, with the access its settings give.
    /// An app with no settings was set up by hand, and has full access, as the
    /// terminal does.
    pub fn new(record: PathBuf, app: Option<String>, env: BTreeMap<String, String>, access: Access) -> Connector {
        let handler = Handler {
            backend: Arc::new(Local { record, env, hosted: false }),
            access,
            app,
            hosted: false,
            codec: Arc::new(confirm::new_codec()),
        };
        let tools = handler.tools();
        Connector { handler: Arc::new(handler), tools: Arc::new(tools) }
    }
}

/// The server's identity and instructions.
pub fn info() -> ServerConfig {
    ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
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
        self.handler.call(&request, &context).await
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
    let settings = settings::load(&env)?;
    if let Some(app) = app.as_deref().filter(|app| settings.removed.contains(*app) && !settings.apps.contains_key(*app))
    {
        // With no settings it would have full access, which the athlete never chose.
        return Err(format!(
            "ath mcp remove took {app}'s settings out, so the connector does not start for it. Take its entry named ath out of the app, or run ath mcp access {app} --access <level> to set it up again"
        ));
    }
    let found = app.as_deref().and_then(|app| settings.apps.get(app)).cloned();
    let access = found.as_ref().map_or(Access::Full, |found| found.access.clone());
    let record = file
        .or_else(|| found.map(|found| found.record))
        .unwrap_or_else(|| cwd.join(crate::cli::runtime::DEFAULT_FILENAME));
    runtime.block_on(async move {
        let connector = Connector::new(record, app, env, access);
        let service = connector.serve(rmcp::transport::stdio()).await.map_err(|error| error.to_string())?;
        service.waiting().await.map_err(|error| error.to_string())?;
        Ok(())
    })
}
