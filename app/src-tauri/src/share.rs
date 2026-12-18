//! Shared access in the local network: a small web panel that a colleague's browser or
//! a phone opens by link or QR code. Off until the user starts it. Every link carries a
//! token with a lifetime and a mode: "view" sees boards, state, terminals and pins;
//! "control" may also type into terminals, run snippets and change pins. Driving a pin
//! is asked in this window once per device and board, and goes through the same GPIO
//! safety rules as the GPIO tab. Plain HTTP: the token is the only lock, so links are
//! short-lived and the user sees who is connected and can drop everyone.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;

use crate::AppState;
use crate::error::{UiError, UiResult};
use crate::gpio;
use boardit_gpio::protocol::Request as GpioRequest;

const PAGE: &str = include_str!("../web/remote.html");
const XTERM_JS: &str = include_str!("../../node_modules/@xterm/xterm/lib/xterm.js");
const XTERM_CSS: &str = include_str!("../../node_modules/@xterm/xterm/css/xterm.css");

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub token: String,
    pub mode: String,
    pub label: String,
    pub expires_ms: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub id: u64,
    pub addr: String,
    pub agent: String,
    pub mode: String,
    pub label: String,
    pub since_ms: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool,
    pub port: u16,
    pub address: Option<String>,
    pub grants: Vec<Grant>,
    pub clients: Vec<Client>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub url: String,
    pub qr_svg: String,
    pub grant: Grant,
}

struct Server {
    port: u16,
    task: tauri::async_runtime::JoinHandle<()>,
}

struct Shared {
    server: Option<Server>,
    grants: Vec<Grant>,
    clients: BTreeMap<u64, Client>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    server: None,
    grants: Vec::new(),
    clients: BTreeMap::new(),
});
static NEXT: AtomicU64 = AtomicU64::new(0);
/// Tells open sockets to re-check their token (revoked, everyone dropped, server stopped).
static KICK: std::sync::OnceLock<broadcast::Sender<()>> = std::sync::OnceLock::new();

fn kick() -> &'static broadcast::Sender<()> {
    KICK.get_or_init(|| broadcast::channel(8).0)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().expect("share")
}

/// The address other devices in the home network reach this computer at: the best local
/// network (a real LAN with a gateway beats a VPN tunnel that holds the default route).
fn lan_ip() -> Option<IpAddr> {
    boardit_discovery::net::local_networks()
        .first()
        .map(|n| IpAddr::V4(n.addr))
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

/// A grant that is still valid for this token.
fn grant_for(token: &str) -> Option<Grant> {
    let now = now_ms();
    let mut s = lock();
    s.grants.retain(|g| g.expires_ms > now);
    s.grants.iter().find(|g| g.token == token).cloned()
}

fn changed(app: &AppHandle) {
    let _ = app.emit("share:changed", ());
}

pub fn status() -> Status {
    let now = now_ms();
    let mut s = lock();
    s.grants.retain(|g| g.expires_ms > now);
    let mut clients: Vec<Client> = s.clients.values().cloned().collect();
    clients.sort_by_key(|c| c.since_ms);
    Status {
        running: s.server.is_some(),
        port: s.server.as_ref().map_or(0, |x| x.port),
        address: lan_ip().map(|ip| ip.to_string()),
        grants: s.grants.clone(),
        clients,
    }
}

pub async fn start(app: &AppHandle, port: u16) -> UiResult<Status> {
    if lock().server.is_some() {
        return Ok(status());
    }
    let listener = TcpListener::bind(("0.0.0.0", port))
        .await
        .map_err(|e| UiError::new("share_port", format!("{port}: {e}")))?;
    let port = listener.local_addr().map_or(port, |a| a.port());
    let app2 = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        loop {
            let Ok((tcp, addr)) = listener.accept().await else {
                continue;
            };
            let app = app2.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = serve(app, tcp, addr).await {
                    tracing::debug!(%addr, "share: {e}");
                }
            });
        }
    });
    lock().server = Some(Server { port, task });
    tracing::info!(port, "share: listening");
    changed(app);
    Ok(status())
}

/// Stop the server, revoke every link and drop every device.
pub fn stop(app: &AppHandle) {
    {
        let mut s = lock();
        if let Some(srv) = s.server.take() {
            srv.task.abort();
        }
        s.grants.clear();
    }
    let _ = kick().send(());
    changed(app);
}

pub fn grant(app: &AppHandle, mode: &str, minutes: u32, label: &str) -> UiResult<Link> {
    let mode = match mode {
        "view" | "control" => mode.to_owned(),
        _ => return Err(UiError::new("bad_params", "mode is view or control")),
    };
    let (port, ip) = {
        let s = lock();
        let port = s
            .server
            .as_ref()
            .map(|x| x.port)
            .ok_or_else(|| UiError::new("share_off", "start sharing first"))?;
        (port, lan_ip())
    };
    let ip =
        ip.ok_or_else(|| UiError::new("share_net", "this computer has no local network address"))?;
    let raw: [u8; 18] = rand::random();
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let g = Grant {
        token: token.clone(),
        mode,
        label: label.chars().take(40).collect(),
        expires_ms: now_ms() + u64::from(minutes.clamp(1, 24 * 60)) * 60_000,
    };
    lock().grants.push(g.clone());
    // The token rides in the fragment: browsers never send it to servers or put it in logs.
    let url = format!("http://{ip}:{port}/#{token}");
    let qr_svg = qrcode::QrCode::new(url.as_bytes())
        .map(|c| {
            c.render::<qrcode::render::svg::Color>()
                .min_dimensions(220, 220)
                .build()
        })
        .unwrap_or_default();
    changed(app);
    Ok(Link {
        url,
        qr_svg,
        grant: g,
    })
}

pub fn revoke(app: &AppHandle, token: &str) {
    lock().grants.retain(|g| g.token != token);
    let _ = kick().send(());
    changed(app);
}

/// Revoke every link and drop every device; the server keeps running.
pub fn kick_all(app: &AppHandle) {
    lock().grants.clear();
    let _ = kick().send(());
    changed(app);
}

// ---------- HTTP and WebSocket ----------

async fn serve(app: AppHandle, mut tcp: TcpStream, addr: SocketAddr) -> std::io::Result<()> {
    let mut head = [0u8; 1024];
    let n = tcp.peek(&mut head).await?;
    let first = String::from_utf8_lossy(&head[..n]);
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_owned();
    if path.starts_with("/ws") {
        return socket(app, tcp, addr).await;
    }
    // Plain GET: drain the request, answer with a static file.
    let mut buf = vec![0u8; 8192];
    let _ = tokio::time::timeout(Duration::from_secs(5), tcp.read(&mut buf)).await;
    let (status, ctype, body): (&str, &str, &str) = match path.split('?').next().unwrap_or("/") {
        "/" | "/index.html" => ("200 OK", "text/html; charset=utf-8", PAGE),
        "/xterm.js" => ("200 OK", "text/javascript; charset=utf-8", XTERM_JS),
        "/xterm.css" => ("200 OK", "text/css; charset=utf-8", XTERM_CSS),
        _ => ("404 Not Found", "text/plain", "not found"),
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; connect-src 'self' ws: ; img-src 'self' data:\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    tcp.write_all(reply.as_bytes()).await?;
    tcp.write_all(body.as_bytes()).await?;
    tcp.shutdown().await
}

fn query_token(uri: &str) -> String {
    uri.split_once('?')
        .map(|(_, q)| q)
        .unwrap_or("")
        .split('&')
        .find_map(|kv| kv.strip_prefix("t="))
        .unwrap_or("")
        .to_owned()
}

async fn socket(app: AppHandle, tcp: TcpStream, addr: SocketAddr) -> std::io::Result<()> {
    let mut token = String::new();
    let mut agent = String::new();
    let check = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        token = query_token(&req.uri().to_string());
        agent = req
            .headers()
            .get("User-Agent")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .chars()
            .take(120)
            .collect();
        if grant_for(&token).is_none() {
            let mut r = ErrorResponse::new(Some("wrong or expired link".into()));
            *r.status_mut() = StatusCode::UNAUTHORIZED;
            return Err(r);
        }
        Ok(resp)
    };
    let ws = tokio_tungstenite::accept_hdr_async(tcp, check)
        .await
        .map_err(std::io::Error::other)?;
    let Some(g) = grant_for(&token) else {
        return Ok(());
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed) + 1;
    lock().clients.insert(
        id,
        Client {
            id,
            addr: addr.ip().to_string(),
            agent: short_agent(&agent),
            mode: g.mode.clone(),
            label: g.label.clone(),
            since_ms: now_ms(),
        },
    );
    changed(&app);
    let res = session(&app, ws, &token, &g.mode, id).await;
    lock().clients.remove(&id);
    changed(&app);
    res
}

fn short_agent(ua: &str) -> String {
    let os = ["iPhone", "iPad", "Android", "Windows", "Mac OS", "Linux"]
        .into_iter()
        .find(|o| ua.contains(o))
        .unwrap_or("");
    let br = ["Edg", "Firefox", "Chrome", "Safari"]
        .into_iter()
        .find(|b| ua.contains(b))
        .map(|b| if b == "Edg" { "Edge" } else { b })
        .unwrap_or("browser");
    if os.is_empty() {
        br.to_owned()
    } else {
        format!("{br}, {os}")
    }
}

type Ws = tokio_tungstenite::WebSocketStream<TcpStream>;

async fn session(
    app: &AppHandle,
    ws: Ws,
    token: &str,
    mode: &str,
    client: u64,
) -> std::io::Result<()> {
    let control = mode == "control";
    let (mut sink, mut src) = ws.split();
    let (out_tx, mut out_rx) = tokio::sync::mpsc::channel::<Value>(256);
    let mut kicked = kick().subscribe();
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    let mut watch: Option<tokio::task::JoinHandle<()>> = None;
    // Boards this device may drive pins on (asked once each in the window).
    let mut allowed: Vec<u64> = Vec::new();

    let _ = out_tx
        .send(json!({"t": "hello", "mode": mode, "boards": boards(app).await}))
        .await;
    let res = loop {
        tokio::select! {
            m = src.next() => {
                let Some(Ok(m)) = m else { break Ok(()) };
                let Message::Text(text) = m else {
                    if matches!(m, Message::Close(_)) { break Ok(()) }
                    continue;
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                if v["op"] == "watch" {
                    if let Some(w) = watch.take() { w.abort(); }
                    watch = start_watch(app, &v, out_tx.clone()).await;
                    continue;
                }
                let reply = handle(app, &v, control, client, &mut allowed).await;
                let _ = out_tx.send(reply).await;
            }
            Some(v) = out_rx.recv() => {
                if sink.send(Message::text(v.to_string())).await.is_err() { break Ok(()) }
            }
            _ = kicked.recv() => {
                if grant_for(token).is_none() {
                    let _ = sink.send(Message::text(json!({"t": "bye", "reason": "revoked"}).to_string())).await;
                    break Ok(());
                }
            }
            _ = tick.tick() => {
                if grant_for(token).is_none() {
                    let _ = sink.send(Message::text(json!({"t": "bye", "reason": "expired"}).to_string())).await;
                    break Ok(());
                }
            }
        }
    };
    if let Some(w) = watch {
        w.abort();
    }
    let _ = sink.close().await;
    res
}

async fn boards(app: &AppHandle) -> Value {
    let state = app.state::<AppState>();
    let mut out = vec![json!({"id": gpio::VIRTUAL, "title": "Virtual board", "virtual": true})];
    for (id, title, profile) in state.conns.list().await {
        out.push(json!({"id": id, "title": title, "profileId": profile, "virtual": false}));
    }
    Value::Array(out)
}

/// Stream one board's terminal output to the device: the recent screen, then live text.
async fn start_watch(
    app: &AppHandle,
    v: &Value,
    out: tokio::sync::mpsc::Sender<Value>,
) -> Option<tokio::task::JoinHandle<()>> {
    let board = v["board"].as_u64()?;
    let state = app.state::<AppState>();
    let Ok(conn) = state.conns.get(board).await else {
        let _ = out
            .send(json!({"t": "term", "board": board, "error": "no terminal"}))
            .await;
        return None;
    };
    let mut rx = conn.tap.subscribe();
    let backlog = conn.scroll.lock().expect("scroll").clone();
    let _ = out
        .send(json!({"t": "term", "board": board, "reset": true, "data": backlog}))
        .await;
    Some(tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(data) => {
                    if out
                        .send(json!({"t": "term", "board": board, "data": data}))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    }))
}

async fn handle(
    app: &AppHandle,
    v: &Value,
    control: bool,
    client: u64,
    allowed: &mut Vec<u64>,
) -> Value {
    let state = app.state::<AppState>();
    let rid = v["id"].clone();
    let ok = |data: Value| json!({"t": "reply", "id": rid, "ok": true, "data": data});
    let err = |e: &str| json!({"t": "reply", "id": rid, "ok": false, "error": e});
    let board = v["board"].as_u64();
    match v["op"].as_str().unwrap_or("") {
        "boards" => ok(boards(app).await),
        "telemetry" => match board {
            Some(b) if b != gpio::VIRTUAL => match crate::conn::telemetry(&state, b).await {
                Ok(t) => ok(serde_json::to_value(t).unwrap_or(Value::Null)),
                Err(e) => err(&e.message),
            },
            _ => err("no telemetry"),
        },
        "snippets" => ok(boardit_core::docs::load(&state.data_dir, "snippets")),
        "input" | "snippet" => {
            if !control {
                return err("view_only");
            }
            let Some(b) = board else {
                return err("board is required");
            };
            let data = if v["op"] == "input" {
                v["data"].as_str().unwrap_or("").to_owned()
            } else {
                let list = boardit_core::docs::load(&state.data_dir, "snippets");
                let Some(cmd) = list
                    .as_array()
                    .and_then(|l| l.iter().find(|s| s["id"] == v["snippet"]))
                    .and_then(|s| s["command"].as_str())
                else {
                    return err("no such snippet");
                };
                format!("{cmd}\r")
            };
            if data.len() > 64 * 1024 {
                return err("too long");
            }
            match crate::conn::write(&state, b, data).await {
                Ok(()) => ok(Value::Null),
                Err(e) => err(&e.message),
            }
        }
        "gpio" => {
            let Some(b) = board else {
                return err("board is required");
            };
            let req: GpioRequest = match serde_json::from_value(v["request"].clone()) {
                Ok(r) => r,
                Err(e) => return err(&e.to_string()),
            };
            let read_only = matches!(
                req,
                GpioRequest::Ping
                    | GpioRequest::State
                    | GpioRequest::Buses
                    | GpioRequest::I2cScan { .. }
            );
            let changes = req.changes()
                || matches!(
                    req,
                    GpioRequest::Release { .. }
                        | GpioRequest::ReleaseAll
                        | GpioRequest::Extend { .. }
                );
            if !read_only && !changes {
                return err("not allowed from a shared link");
            }
            if changes && !control {
                return err("view_only");
            }
            if req.drives() && !allowed.contains(&b) {
                let title = if b == gpio::VIRTUAL {
                    "Virtual board".to_owned()
                } else {
                    state
                        .conns
                        .list()
                        .await
                        .into_iter()
                        .find(|(i, ..)| *i == b)
                        .map_or_else(|| b.to_string(), |(_, t, _)| t)
                };
                let who = lock()
                    .clients
                    .get(&client)
                    .map_or_else(String::new, |c| format!("{} · {}", c.agent, c.addr));
                let yes = crate::agents::confirm(
                    app,
                    &format!("Shared link ({who})"),
                    "gpio",
                    &title,
                    "Drive GPIO pins of this board from that device until it disconnects",
                )
                .await;
                if !yes {
                    return err("denied");
                }
                allowed.push(b);
            }
            let r = if b == gpio::VIRTUAL {
                gpio::virtual_call(&req).await
            } else {
                match gpio::call(&state, b, req).await {
                    Ok(v) => v,
                    Err(e) => json!({"ok": false, "error": e.message}),
                }
            };
            ok(r)
        }
        _ => err("unknown op"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_from_query() {
        assert_eq!(query_token("/ws?t=abc&x=1"), "abc");
        assert_eq!(query_token("/ws?x=1&t=zz"), "zz");
        assert_eq!(query_token("/ws"), "");
    }

    #[test]
    fn agents_are_short() {
        let ua = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 Version/17.0 Mobile/15E148 Safari/604.1";
        assert_eq!(short_agent(ua), "Safari, iPhone");
        assert_eq!(short_agent("curl/8"), "browser");
    }

    #[test]
    fn expired_grants_are_dropped() {
        lock().grants.push(Grant {
            token: "old".into(),
            mode: "view".into(),
            label: String::new(),
            expires_ms: 1,
        });
        assert!(grant_for("old").is_none());
    }
}
