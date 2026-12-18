//! GPIO of a connected board: the helper from `boardit_gpio` runs over this
//! connection's SSH and speaks JSON lines. Requests that drive a line pass
//! only after the user unlocked control for this connection.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use boardit_gpio::protocol::{self, Request};
use boardit_ssh::{ShellWriter, StreamEvent};
use serde_json::{Value, json};
use tauri::ipc::Channel;
use tokio::sync::{Mutex, oneshot};
use tokio::task::JoinHandle;

use crate::AppState;
use crate::conn::Conn;
use crate::error::{UiError, UiResult};

pub struct Link {
    writer: ShellWriter,
    pending: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
    next: AtomicU64,
    alive: Arc<AtomicBool>,
    /// The user allowed driving lines on this connection.
    pub(crate) unlocked: AtomicBool,
    /// Where events go; replaced when a GPIO view (re)opens.
    events: Arc<std::sync::Mutex<Option<Channel<Value>>>>,
    hello: Value,
    tasks: Vec<JoinHandle<()>>,
}

impl Link {
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub async fn call(&self, req: &Request) -> UiResult<Value> {
        if req.drives() && !self.unlocked.load(Ordering::Relaxed) {
            return Ok(json!({"ok": false, "error": "locked_ui"}));
        }
        self.raw(req).await
    }

    async fn raw(&self, req: &Request) -> UiResult<Value> {
        if !self.is_alive() {
            return Err(UiError::new(
                "gpio_gone",
                "помощник GPIO на плате завершился",
            ));
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        self.writer
            .write(protocol::encode(id, req).as_bytes())
            .await?;
        let wait = if matches!(req, Request::Capture { .. }) {
            15
        } else {
            8
        };
        match tokio::time::timeout(Duration::from_secs(wait), rx).await {
            Ok(Ok(v)) => Ok(v),
            _ => {
                self.pending.lock().await.remove(&id);
                Err(UiError::new("gpio_timeout", "плата не ответила"))
            }
        }
    }

    async fn shutdown(&self) {
        let _ = self.raw(&Request::ReleaseAll).await;
        self.writer.close().await;
        for t in &self.tasks {
            t.abort();
        }
        self.alive.store(false, Ordering::Relaxed);
    }
}

/// Start (or reuse) the helper for connection `id`; returns its hello message.
pub async fn open(state: &AppState, id: u64, on_event: Channel<Value>) -> UiResult<Value> {
    let conn = state.conns.get(id).await?;
    let link = ensure(state, &conn).await?;
    *link.events.lock().expect("events lock") = Some(on_event);
    let state = link.raw(&Request::State).await?;
    Ok(json!({
        "hello": link.hello,
        "state": state.get("state").cloned().unwrap_or(Value::Null),
        "unlocked": link.unlocked.load(Ordering::Relaxed),
    }))
}

/// Name of the document that keeps the pin map of a saved board.
pub fn map_doc(profile_id: &str) -> String {
    format!("gpio-map-{}", profile_id.to_ascii_lowercase())
}

/// How to start the helper on this board: a Raspberry Pi (or a board not probed yet) as
/// before; a Pi-compatible header only with the user's pin map.
fn launch_for(state: &AppState, conn: &Conn) -> UiResult<String> {
    use boardit_core::board::GpioLayout;
    let board = state
        .store
        .lock()
        .expect("store")
        .profiles
        .iter()
        .find(|p| p.id == conn.profile_id)
        .and_then(|p| p.board.clone());
    match board.map(|b| b.capabilities.gpio) {
        None | Some(Some(GpioLayout::PiRp1 | GpioLayout::PiBcm)) => {
            Ok(boardit_gpio::launch_command())
        }
        Some(Some(GpioLayout::PiCompatible)) => {
            let doc = boardit_core::docs::load(&state.data_dir, &map_doc(&conn.profile_id));
            let map: boardit_gpio::header::PinMap = serde_json::from_value(doc).unwrap_or_default();
            if map.lines.is_empty() {
                return Err(UiError::new(
                    "gpio_map_needed",
                    "укажите, какие линии gpiochip выведены на пины разъёма",
                ));
            }
            map.validate()
                .map_err(|e| UiError::new("gpio_map_bad", e))?;
            Ok(boardit_gpio::launch_command_with(Some(&map)))
        }
        Some(_) => Err(UiError::new(
            "gpio_none",
            "у этой платы нет разъёма GPIO, с которым работает BoardIt",
        )),
    }
}

pub(crate) async fn ensure(state: &AppState, conn: &Conn) -> UiResult<Arc<Link>> {
    let mut slot = conn.gpio.lock().await;
    if let Some(l) = slot.as_ref()
        && l.is_alive()
    {
        return Ok(l.clone());
    }
    let launch = launch_for(state, conn)?;
    let (mut reader, writer) = conn.session.exec_stream(&launch).await?;
    // Wait for the hello line.
    let mut buf = Vec::<u8>::new();
    let hello = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match reader.next().await {
                StreamEvent::Stdout(b) => {
                    buf.extend_from_slice(&b);
                    if let Some(pos) = buf.iter().position(|&c| c == b'\n') {
                        let line: Vec<u8> = buf.drain(..=pos).collect();
                        return serde_json::from_slice::<Value>(&line).ok();
                    }
                }
                StreamEvent::Stderr(e) => {
                    tracing::warn!(stderr = %String::from_utf8_lossy(&e), "gpio helper");
                }
                StreamEvent::Exit(_) => return None,
            }
        }
    })
    .await
    .ok()
    .flatten()
    .filter(|v| v["t"] == "hello")
    .ok_or_else(|| {
        UiError::new(
            "gpio_start",
            "не удалось запустить помощник GPIO (нужен python3 на плате)",
        )
    })?;

    let alive = Arc::new(AtomicBool::new(true));
    let events: Arc<std::sync::Mutex<Option<Channel<Value>>>> = Arc::default();
    let link = Arc::new_cyclic(|weak: &std::sync::Weak<Link>| {
        let weak_r = weak.clone();
        let alive_r = alive.clone();
        let events_r = events.clone();
        let mut buf = buf;
        let reader_task = tokio::spawn(async move {
            loop {
                let ev = reader.next().await;
                match ev {
                    StreamEvent::Stdout(b) => {
                        buf.extend_from_slice(&b);
                        while let Some(pos) = buf.iter().position(|&c| c == b'\n') {
                            let line: Vec<u8> = buf.drain(..=pos).collect();
                            let Ok(v) = serde_json::from_slice::<Value>(&line) else {
                                continue;
                            };
                            if v["t"] == "reply" {
                                if let (Some(id), Some(l)) = (v["id"].as_u64(), weak_r.upgrade())
                                    && let Some(tx) = l.pending.lock().await.remove(&id)
                                {
                                    let _ = tx.send(v);
                                }
                            } else if let Some(ch) = events_r.lock().expect("events lock").as_ref()
                            {
                                let _ = ch.send(v);
                            }
                        }
                    }
                    StreamEvent::Stderr(e) => {
                        tracing::warn!(stderr = %String::from_utf8_lossy(&e), "gpio helper");
                    }
                    StreamEvent::Exit(code) => {
                        tracing::info!(?code, "gpio helper exited");
                        break;
                    }
                }
            }
            alive_r.store(false, Ordering::Relaxed);
            if let Some(ch) = events_r.lock().expect("events lock").as_ref() {
                let _ = ch.send(json!({"t": "gone"}));
            }
        });
        // Keeps the helper's watchdog fed while this app is connected.
        let weak_p = weak.clone();
        let pinger = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let Some(l) = weak_p.upgrade() else { break };
                if !l.is_alive() {
                    break;
                }
                let _ = l.raw(&Request::Ping).await;
            }
        });
        Link {
            writer,
            pending: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
            alive,
            unlocked: AtomicBool::new(false),
            events,
            hello,
            tasks: vec![reader_task, pinger],
        }
    });
    tracing::info!("gpio helper started");
    *slot = Some(link.clone());
    Ok(link)
}

pub async fn stop(conn: &Conn) {
    if let Some(l) = conn.gpio.lock().await.take() {
        l.shutdown().await;
    }
}

pub async fn call(state: &AppState, id: u64, request: Request) -> UiResult<Value> {
    let conn = state.conns.get(id).await?;
    let link = ensure(state, &conn).await?;
    link.call(&request).await
}

pub async fn unlock(state: &AppState, id: u64, on: bool) -> UiResult<()> {
    let conn = state.conns.get(id).await?;
    let link = ensure(state, &conn).await?;
    link.unlocked.store(on, Ordering::Relaxed);
    if !on {
        link.raw(&Request::ReleaseAll).await?;
    }
    Ok(())
}

/// Logic capture as a VCD file text.
pub fn vcd(capture: &Value) -> String {
    let initial: BTreeMap<u8, u8> = capture["initial"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_u64()? as u8)))
                .collect()
        })
        .unwrap_or_default();
    let events: Vec<(u64, u8, u8)> = capture["events"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| Some((e[0].as_u64()?, e[1].as_u64()? as u8, e[2].as_u64()? as u8)))
                .collect()
        })
        .unwrap_or_default();
    let start = events.first().map(|e| e.0).unwrap_or(0);
    boardit_gpio::vcd::export(&initial, &events, start)
}

// ---------- Virtual board ----------
//
// A pseudo connection id the GPIO view uses for the board without hardware:
// requests go to `boardit_gpio::virtual_board` in this process.

/// Fits a JS number exactly; real connection ids count up from 1.
pub const VIRTUAL: u64 = 1 << 50;

struct Virt {
    board: boardit_gpio::virtual_board::VirtualBoard,
    unlocked: bool,
    events: Option<Channel<Value>>,
    ticker: Option<JoinHandle<()>>,
}

fn virt() -> &'static std::sync::Mutex<Virt> {
    static V: std::sync::OnceLock<std::sync::Mutex<Virt>> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        std::sync::Mutex::new(Virt {
            board: Default::default(),
            unlocked: false,
            events: None,
            ticker: None,
        })
    })
}

fn flush_events(v: &mut Virt) {
    let ev = v.board.take_events();
    if let Some(ch) = &v.events {
        for e in ev {
            let _ = ch.send(e);
        }
    }
}

pub fn virtual_open(on_event: Channel<Value>) -> Value {
    let mut v = virt().lock().expect("virtual board");
    v.events = Some(on_event);
    if v.ticker.is_none() {
        v.ticker = Some(tokio::spawn(async {
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
                flush_events(&mut virt().lock().expect("virtual board"));
            }
        }));
    }
    json!({
        "hello": {"t": "hello", "virtual": true},
        "state": v.board.state(),
        "unlocked": v.unlocked,
    })
}

pub async fn virtual_call(req: &Request) -> Value {
    // A capture records presses made while it runs, like the helper does.
    if let Request::Capture { pins, ms } = req {
        let ms = (*ms).clamp(10, 10_000);
        virt()
            .lock()
            .expect("virtual board")
            .board
            .start_capture(pins);
        tokio::time::sleep(Duration::from_millis(u64::from(ms))).await;
        return virt()
            .lock()
            .expect("virtual board")
            .board
            .finish_capture(ms);
    }
    let mut v = virt().lock().expect("virtual board");
    if req.drives() && !v.unlocked {
        return json!({"ok": false, "error": "locked_ui"});
    }
    let r = v.board.handle(req);
    flush_events(&mut v);
    r
}

pub fn virtual_unlock(on: bool) {
    let mut v = virt().lock().expect("virtual board");
    v.unlocked = on;
    if !on {
        v.board.handle(&Request::ReleaseAll);
        flush_events(&mut v);
    }
}

pub fn virtual_close() {
    let mut v = virt().lock().expect("virtual board");
    v.board.handle(&Request::ReleaseAll);
    v.events = None;
    if let Some(t) = v.ticker.take() {
        t.abort();
    }
}

/// Wire parts to the virtual board, press a part, read what is lit.
pub fn virtual_parts(parts: Vec<boardit_gpio::wiring::Part>) {
    let mut v = virt().lock().expect("virtual board");
    v.board.set_parts(parts);
    flush_events(&mut v);
}

pub fn virtual_press(part: &str, down: bool) -> BTreeMap<String, f64> {
    let mut v = virt().lock().expect("virtual board");
    v.board.press(part, down);
    flush_events(&mut v);
    v.board.outputs()
}

pub fn virtual_outputs() -> BTreeMap<String, f64> {
    virt().lock().expect("virtual board").board.outputs()
}
