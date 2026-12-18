//! The window's side of agent access: it answers `BoardIt mcp` when an agent wants to
//! do something risky. The question goes to the interface ("agent:confirm"), the user's
//! answer comes back through `agent_answer`. No answer within a minute is a no.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use boardit_mcp::bridge::{self, ANSWER_TIMEOUT, BridgeInfo, ConfirmReply, ConfirmRequest};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, oneshot};

#[derive(Default)]
pub struct Confirmations {
    next: AtomicU64,
    pending: Mutex<HashMap<u64, oneshot::Sender<bool>>>,
    token: std::sync::Mutex<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ask {
    id: u64,
    client: String,
    tool: String,
    board: String,
    summary: String,
    timeout_s: u64,
}

/// Start listening on 127.0.0.1 and publish the port and token for `BoardIt mcp`.
pub fn start(app: &AppHandle, data_dir: PathBuf) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind("127.0.0.1:0").await {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("agent bridge: {e}");
                return;
            }
        };
        let Ok(port) = listener.local_addr().map(|a| a.port()) else {
            return;
        };
        let token = bridge::new_token();
        let info = BridgeInfo {
            port,
            token: token.clone(),
            pid: std::process::id(),
        };
        if let Err(e) = bridge::write_info(&data_dir, &info) {
            tracing::warn!("agent bridge file: {e}");
            return;
        }
        if let Some(c) = app.try_state::<Arc<Confirmations>>() {
            *c.token.lock().unwrap_or_else(|p| p.into_inner()) = token.clone();
        }
        tracing::info!(port, "agent bridge listening");
        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                continue;
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let app = app.clone();
            let token = token.clone();
            tauri::async_runtime::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut line = String::new();
                let mut reader = BufReader::new(read);
                if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                    return;
                }
                let allowed = match serde_json::from_str::<ConfirmRequest>(line.trim()) {
                    Ok(req) if req.token == token => ask_user(&app, req).await,
                    _ => false,
                };
                let reply = serde_json::to_string(&ConfirmReply { allowed }).unwrap_or_default();
                let _ = write.write_all((reply + "\n").as_bytes()).await;
            });
        }
    });
}

/// Ask the user in the window (for requests that come from inside BoardIt: Telegram, plugins).
pub(crate) async fn confirm(
    app: &AppHandle,
    client: &str,
    tool: &str,
    board: &str,
    summary: &str,
) -> bool {
    ask_user(
        app,
        ConfirmRequest {
            token: String::new(),
            client: client.into(),
            tool: tool.into(),
            board: board.into(),
            summary: summary.into(),
        },
    )
    .await
}

async fn ask_user(app: &AppHandle, req: ConfirmRequest) -> bool {
    let Some(c) = app.try_state::<Arc<Confirmations>>() else {
        return false;
    };
    let c = c.inner().clone();
    let id = c.next.fetch_add(1, Ordering::Relaxed) + 1;
    let (tx, rx) = oneshot::channel();
    c.pending.lock().await.insert(id, tx);
    crate::shell::window::show_main(app);
    let ask = Ask {
        id,
        client: req.client,
        tool: req.tool,
        board: req.board,
        summary: req.summary,
        timeout_s: ANSWER_TIMEOUT.as_secs(),
    };
    if app.emit("agent:confirm", ask).is_err() {
        c.pending.lock().await.remove(&id);
        return false;
    }
    let allowed = matches!(tokio::time::timeout(ANSWER_TIMEOUT, rx).await, Ok(Ok(true)));
    c.pending.lock().await.remove(&id);
    let _ = app.emit("agent:closed", id);
    allowed
}

/// Remove the bridge file on exit, so agents learn at once that the window is gone.
pub fn stop(app: &AppHandle, data_dir: &std::path::Path) {
    if let Some(c) = app.try_state::<Arc<Confirmations>>() {
        let token = c.token.lock().unwrap_or_else(|p| p.into_inner()).clone();
        bridge::remove_info(data_dir, &token);
    }
}

#[tauri::command]
pub async fn agent_answer(
    confirmations: tauri::State<'_, Arc<Confirmations>>,
    id: u64,
    allowed: bool,
) -> Result<(), ()> {
    if let Some(tx) = confirmations.pending.lock().await.remove(&id) {
        let _ = tx.send(allowed);
    }
    Ok(())
}

#[tauri::command]
pub fn agent_journal(
    state: tauri::State<'_, crate::AppState>,
    limit: Option<usize>,
) -> Vec<boardit_mcp::journal::Entry> {
    boardit_mcp::journal::recent(&state.data_dir, limit.unwrap_or(100).min(500))
}

#[tauri::command]
pub fn agent_journal_clear(state: tauri::State<'_, crate::AppState>) {
    boardit_mcp::journal::clear(&state.data_dir);
}

/// The `mcpServers` snippet with this executable's path, for the settings page.
#[tauri::command]
pub fn agent_client_config() -> String {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("BoardIt"));
    serde_json::to_string_pretty(&boardit_mcp::client_config(&exe)).unwrap_or_default()
}
