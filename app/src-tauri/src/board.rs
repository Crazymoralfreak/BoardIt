//! Board actions for the UI: recipes (services, ports, power, updates…), live streams
//! (journal, camera, apt) and port forwards to web panels on the board.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use boardit_recipes::{Risk, RunError};
use boardit_ssh::StreamEvent;
use serde::Serialize;
use serde_json::{Map, Value};
use tauri::ipc::Channel;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::AppState;
use crate::conn::Conn;
use crate::error::{UiError, UiResult};

/// Streams and forwards that live as long as their connection (or until stopped).
#[derive(Default)]
pub struct Tasks {
    next: AtomicU64,
    map: Mutex<HashMap<u64, Running>>,
}

struct Running {
    handle: JoinHandle<()>,
    stop: Option<boardit_ssh::ShellWriter>,
    forward: Option<u16>,
}

impl Tasks {
    pub async fn stop_all(&self) {
        for (_, r) in self.map.lock().await.drain() {
            if let Some(w) = r.stop {
                w.close().await;
            }
            r.handle.abort();
        }
    }
}

impl From<RunError> for UiError {
    fn from(e: RunError) -> Self {
        let kind = match e {
            RunError::NeedsPassword => "sudo_password",
            RunError::WrongPassword => "sudo_wrong",
            RunError::TimedOut => "timeout",
            RunError::Bad(_) => "bad_params",
            RunError::Failed { .. } => "failed",
            RunError::Ssh(_) => "ssh",
        };
        UiError::new(kind, e.to_string())
    }
}

fn recipe(state: &AppState, id: &str) -> UiResult<&'static boardit_recipes::Recipe> {
    boardit_recipes::find(id)
        .or_else(|| boardit_recipes::plugins::find(&state.data_dir, id))
        .ok_or_else(|| UiError::new("no_recipe", id))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeInfo {
    id: &'static str,
    risk: Risk,
    sudo: bool,
    stream: bool,
    drops_connection: bool,
}

pub fn list() -> Vec<RecipeInfo> {
    boardit_recipes::RECIPES
        .iter()
        .map(|r| RecipeInfo {
            id: r.id,
            risk: r.risk,
            sudo: r.sudo,
            stream: r.stream,
            drops_connection: r.drops_connection,
        })
        .collect()
}

/// The UI asks the user before calling this for anything but `Risk::Read`.
pub async fn run(
    state: &AppState,
    id: u64,
    name: &str,
    params: Map<String, Value>,
    password: Option<String>,
) -> UiResult<Value> {
    let r = recipe(state, name)?;
    let conn = state.conns.get(id).await?;
    let started = std::time::Instant::now();
    let out = boardit_recipes::run_once(&conn.session, r, &params, password.as_deref()).await;
    if r.drops_connection && out.is_ok() {
        conn.closing
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    tracing::info!(
        id,
        recipe = name,
        ok = out.is_ok(),
        ms = started.elapsed().as_millis() as u64,
        "recipe"
    );
    Ok(out?.value)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum StreamMsg {
    /// Text output (journal, apt).
    Text { data: String },
    /// One camera frame, JPEG base64.
    Frame { jpeg: String },
    /// Sound: 24 kHz mono s16le, base64.
    Pcm { data: String },
    End {
        code: Option<u32>,
        error: Option<String>,
    },
}

/// Start a streaming recipe; returns its id for `stream_stop`.
pub async fn stream(
    state: &AppState,
    id: u64,
    name: &str,
    params: Map<String, Value>,
    password: Option<String>,
    out: Channel<StreamMsg>,
) -> UiResult<u64> {
    let r = recipe(state, name)?;
    if !r.stream {
        return Err(UiError::new("bad_params", "not a streaming recipe"));
    }
    let conn = state.conns.get(id).await?;
    let (mut reader, writer) =
        boardit_recipes::start_stream(&conn.session, r, &params, password.as_deref()).await?;
    let frames = name == "camera.mjpeg";
    let pcm = name == "audio.listen";
    let sudo = r.sudo;
    let handle = tokio::spawn(async move {
        let mut buf: Vec<u8> = Vec::new();
        let mut err = String::new();
        let mut carry = Vec::new();
        let code = loop {
            match reader.next().await {
                StreamEvent::Stdout(b) => {
                    if pcm {
                        // About 100 ms per message; keep whole samples.
                        buf.extend(b);
                        if buf.len() >= 4800 {
                            let cut = buf.len() & !1;
                            let msg = StreamMsg::Pcm {
                                data: boardit_gpio::base64_encode(&buf[..cut]),
                            };
                            buf.drain(..cut);
                            if out.send(msg).is_err() {
                                return;
                            }
                        }
                    } else if frames {
                        buf.extend(b);
                        while let Some(jpeg) = take_jpeg(&mut buf) {
                            let msg = StreamMsg::Frame {
                                jpeg: boardit_gpio::base64_encode(&jpeg),
                            };
                            if out.send(msg).is_err() {
                                return;
                            }
                        }
                    } else {
                        carry.extend(b);
                        let cut = carry.iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
                        if cut > 0 {
                            let data = String::from_utf8_lossy(&carry[..cut]).into_owned();
                            carry.drain(..cut);
                            if out.send(StreamMsg::Text { data }).is_err() {
                                return;
                            }
                        }
                    }
                }
                StreamEvent::Stderr(b) => {
                    let s = String::from_utf8_lossy(&b).into_owned();
                    if !frames && !pcm && !(sudo && s.trim().is_empty()) {
                        let _ = out.send(StreamMsg::Text { data: s.clone() });
                    }
                    err.push_str(&s);
                    if err.len() > 4000 {
                        err.drain(..err.len() - 4000);
                    }
                }
                StreamEvent::Exit(code) => break code,
            }
        };
        if !carry.is_empty() {
            let _ = out.send(StreamMsg::Text {
                data: String::from_utf8_lossy(&carry).into_owned(),
            });
        }
        let error = (code != Some(0)).then(|| {
            if boardit_recipes::needs_password(&err) {
                "sudo_password".to_owned()
            } else {
                err.lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("")
                    .to_owned()
            }
        });
        let _ = out.send(StreamMsg::End { code, error });
    });
    Ok(insert(&conn, handle, Some(writer), None).await)
}

pub(crate) async fn insert(
    conn: &Conn,
    handle: JoinHandle<()>,
    stop: Option<boardit_ssh::ShellWriter>,
    forward: Option<u16>,
) -> u64 {
    let id = conn.tasks.next.fetch_add(1, Ordering::Relaxed) + 1;
    conn.tasks.map.lock().await.insert(
        id,
        Running {
            handle,
            stop,
            forward,
        },
    );
    id
}

/// Feed a running stream's stdin (the microphone into `audio.speak`). `data` is base64.
pub async fn write(state: &AppState, id: u64, task: u64, data: &str) -> UiResult<()> {
    let bytes =
        boardit_gpio::base64_decode(data).ok_or_else(|| UiError::new("bad_params", "base64"))?;
    let conn = state.conns.get(id).await?;
    let map = conn.tasks.map.lock().await;
    let r = map
        .get(&task)
        .ok_or_else(|| UiError::new("gone", "the task has ended"))?;
    match &r.stop {
        Some(w) => Ok(w.write(&bytes).await?),
        None => Err(UiError::new("bad_params", "the task takes no input")),
    }
}

pub async fn stop(state: &AppState, id: u64, task: u64) -> UiResult<()> {
    let conn = state.conns.get(id).await?;
    if let Some(r) = conn.tasks.map.lock().await.remove(&task) {
        if let Some(w) = r.stop {
            w.close().await;
        }
        r.handle.abort();
    }
    Ok(())
}

/// One complete JPEG (FFD8 … FFD9) from the front of `buf`, if there is one.
fn take_jpeg(buf: &mut Vec<u8>) -> Option<Vec<u8>> {
    let start = buf.windows(2).position(|w| w == [0xFF, 0xD8])?;
    let end = buf[start + 2..]
        .windows(2)
        .position(|w| w == [0xFF, 0xD9])
        .map(|i| start + 2 + i + 2)?;
    let jpeg = buf[start..end].to_vec();
    buf.drain(..end);
    Some(jpeg)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum FileMsg {
    Progress { bytes: u64 },
    Done { bytes: u64 },
    Error { message: String },
}

/// Run a streaming recipe and write its output to `path` (backups).
pub async fn to_file(
    state: &AppState,
    id: u64,
    name: &str,
    params: Map<String, Value>,
    password: Option<String>,
    path: std::path::PathBuf,
    out: Channel<FileMsg>,
) -> UiResult<u64> {
    use tokio::io::AsyncWriteExt;
    let r = recipe(state, name)?;
    let conn = state.conns.get(id).await?;
    let mut file = tokio::fs::File::create(&path)
        .await
        .map_err(|e| UiError::new("save", e))?;
    let (mut reader, writer) =
        boardit_recipes::start_stream(&conn.session, r, &params, password.as_deref()).await?;
    writer.eof().await;
    let handle = tokio::spawn(async move {
        let mut bytes = 0u64;
        let mut last = std::time::Instant::now();
        let mut err = String::new();
        let code = loop {
            match reader.next().await {
                StreamEvent::Stdout(b) => {
                    if let Err(e) = file.write_all(&b).await {
                        let _ = out.send(FileMsg::Error {
                            message: e.to_string(),
                        });
                        return;
                    }
                    bytes += b.len() as u64;
                    if last.elapsed() > std::time::Duration::from_millis(300) {
                        last = std::time::Instant::now();
                        let _ = out.send(FileMsg::Progress { bytes });
                    }
                }
                StreamEvent::Stderr(b) => err.push_str(&String::from_utf8_lossy(&b)),
                StreamEvent::Exit(code) => break code,
            }
        };
        let _ = file.flush().await;
        drop(file);
        if code == Some(0) {
            let _ = out.send(FileMsg::Done { bytes });
        } else {
            let _ = tokio::fs::remove_file(&path).await;
            let message = if boardit_recipes::needs_password(&err) {
                "sudo_password".to_owned()
            } else {
                err.trim().lines().last().unwrap_or("failed").to_owned()
            };
            let _ = out.send(FileMsg::Error { message });
        }
    });
    Ok(insert(&conn, handle, None, None).await)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Forward {
    task: u64,
    local_port: u16,
    url: String,
}

/// Forward `127.0.0.1:<random>` on this computer to `127.0.0.1:port` on the board.
pub async fn forward(state: &AppState, id: u64, port: u16) -> UiResult<Forward> {
    let conn = state.conns.get(id).await?;
    for r in conn.tasks.map.lock().await.iter() {
        if r.1.forward == Some(port) && !r.1.handle.is_finished() {
            return Err(UiError::new("forward_exists", "already forwarded"));
        }
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|e| UiError::new("forward", e))?;
    let local_port = listener
        .local_addr()
        .map_err(|e| UiError::new("forward", e))?
        .port();
    let weak = Arc::downgrade(&conn);
    let handle = tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let Some(conn) = weak.upgrade() else { break };
            tokio::spawn(async move {
                match conn.session.open_tcp("127.0.0.1", port).await {
                    Ok(mut ch) => {
                        let _ = tokio::io::copy_bidirectional(&mut sock, &mut ch).await;
                    }
                    Err(e) => tracing::warn!(port, error = %e, "forward channel"),
                }
            });
        }
    });
    let task = insert(&conn, handle, None, Some(port)).await;
    tracing::info!(id, port, local_port, "port forward");
    Ok(Forward {
        task,
        local_port,
        url: format!("http://127.0.0.1:{local_port}/"),
    })
}

/// Open a URL in the default browser (only our own forwards: http://127.0.0.1).
pub fn open_url(url: &str) -> UiResult<()> {
    if !url.starts_with("http://127.0.0.1:") {
        return Err(UiError::new("open", "only local forwards"));
    }
    let r = if cfg!(target_os = "windows") {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    r.map(|_| ()).map_err(|e| UiError::new("open", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_frames_are_cut() {
        let mut buf = vec![1, 2, 0xFF, 0xD8, 9, 9, 0xFF, 0xD9, 0xFF, 0xD8, 7];
        assert_eq!(
            take_jpeg(&mut buf),
            Some(vec![0xFF, 0xD8, 9, 9, 0xFF, 0xD9])
        );
        assert_eq!(take_jpeg(&mut buf), None);
        assert_eq!(buf, vec![0xFF, 0xD8, 7]);
    }
}
