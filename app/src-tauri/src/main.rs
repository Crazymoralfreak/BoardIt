// Prevents an extra console window on Windows in release. Do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `BoardIt mcp`: an MCP server on stdio for AI agents, no window.
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        std::process::exit(boardit_app_lib::run_mcp());
    }
    boardit_app_lib::run()
}
