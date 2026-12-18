//! Live SSH connections: one session per tab with a PTY shell, lazily an SFTP
//! channel, and telemetry over exec (stages 3–4).

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use boardit_core::profiles::{Profile, ProfileSource, now_ms};
use boardit_ssh::{
    Auth, HostKeyStatus, Session, SftpSession, ShellEvent, ShellWriter, Target, files,
};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tokio::sync::Mutex;

use crate::AppState;
use crate::error::{UiError, UiResult};

pub struct Conn {
    pub(crate) session: Session,
    pub(crate) writer: ShellWriter,
    /// Terminal output for people watching a shared link.
    pub(crate) tap: tokio::sync::broadcast::Sender<String>,
    /// The last part of the terminal output, for a viewer who joins late.
    pub(crate) scroll: std::sync::Mutex<String>,
    sftp: Mutex<Option<Arc<SftpSession>>>,
    pub(crate) desktop: Mutex<Option<crate::desktop::Bridge>>,
    pub(crate) gpio: Mutex<Option<Arc<crate::gpio::Link>>>,
    pub(crate) tasks: crate::board::Tasks,
    /// The user closed it, or rebooted the board: no "board dropped off" alert.
    pub(crate) closing: std::sync::atomic::AtomicBool,
    /// Profile id or host: picks the tmux session number of the next terminal.
    board_key: String,
    /// The tmux session the terminal runs in, when terminals use tmux.
    pub(crate) tmux: Option<String>,
    pub(crate) title: String,
    pub(crate) profile_id: String,
}

#[derive(Default)]
pub struct Conns {
    map: Mutex<HashMap<u64, Arc<Conn>>>,
    next: AtomicU64,
}

impl Conns {
    pub(crate) async fn get(&self, id: u64) -> UiResult<Arc<Conn>> {
        self.map
            .lock()
            .await
            .get(&id)
            .cloned()
            .ok_or_else(|| UiError::new("closed", "соединение закрыто"))
    }

    /// Every open connection: id, board name, profile id.
    pub(crate) async fn list(&self) -> Vec<(u64, String, String)> {
        let mut v: Vec<_> = self
            .map
            .lock()
            .await
            .iter()
            .map(|(id, c)| (*id, c.title.clone(), c.profile_id.clone()))
            .collect();
        v.sort_by_key(|x| x.0);
        v
    }

    /// Open connections to the same board.
    pub(crate) async fn count_for(&self, key: &str) -> usize {
        self.map
            .lock()
            .await
            .values()
            .filter(|c| c.board_key == key)
            .count()
    }
}

/// What to connect to: a saved profile, or a discovered/typed host.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectRequest {
    pub profile_id: Option<String>,
    pub host: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
    /// Addresses discovery already knows (skips name resolution).
    #[serde(default)]
    pub addrs: Vec<IpAddr>,
    pub mac: Option<String>,
    /// Name for a new profile; defaults to the host.
    pub name: Option<String>,
    /// One-time password login; BoardIt then installs its own key.
    pub password: Option<String>,
    #[serde(default)]
    pub accept_new_host_key: bool,
    pub cols: u32,
    pub rows: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnInfo {
    pub id: u64,
    pub profile_id: String,
    pub title: String,
    pub address: String,
    pub user: String,
    pub host_key: HostKeyStatus,
    pub key_installed: bool,
    pub connect_ms: u64,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TermEvent {
    Data { data: String },
    Exit { code: Option<u32> },
}

/// Decode a byte stream to UTF-8 without splitting characters across chunks.
#[derive(Default)]
struct Utf8Carry(Vec<u8>);

impl Utf8Carry {
    fn push(&mut self, bytes: &[u8]) -> String {
        self.0.extend_from_slice(bytes);
        let valid = match std::str::from_utf8(&self.0) {
            Ok(_) => self.0.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(), // incomplete tail
            Err(_) => self.0.len(),                               // garbage: emit lossy
        };
        let rest = self.0.split_off(valid);
        let out = String::from_utf8_lossy(&self.0).into_owned();
        self.0 = rest;
        out
    }
}

fn target_for(state: &AppState, req: &ConnectRequest) -> UiResult<(Target, Option<Profile>)> {
    let store = state.store.lock().expect("store");
    if let Some(id) = &req.profile_id {
        let p = store
            .get(id)
            .ok_or_else(|| UiError::new("profiles", "профиль не найден"))?;
        let mut t = boardit_ssh::profiles::target_for_profile(p);
        t.addrs.splice(0..0, req.addrs.iter().copied());
        return Ok((t, Some(p.clone())));
    }
    let host = req
        .host
        .clone()
        .ok_or_else(|| UiError::new("input", "не указан адрес"))?;
    let mut t = boardit_ssh::profiles::target_for_input(&store, &host);
    if let Some(u) = req.user.clone().filter(|u| !u.is_empty()) {
        t.user = u;
    }
    if let Some(p) = req.port {
        t.port = p;
    }
    t.addrs = req.addrs.clone();
    let existing = store.find(&host).cloned();
    Ok((t, existing))
}

pub async fn connect(
    state: &AppState,
    req: ConnectRequest,
    on_term: Channel<TermEvent>,
) -> UiResult<ConnInfo> {
    let started = std::time::Instant::now();
    let (mut target, profile) = target_for(state, &req)?;
    if target.addrs.is_empty() && target.host.ends_with(".local") {
        target.addrs =
            boardit_discovery::resolve_local_once(&target.host, Duration::from_secs(3)).await;
    }
    let auth = match req.password.clone().filter(|p| !p.is_empty()) {
        Some(p) => Auth::Password(p),
        None => Auth::Keys,
    };
    let mut policy = state.policy.clone();
    policy.accept_new = req.accept_new_host_key;
    tracing::info!(host = %target.host, user = %target.user, "connecting");
    let session =
        Session::connect(&target, auth, &policy, std::slice::from_ref(&state.own_key)).await?;

    // After a password login, install BoardIt's key so the next connect is one click.
    let mut key_installed = false;
    if req.password.as_deref().is_some_and(|p| !p.is_empty()) {
        let public = boardit_ssh::keygen::ensure_key(&state.data_dir, "boardit")?;
        session.install_public_key(&public).await?;
        key_installed = true;
    }

    // A tmux session per terminal of this board: boardit-1 for the first one, and so
    // on, so reconnecting after a drop or a restart of BoardIt returns to the same one.
    let board_key = req
        .profile_id
        .clone()
        .unwrap_or_else(|| target.host.clone());
    let tmux_name = if boardit_core::settings::Settings::load(&state.data_dir).terminal_tmux {
        let n = state.conns.count_for(&board_key).await + 1;
        Some(format!("boardit-{n}"))
    } else {
        None
    };
    let tmux_cmd = tmux_name.as_deref().map(boardit_ssh::tmux_command);
    let shell = session
        .open_shell(req.cols.max(20), req.rows.max(5), tmux_cmd.as_deref())
        .await?;
    let (mut reader, writer) = shell.split();
    let address = session.addr.ip().to_string();

    // Remember the board: update the profile or create one for a discovered host.
    let profile_id = {
        let mut store = state.store.lock().expect("store");
        let mut p = profile.unwrap_or_else(|| {
            let mut p = Profile::new(
                req.name.clone().unwrap_or_else(|| target.host.clone()),
                target.host.clone(),
                target.user.clone(),
            );
            p.port = target.port;
            p.source = ProfileSource::Discovered;
            p
        });
        p.last_address = Some(session.addr.ip());
        p.last_connected_ms = Some(now_ms());
        if let Some(mac) = req.mac.as_deref().and_then(|m| m.parse().ok()) {
            p.mac = Some(mac);
        }
        if p.source != ProfileSource::SshConfig {
            p.user = target.user.clone();
        }
        let id = p.id.clone();
        let title = p.name.clone();
        store.upsert(p);
        if let Err(e) = store.save() {
            tracing::warn!("saving profiles: {e}");
        }
        (id, title)
    };

    let conn = Arc::new(Conn {
        session,
        writer,
        tap: tokio::sync::broadcast::channel(256).0,
        scroll: Default::default(),
        sftp: Mutex::new(None),
        desktop: Mutex::new(None),
        gpio: Mutex::new(None),
        tasks: Default::default(),
        closing: Default::default(),
        board_key,
        tmux: tmux_name,
        title: profile_id.1.clone(),
        profile_id: profile_id.0.clone(),
    });
    let id = state.conns.next.fetch_add(1, Ordering::Relaxed) + 1;
    state.conns.map.lock().await.insert(id, conn.clone());

    let tapped = conn.clone();
    tokio::spawn(async move {
        let mut carry = Utf8Carry::default();
        loop {
            match reader.next().await {
                ShellEvent::Output(bytes) => {
                    let data = carry.push(&bytes);
                    if data.is_empty() {
                        continue;
                    }
                    if tapped.tap.receiver_count() > 0 {
                        let _ = tapped.tap.send(data.clone());
                    }
                    {
                        let mut sc = tapped.scroll.lock().expect("scroll");
                        sc.push_str(&data);
                        if sc.len() > 65_536 {
                            let mut cut = sc.len() - 65_536;
                            while !sc.is_char_boundary(cut) {
                                cut += 1;
                            }
                            sc.drain(..cut);
                        }
                    }
                    if on_term.send(TermEvent::Data { data }).is_err() {
                        break;
                    }
                }
                ShellEvent::Exit(code) => {
                    let _ = on_term.send(TermEvent::Exit { code });
                    break;
                }
            }
        }
    });

    let user = conn.session.user.clone();
    let connect_ms = started.elapsed().as_millis() as u64;
    tracing::info!(id, %address, connect_ms, "connected");
    Ok(ConnInfo {
        id,
        profile_id: profile_id.0,
        title: profile_id.1,
        address,
        user,
        host_key: conn.session.host_key.clone(),
        key_installed,
        connect_ms,
    })
}

pub async fn write(state: &AppState, id: u64, data: String) -> UiResult<()> {
    Ok(state
        .conns
        .get(id)
        .await?
        .writer
        .write(data.as_bytes())
        .await?)
}

pub async fn resize(state: &AppState, id: u64, cols: u32, rows: u32) -> UiResult<()> {
    Ok(state.conns.get(id).await?.writer.resize(cols, rows).await?)
}

pub async fn disconnect(state: &AppState, id: u64) {
    if let Some(c) = state.conns.map.lock().await.remove(&id) {
        c.closing.store(true, Ordering::Relaxed);
        crate::desktop::stop(&c).await;
        crate::gpio::stop(&c).await;
        c.tasks.stop_all().await;
        c.writer.close().await;
        c.session.close().await;
    }
}

pub async fn telemetry(state: &AppState, id: u64) -> UiResult<boardit_telemetry::Telemetry> {
    let c = state.conns.get(id).await?;
    let out = c.session.exec(boardit_telemetry::SCRIPT).await?;
    let t = boardit_telemetry::parse(&out.stdout);
    // Remember what the board is, for its icon and model in the list of boards.
    if let Some(board) = &t.board {
        let mut store = state.store.lock().expect("store");
        if let Some(p) = store.profiles.iter_mut().find(|p| p.id == c.profile_id)
            && p.board.as_ref() != Some(board)
        {
            p.board = Some(board.clone());
            if let Err(e) = store.save() {
                tracing::warn!("saving the board profile: {e}");
            }
        }
    }
    Ok(t)
}

pub(crate) async fn sftp(state: &AppState, id: u64) -> UiResult<Arc<SftpSession>> {
    let c = state.conns.get(id).await?;
    let mut slot = c.sftp.lock().await;
    if let Some(s) = slot.as_ref() {
        return Ok(s.clone());
    }
    let s = Arc::new(c.session.sftp().await?);
    *slot = Some(s.clone());
    Ok(s)
}

pub async fn files_home(state: &AppState, id: u64) -> UiResult<String> {
    Ok(files::home(&*sftp(state, id).await?).await?)
}

pub async fn files_list(
    state: &AppState,
    id: u64,
    path: String,
) -> UiResult<Vec<files::FileEntry>> {
    Ok(files::list(&*sftp(state, id).await?, &path).await?)
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

/// Throttle progress events to ~10 per second.
fn throttled(ch: Channel<Progress>) -> impl FnMut(u64, u64) {
    let mut last = std::time::Instant::now() - Duration::from_secs(1);
    move |done, total| {
        if done == total || last.elapsed() > Duration::from_millis(100) {
            last = std::time::Instant::now();
            let _ = ch.send(Progress { done, total });
        }
    }
}

pub async fn files_download(
    state: &AppState,
    id: u64,
    remote: String,
    local: PathBuf,
    on_progress: Channel<Progress>,
) -> UiResult<u64> {
    Ok(files::download(
        &*sftp(state, id).await?,
        &remote,
        &local,
        throttled(on_progress),
    )
    .await?)
}

pub async fn files_read_text(state: &AppState, id: u64, path: String) -> UiResult<String> {
    Ok(files::read_text(&*sftp(state, id).await?, &path).await?)
}

pub async fn files_write_text(
    state: &AppState,
    id: u64,
    path: String,
    text: String,
) -> UiResult<()> {
    Ok(files::write_text(&*sftp(state, id).await?, &path, &text).await?)
}

pub async fn files_upload(
    state: &AppState,
    id: u64,
    local: PathBuf,
    remote: String,
    on_progress: Channel<Progress>,
) -> UiResult<u64> {
    Ok(files::upload(
        &*sftp(state, id).await?,
        &local,
        &remote,
        throttled(on_progress),
    )
    .await?)
}

pub async fn files_mkdir(state: &AppState, id: u64, path: String) -> UiResult<()> {
    Ok(files::mkdir(&*sftp(state, id).await?, &path).await?)
}

pub async fn files_remove(state: &AppState, id: u64, path: String) -> UiResult<()> {
    Ok(files::remove(&*sftp(state, id).await?, &path).await?)
}

pub async fn files_rename(state: &AppState, id: u64, from: String, to: String) -> UiResult<()> {
    Ok(files::rename(&*sftp(state, id).await?, &from, &to).await?)
}

/// A folder on the board to put dropped files in: the terminal's current folder
/// (known when it runs in tmux; home otherwise) or the desktop folder.
pub async fn drop_dir(state: &AppState, id: u64, kind: &str) -> UiResult<String> {
    let c = state.conns.get(id).await?;
    let cmd = match (kind, &c.tmux) {
        ("cwd", Some(t)) => format!(
            "tmux display-message -p -t {t} '#{{pane_current_path}}' 2>/dev/null || printf '%s\\n' \"$HOME\""
        ),
        ("desktop", _) => "d=$(xdg-user-dir DESKTOP 2>/dev/null); [ -d \"$d\" ] || d=\"$HOME/Desktop\"; mkdir -p \"$d\" && printf '%s\\n' \"$d\"".into(),
        _ => "printf '%s\\n' \"$HOME\"".into(),
    };
    let out = c.session.exec(&cmd).await?;
    let dir = out.stdout.lines().next().unwrap_or("").trim().to_owned();
    if dir.is_empty() {
        return Err(UiError::new("failed", "не удалось узнать папку на плате"));
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::Utf8Carry;

    #[test]
    fn utf8_split_across_chunks() {
        let text = "плата ✓";
        let bytes = text.as_bytes();
        let mut c = Utf8Carry::default();
        let mut out = String::new();
        for b in bytes {
            out += &c.push(std::slice::from_ref(b));
        }
        assert_eq!(out, text);
    }
}
