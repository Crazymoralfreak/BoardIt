//! `BoardIt mcp`: an MCP server on stdio for AI agents (Claude Code, Cursor and others).
//!
//! It works without the BoardIt window: it reads the saved boards and settings from the
//! data folder and connects to the boards itself. Risky actions are confirmed by the user
//! in the window through [`bridge`]; with the window closed they are refused.

pub mod bridge;
pub mod journal;
pub mod tools;

use std::path::PathBuf;

use rmcp::model::{
    CallToolRequestParams, CallToolResult, ContentBlock, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::stdio;
use rmcp::{ServerHandler, ServiceExt};

const INSTRUCTIONS: &str = "BoardIt gives access to the user's single-board computers \
(Raspberry Pi of every model, NVIDIA Jetson, other Linux boards), ESP microcontrollers and Linux \
machines reached over SSH. Start with list_boards: each board says what it is and what it can do; \
features of one board (Pi 5 power readings, the real-time clock, raspi-config) are missing on others. Reading (status, files, GPIO levels, screenshots) works once the user \
turned agents on; running commands, writing files and driving GPIO need the user's permission \
in BoardIt settings and a confirmation in the BoardIt window for every call. \
GPIO pins are 3.3 V: never suggest wiring 5 V signals, motors or relay coils straight to a pin. \
The System canvas (system_* tools) designs a whole product from boards, ESPs, parts and links: \
build it, run system_check until it has no errors, try it with system_simulate, then show the \
programs from system_code; nothing reaches real hardware from these tools.";

struct BoardItMcp {
    ctx: tools::Ctx,
}

impl ServerHandler for BoardItMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("boardit", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        let tools = tools::definitions()
            .into_iter()
            .map(|t| Tool::new(t.name, t.description, rmcp::model::object(t.params)))
            .collect();
        Ok(ListToolsResult {
            tools,
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        let args = request
            .arguments
            .clone()
            .map(serde_json::Value::Object)
            .unwrap_or_else(|| serde_json::json!({}));
        let client = client_label(&context);
        let (result, board) = self.ctx.call(&request.name, &args, &client).await;
        let (outcome, detail) = match &result {
            Ok(_) => ("ok", summary(&request.name, &args)),
            Err(e) if e.contains("turned off") => ("off", e.clone()),
            Err(e) if e.contains("declined") || e.contains("not allowed") => ("denied", e.clone()),
            Err(e) => ("error", e.clone()),
        };
        journal::append(
            &self.ctx.data_dir,
            journal::Entry {
                at_ms: boardit_core::profiles::now_ms(),
                client,
                tool: request.name.to_string(),
                board,
                outcome: outcome.into(),
                detail,
            },
        );
        Ok(match result {
            Ok(content) => CallToolResult::success(
                content
                    .into_iter()
                    .map(|c| match c {
                        tools::Content::Text(t) => ContentBlock::text(t),
                        tools::Content::Image { data, mime } => ContentBlock::image(data, mime),
                    })
                    .collect(),
            ),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
        }
        .into())
    }
}

/// What the journal shows for a successful call (never file contents).
fn summary(tool: &str, args: &serde_json::Value) -> String {
    let get = |k: &str| args.get(k).map(|v| v.to_string()).unwrap_or_default();
    match tool {
        "run_command" => args
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned(),
        "read_file" | "write_file" | "delete_file" | "list_files" => get("path"),
        "gpio_write" => format!(
            "GPIO{} = {} ({} s)",
            get("pin"),
            get("value"),
            get("seconds")
        ),
        "gpio_read" => format!("GPIO{}", get("pin")),
        "i2c_scan" => format!("bus {}", get("bus")),
        "service_action" => format!("{} {}", get("action"), get("unit")),
        "logs_tail" => get("unit"),
        _ => String::new(),
    }
}

fn client_label(context: &RequestContext<RoleServer>) -> String {
    context
        .peer
        .peer_info()
        .map(|info| {
            info.client_info
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| info.client_info.name.clone())
        })
        .unwrap_or_else(|| "agent".into())
}

/// Serve MCP on stdin/stdout until the client goes away.
pub async fn serve_stdio(data_dir: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let server = BoardItMcp {
        ctx: tools::Ctx::new(data_dir),
    };
    let service = server.serve(stdio()).await?;
    let quit = service.waiting().await;
    quit?;
    Ok(())
}

/// The `mcpServers` entry an agent needs, for the settings page and the README.
pub fn client_config(exe: &std::path::Path) -> serde_json::Value {
    serde_json::json!({
        "mcpServers": {
            "boardit": {
                "command": exe.to_string_lossy(),
                "args": ["mcp"]
            }
        }
    })
}
