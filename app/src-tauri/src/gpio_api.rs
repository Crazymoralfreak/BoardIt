//! Local GPIO API for code on this computer: `POST http://127.0.0.1:<port>/call` with
//! `Authorization: Bearer <token>` and a JSON body. Off by default. It goes through the
//! same GPIO helper and safety rules as the GPIO tab: driving lines works only after the
//! user unlocked control there, and blocked pins stay blocked.
//!
//! Bodies: `{"op":"boards"}` lists connected boards (and the virtual one);
//! `{"op":"gpio","board":<id>,"request":{...}}` sends one helper request.

use std::path::Path;
use std::sync::Mutex;

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::AppState;
use crate::gpio;

static SERVER: Mutex<Option<(u16, tauri::async_runtime::JoinHandle<()>)>> = Mutex::new(None);

/// The API token, created on first use (`gpio-api.token` in the data folder).
pub fn token(data_dir: &Path) -> String {
    let path = data_dir.join("gpio-api.token");
    if let Ok(t) = std::fs::read_to_string(&path)
        && t.trim().len() >= 32
    {
        return t.trim().to_owned();
    }
    let raw: [u8; 24] = rand::random();
    let t: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(&path, &t);
    t
}

/// Start, restart on another port, or stop the server to match the settings.
pub fn apply(app: &AppHandle, enabled: bool, port: u16) {
    let mut slot = SERVER.lock().expect("gpio api");
    if let Some((p, h)) = slot.take() {
        if enabled && p == port {
            *slot = Some((p, h));
            return;
        }
        h.abort();
    }
    if !enabled {
        return;
    }
    let app = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!(port, "gpio api: {e}");
                return;
            }
        };
        tracing::info!(port, "gpio api listening");
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = serve(app, stream).await;
            });
        }
    });
    *slot = Some((port, handle));
}

async fn serve(app: AppHandle, stream: TcpStream) -> std::io::Result<()> {
    let token = {
        let state = app.state::<AppState>();
        self::token(&state.data_dir)
    };
    let (r, mut w) = stream.into_split();
    let mut r = BufReader::new(r);
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).await? == 0 {
            return Ok(());
        }
        let mut parts = line.split_whitespace();
        let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let mut len = 0usize;
        let mut auth = String::new();
        let mut origin = false;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).await? == 0 {
                return Ok(());
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            let (k, v) = h.split_once(':').unwrap_or((h, ""));
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => len = v.trim().parse().unwrap_or(0),
                "authorization" => auth = v.trim().to_owned(),
                // Web pages may not call it: a browser always sends Origin on cross-site POSTs.
                "origin" => origin = true,
                _ => {}
            }
        }
        if len > 1 << 20 {
            return Ok(());
        }
        let mut body = vec![0u8; len];
        r.read_exact(&mut body).await?;
        let (status, reply) = if method != "POST" || path != "/call" {
            (404, json!({"ok": false, "error": "POST /call"}))
        } else if origin {
            (
                403,
                json!({"ok": false, "error": "browser pages may not use this API"}),
            )
        } else if auth.strip_prefix("Bearer ").map(str::trim) != Some(token.as_str()) {
            (401, json!({"ok": false, "error": "wrong or missing token"}))
        } else {
            match serde_json::from_slice::<Value>(&body) {
                Ok(v) => (200, handle(&app, v).await),
                Err(e) => (400, json!({"ok": false, "error": e.to_string()})),
            }
        };
        let text = reply.to_string();
        let head = format!(
            "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
            if status == 200 { "OK" } else { "Error" },
            text.len()
        );
        w.write_all(head.as_bytes()).await?;
        w.write_all(text.as_bytes()).await?;
    }
}

async fn handle(app: &AppHandle, v: Value) -> Value {
    let state = app.state::<AppState>();
    match v["op"].as_str() {
        Some("boards") => {
            let mut out =
                vec![json!({"board": gpio::VIRTUAL, "title": "virtual", "virtual": true})];
            for (id, title, profile) in state.conns.list().await {
                let model = state
                    .store
                    .lock()
                    .expect("store")
                    .profiles
                    .iter()
                    .find(|p| p.id == profile)
                    .and_then(|p| p.board.as_ref().map(|b| b.label.clone()));
                out.push(json!({
                    "board": id,
                    "title": title,
                    "profileId": profile,
                    "model": model,
                    "virtual": false,
                }));
            }
            json!({"ok": true, "boards": out})
        }
        Some("gpio") => {
            let Some(board) = v["board"].as_u64() else {
                return json!({"ok": false, "error": "board is required"});
            };
            let req: boardit_gpio::protocol::Request =
                match serde_json::from_value(v["request"].clone()) {
                    Ok(r) => r,
                    Err(e) => return json!({"ok": false, "error": e.to_string()}),
                };
            if board == gpio::VIRTUAL {
                return gpio::virtual_call(&req).await;
            }
            match gpio::call(&state, board, req).await {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e.message}),
            }
        }
        _ => json!({"ok": false, "error": "op must be boards or gpio"}),
    }
}
