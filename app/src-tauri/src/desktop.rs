//! Remote desktop bridge: noVNC in the webview ↔ local WebSocket ↔ SSH ↔ wayvnc.
//!
//! The board side is a private `wayvnc` on a unix socket started over this tab's SSH
//! connection (see `boardit_ssh::desktop`). Here we listen on `127.0.0.1:<random port>`
//! under a random 128-bit path, so only this app's webview (which got the URL through
//! IPC) can reach it; each WebSocket connection opens its own `direct-streamlocal`
//! channel to the socket and pumps bytes both ways.

use std::net::Ipv4Addr;
use std::sync::Arc;

use boardit_ssh::desktop::{DesktopError, DesktopOptions, RemoteDesktop, StartError};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};

use crate::AppState;
use crate::conn::Conn;
use crate::error::{UiError, UiResult};

pub struct Bridge {
    remote: RemoteDesktop,
    server: JoinHandle<()>,
    url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopInfo {
    /// WebSocket URL for noVNC.
    pub url: String,
    /// One-time VNC password of an X11 desktop (x11vnc); none for wayvnc.
    pub password: Option<String>,
}

impl From<DesktopError> for UiError {
    fn from(e: DesktopError) -> Self {
        let kind = match e {
            DesktopError::NoWayland => "desktop_no_wayland",
            DesktopError::X11Session => "desktop_x11",
            DesktopError::NoWayvnc => "desktop_no_wayvnc",
            DesktopError::NoX11vnc => "desktop_no_x11vnc",
            DesktopError::NoRuntime => "desktop_no_runtime",
            DesktopError::Start(_) => "desktop_start",
        };
        UiError::new(kind, e.message())
    }
}

/// Start (or reuse) the desktop for connection `id`.
pub async fn start(state: &AppState, id: u64, output: Option<String>) -> UiResult<DesktopInfo> {
    let conn = state.conns.get(id).await?;
    let mut slot = conn.desktop.lock().await;
    if let Some(b) = slot.as_ref()
        && !b.server.is_finished()
        && b.remote.is_alive()
    {
        return Ok(DesktopInfo {
            url: b.url.clone(),
            password: b.remote.password.clone(),
        });
    }
    if let Some(old) = slot.take() {
        old.stop().await;
    }

    let started = std::time::Instant::now();
    let remote = conn
        .session
        .start_desktop(&DesktopOptions {
            output: output.filter(|o| !o.is_empty()),
            ..DesktopOptions::default()
        })
        .await
        .map_err(|e| match e {
            StartError::Ssh(e) => UiError::from(e),
            StartError::Desktop(e) => UiError::from(e),
        })?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|e| UiError::new("desktop_start", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| UiError::new("desktop_start", e))?
        .port();
    let token: [u8; 16] = rand::random();
    let path: String = format!(
        "/{}",
        token.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let url = format!("ws://127.0.0.1:{port}{path}");
    let server = tokio::spawn(accept_loop(
        listener,
        conn.clone(),
        path,
        remote.socket.clone(),
    ));
    tracing::info!(
        id,
        port,
        start_ms = started.elapsed().as_millis() as u64,
        "remote desktop ready"
    );
    let password = remote.password.clone();
    *slot = Some(Bridge {
        remote,
        server,
        url: url.clone(),
    });
    Ok(DesktopInfo { url, password })
}

pub async fn stop(conn: &Conn) {
    if let Some(b) = conn.desktop.lock().await.take() {
        b.stop().await;
    }
}

impl Bridge {
    async fn stop(self) {
        self.server.abort();
        self.remote.stop().await;
        tracing::info!("remote desktop stopped");
    }
}

async fn accept_loop(listener: TcpListener, conn: Arc<Conn>, path: String, socket: String) {
    // Dropping the set (when this task is aborted) aborts every open bridge.
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((tcp, _)) = accepted else { continue };
                let (conn, path, socket) = (conn.clone(), path.clone(), socket.clone());
                clients.spawn(async move {
                    if let Err(e) = serve(tcp, &conn, &path, &socket).await {
                        tracing::debug!("desktop client ended: {e}");
                    }
                });
            }
            Some(_) = clients.join_next(), if !clients.is_empty() => {}
        }
    }
}

async fn serve(tcp: TcpStream, conn: &Conn, path: &str, socket: &str) -> Result<(), String> {
    let _ = tcp.set_nodelay(true);
    let check = |req: &Request, mut resp: Response| -> Result<Response, ErrorResponse> {
        if req.uri().path() != path {
            let mut r = ErrorResponse::new(None);
            *r.status_mut() = StatusCode::FORBIDDEN;
            return Err(r);
        }
        // noVNC may ask for the "binary" subprotocol; the browser drops the
        // connection unless the server echoes one it offered.
        let wants_binary = req
            .headers()
            .get("Sec-WebSocket-Protocol")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(',').any(|p| p.trim() == "binary"));
        if wants_binary {
            resp.headers_mut()
                .insert("Sec-WebSocket-Protocol", HeaderValue::from_static("binary"));
        }
        Ok(resp)
    };
    let ws = tokio_tungstenite::accept_hdr_async(tcp, check)
        .await
        .map_err(|e| e.to_string())?;
    // x11vnc listens on the board's loopback ("tcp:<port>"), wayvnc on a unix socket.
    let stream = match socket
        .strip_prefix("tcp:")
        .and_then(|p| p.parse::<u16>().ok())
    {
        Some(port) => conn.session.open_tcp("127.0.0.1", port).await,
        None => conn.session.open_streamlocal(socket).await,
    }
    .map_err(|e| e.to_string())?;
    let (mut rd, mut wr) = tokio::io::split(stream);
    let (mut sink, mut src) = ws.split();

    let up = async {
        while let Some(msg) = src.next().await {
            match msg.map_err(|e| e.to_string())? {
                Message::Binary(b) => wr.write_all(&b).await.map_err(|e| e.to_string())?,
                Message::Close(_) => break,
                _ => {}
            }
        }
        let _ = wr.shutdown().await;
        Ok::<_, String>(())
    };
    let down = async {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = rd.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            sink.send(Message::binary(buf[..n].to_vec()))
                .await
                .map_err(|e| e.to_string())?;
        }
        let _ = sink.close().await;
        Ok::<_, String>(())
    };
    tokio::select! {
        r = up => r,
        r = down => r,
    }
}
