//! Tauri shell: exposes the core crates to the React UI as commands and channels.

mod conn;
mod desktop;
mod error;
mod shell;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use boardit_core::profiles::{Profile, ProfileStore};
use boardit_core::{Device, DeviceId};
use boardit_discovery::{Config, Discovery, Event};
use boardit_provision::{BoardSettings, bootfs, disks, images};
use boardit_ssh::HostKeyPolicy;
use serde::Serialize;
use tauri::State;
use tauri::ipc::Channel;

use conn::{ConnInfo, ConnectRequest, Conns, Progress, TermEvent};
use error::{UiError, UiResult};

pub struct AppState {
    data_dir: PathBuf,
    shell: shell::Shell,
    policy: HostKeyPolicy,
    own_key: PathBuf,
    store: Mutex<ProfileStore>,
    conns: Conns,
    discovery: tokio::sync::Mutex<Option<Discovery>>,
    /// Where discovery events go; replaced when the UI reloads.
    disc_channel: Arc<Mutex<Option<Channel<DiscEvent>>>>,
    devices: Arc<Mutex<Vec<(String, Device)>>>,
    cancel: Arc<AtomicBool>,
}

// ---------- discovery (stage 2) ----------

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum DiscEvent {
    Upsert { key: String, device: Box<Device> },
    Lost { key: String },
    ScanDone,
}

fn device_key(id: &DeviceId) -> String {
    match id {
        DeviceId::Mac(m) => m.to_string(),
        DeviceId::Host(h) => h.clone(),
    }
}

fn discovery_hostnames(store: &ProfileStore) -> Vec<String> {
    let mut names: Vec<String> = boardit_discovery::DEFAULT_HOSTNAMES
        .iter()
        .map(|s| s.to_string())
        .collect();
    for p in &store.profiles {
        if p.host.ends_with(".local") && !names.contains(&p.host) {
            names.push(p.host.clone());
        }
    }
    names
}

/// Start (or re-attach to) background discovery. Sends the current device list first.
#[tauri::command]
async fn discovery_start(state: State<'_, AppState>, on_event: Channel<DiscEvent>) -> UiResult<()> {
    for (key, device) in state.devices.lock().expect("devices").iter() {
        let _ = on_event.send(DiscEvent::Upsert {
            key: key.clone(),
            device: Box::new(device.clone()),
        });
    }
    *state.disc_channel.lock().expect("channel") = Some(on_event);

    let mut slot = state.discovery.lock().await;
    if slot.is_some() {
        return Ok(());
    }
    let hostnames = discovery_hostnames(&state.store.lock().expect("store"));
    let (disc, mut rx) = Discovery::start(Config {
        hostnames,
        ..Config::default()
    });
    *slot = Some(disc);
    let channel = state.disc_channel.clone();
    let devices = state.devices.clone();
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            let msg = match ev {
                Event::Upsert(d) => {
                    let key = device_key(&d.id);
                    let mut list = devices.lock().expect("devices");
                    match list.iter_mut().find(|(k, _)| *k == key) {
                        Some(slot) => slot.1 = d.clone(),
                        None => list.push((key.clone(), d.clone())),
                    }
                    DiscEvent::Upsert {
                        key,
                        device: Box::new(d),
                    }
                }
                Event::Lost(id) => {
                    let key = device_key(&id);
                    devices.lock().expect("devices").retain(|(k, _)| *k != key);
                    DiscEvent::Lost { key }
                }
                Event::ScanDone => DiscEvent::ScanDone,
            };
            if let Some(ch) = channel.lock().expect("channel").as_ref() {
                let _ = ch.send(msg);
            }
        }
    });
    Ok(())
}

#[tauri::command]
async fn discovery_rescan(state: State<'_, AppState>) -> UiResult<()> {
    if let Some(d) = state.discovery.lock().await.as_ref() {
        d.rescan();
    }
    Ok(())
}

// ---------- profiles ----------

#[tauri::command]
fn profiles_list(state: State<'_, AppState>) -> Vec<Profile> {
    state.store.lock().expect("store").profiles.clone()
}

#[tauri::command]
async fn profile_save(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    profile: Profile,
) -> UiResult<()> {
    {
        let mut store = state.store.lock().expect("store");
        store.upsert(profile);
        store.save()?;
    }
    if let Some(d) = state.discovery.lock().await.as_ref() {
        d.set_hostnames(discovery_hostnames(&state.store.lock().expect("store")));
    }
    shell::tray::refresh(&app);
    Ok(())
}

#[tauri::command]
fn profile_delete(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> UiResult<()> {
    {
        let mut store = state.store.lock().expect("store");
        store.remove(&id);
        store.save()?;
    }
    shell::tray::refresh(&app);
    Ok(())
}

// ---------- connections, terminal, files, telemetry (stages 3–4) ----------

#[tauri::command]
async fn connect(
    state: State<'_, AppState>,
    req: ConnectRequest,
    on_term: Channel<TermEvent>,
) -> UiResult<ConnInfo> {
    conn::connect(&state, req, on_term).await
}

#[tauri::command]
async fn term_write(state: State<'_, AppState>, id: u64, data: String) -> UiResult<()> {
    conn::write(&state, id, data).await
}

#[tauri::command]
async fn term_resize(state: State<'_, AppState>, id: u64, cols: u32, rows: u32) -> UiResult<()> {
    conn::resize(&state, id, cols, rows).await
}

#[tauri::command]
async fn disconnect(state: State<'_, AppState>, id: u64) -> UiResult<()> {
    conn::disconnect(&state, id).await;
    Ok(())
}

#[tauri::command]
async fn telemetry(state: State<'_, AppState>, id: u64) -> UiResult<boardit_telemetry::Telemetry> {
    conn::telemetry(&state, id).await
}

#[tauri::command]
async fn files_home(state: State<'_, AppState>, id: u64) -> UiResult<String> {
    conn::files_home(&state, id).await
}

#[tauri::command]
async fn files_list(
    state: State<'_, AppState>,
    id: u64,
    path: String,
) -> UiResult<Vec<boardit_ssh::files::FileEntry>> {
    conn::files_list(&state, id, path).await
}

#[tauri::command]
async fn files_download(
    state: State<'_, AppState>,
    id: u64,
    remote: String,
    local: PathBuf,
    on_progress: Channel<Progress>,
) -> UiResult<u64> {
    conn::files_download(&state, id, remote, local, on_progress).await
}

#[tauri::command]
async fn files_upload(
    state: State<'_, AppState>,
    id: u64,
    local: PathBuf,
    remote: String,
    on_progress: Channel<Progress>,
) -> UiResult<u64> {
    conn::files_upload(&state, id, local, remote, on_progress).await
}

#[tauri::command]
async fn files_mkdir(state: State<'_, AppState>, id: u64, path: String) -> UiResult<()> {
    conn::files_mkdir(&state, id, path).await
}

#[tauri::command]
async fn files_remove(state: State<'_, AppState>, id: u64, path: String) -> UiResult<()> {
    conn::files_remove(&state, id, path).await
}

#[tauri::command]
async fn files_rename(
    state: State<'_, AppState>,
    id: u64,
    from: String,
    to: String,
) -> UiResult<()> {
    conn::files_rename(&state, id, from, to).await
}

// ---------- diagnostics (stage 5) ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagResult {
    report: boardit_diag::Report,
    text: String,
    text_masked: String,
}

#[tauri::command]
async fn desktop_start(state: State<'_, AppState>, id: u64) -> UiResult<desktop::DesktopInfo> {
    desktop::start(&state, id).await
}

#[tauri::command]
async fn desktop_stop(state: State<'_, AppState>, id: u64) -> UiResult<()> {
    if let Ok(c) = state.conns.get(id).await {
        desktop::stop(&c).await;
    }
    Ok(())
}

#[tauri::command]
async fn diag_run(state: State<'_, AppState>, input: String) -> UiResult<DiagResult> {
    let target = {
        let store = state.store.lock().expect("store");
        boardit_ssh::profiles::target_for_input(&store, &input)
    };
    let report = boardit_diag::run(
        &input,
        boardit_diag::GatherOptions {
            target,
            policy: state.policy.clone(),
            extra_keys: vec![state.own_key.clone()],
            try_auth: true,
        },
    )
    .await;
    Ok(DiagResult {
        text: boardit_diag::render_text(&report, false),
        text_masked: boardit_diag::render_text(&report, true),
        report,
    })
}

// ---------- new board (stage 6) ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProvisionDefaults {
    public_key: String,
    username: String,
}

#[tauri::command]
fn provision_defaults(state: State<'_, AppState>) -> UiResult<ProvisionDefaults> {
    let public_key = boardit_ssh::keygen::ensure_key(&state.data_dir, "boardit")?;
    let username = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "pi".into())
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>();
    let username = if username.starts_with(|c: char| c.is_ascii_lowercase()) {
        username
    } else {
        "pi".into()
    };
    Ok(ProvisionDefaults {
        public_key,
        username,
    })
}

#[tauri::command]
async fn provision_images(device: String) -> UiResult<Vec<images::OsImage>> {
    let all = images::fetch_catalog().await?;
    Ok(images::for_device(&all, &device)
        .into_iter()
        .cloned()
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiskView {
    #[serde(flatten)]
    disk: disks::Disk,
    refusal: Option<&'static str>,
    token: String,
}

#[tauri::command]
async fn provision_disks() -> UiResult<Vec<DiskView>> {
    Ok(disks::list()
        .await?
        .into_iter()
        .map(|d| DiskView {
            refusal: d.refusal(),
            token: d.confirm_token(),
            disk: d,
        })
        .collect())
}

#[tauri::command]
fn provision_bootfs() -> Vec<bootfs::Bootfs> {
    bootfs::find_mounted()
}

#[tauri::command]
fn provision_configure(dir: PathBuf, settings: BoardSettings) -> UiResult<bootfs::Bootfs> {
    Ok(boardit_provision::configure_bootfs(&dir, &settings)?)
}

#[derive(Clone, Serialize)]
struct PhaseProgress {
    phase: String,
    done: u64,
    total: u64,
}

fn phase_sender(ch: Channel<PhaseProgress>) -> impl Fn(&str, u64, u64) + Send + Sync + 'static {
    let last = Mutex::new(std::time::Instant::now() - Duration::from_secs(1));
    move |phase, done, total| {
        let mut l = last.lock().expect("progress");
        if done == total || l.elapsed() > Duration::from_millis(200) {
            *l = std::time::Instant::now();
            let _ = ch.send(PhaseProgress {
                phase: phase.into(),
                done,
                total,
            });
        }
    }
}

#[tauri::command]
async fn provision_download(
    state: State<'_, AppState>,
    image: images::OsImage,
    on_progress: Channel<PhaseProgress>,
) -> UiResult<PathBuf> {
    state.cancel.store(false, Ordering::Relaxed);
    let send = phase_sender(on_progress);
    Ok(images::ensure_image(
        &image,
        &state.data_dir.join("images"),
        |p, d, t| send(p, d, t),
        &state.cancel,
    )
    .await?)
}

#[tauri::command]
async fn provision_flash(
    state: State<'_, AppState>,
    token: String,
    image_path: PathBuf,
    on_progress: Channel<PhaseProgress>,
) -> UiResult<()> {
    state.cancel.store(false, Ordering::Relaxed);
    Ok(disks::write_image(
        &token,
        &image_path,
        phase_sender(on_progress),
        state.cancel.clone(),
    )
    .await?)
}

#[tauri::command]
fn provision_cancel(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::Relaxed);
}

/// Wait for a freshly provisioned board to show up (first boot takes 1–3 minutes).
#[tauri::command]
async fn provision_wait(
    state: State<'_, AppState>,
    hostname: String,
    timeout_s: u64,
) -> UiResult<Option<Device>> {
    state.cancel.store(false, Ordering::Relaxed);
    let want = hostname.trim_end_matches(".local").to_lowercase();
    let deadline = std::time::Instant::now() + Duration::from_secs(timeout_s);
    while std::time::Instant::now() < deadline {
        if state.cancel.load(Ordering::Relaxed) {
            return Err(UiError::new("cancelled", "отменено"));
        }
        let found = boardit_discovery::scan_for(
            Config {
                hostnames: vec![format!("{want}.local")],
                sweep: false,
                ..Config::default()
            },
            Duration::from_secs(8),
        )
        .await;
        if let Some(d) = found.into_iter().find(|d| {
            d.hostname
                .as_deref()
                .map(|h| h.trim_end_matches(".local").to_lowercase())
                == Some(want.clone())
                && d.ssh == boardit_core::SshStatus::Available
        }) {
            return Ok(Some(d));
        }
    }
    Ok(None)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let log_dir = boardit_core::paths::log_dir();
    let _log = boardit_core::logging::init("boardit", log_dir.as_deref(), "info");
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "BoardIt starting");

    let data_dir =
        boardit_core::paths::data_dir().unwrap_or_else(|| std::env::temp_dir().join("BoardIt"));
    let mut store = ProfileStore::load(&data_dir).unwrap_or_else(|e| {
        tracing::error!("profiles: {e}; starting empty");
        ProfileStore::empty(&data_dir)
    });
    let imported = boardit_ssh::profiles::import_ssh_config(&mut store);
    if imported > 0 {
        tracing::info!(imported, "imported hosts from ~/.ssh/config");
        if let Err(e) = store.save() {
            tracing::warn!("saving profiles: {e}");
        }
    }
    let state = AppState {
        policy: HostKeyPolicy::standard(&data_dir, false),
        own_key: boardit_ssh::keygen::key_path(&data_dir),
        shell: shell::Shell::load(data_dir.clone()),
        data_dir,
        store: Mutex::new(store),
        conns: Conns::default(),
        discovery: tokio::sync::Mutex::new(None),
        disc_channel: Arc::new(Mutex::new(None)),
        devices: Arc::new(Mutex::new(Vec::new())),
        cancel: Arc::new(AtomicBool::new(false)),
    };

    tauri::Builder::default()
        // Has to be the first plugin: a second copy hands over to the running one and exits.
        .plugin(tauri_plugin_single_instance::init(
            |app, arguments, _cwd| {
                shell::second_instance(app, &arguments);
            },
        ))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![shell::AUTOSTART_FLAG]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(state)
        .setup(|app| {
            shell::setup(app.handle());
            Ok(())
        })
        .on_window_event(shell::window::on_event)
        .invoke_handler(tauri::generate_handler![
            shell::app_info,
            shell::settings_get,
            shell::settings_set,
            shell::zoom_step,
            shell::changelog,
            shell::reveal_logs,
            shell::reveal_data,
            shell::app_quit,
            discovery_start,
            discovery_rescan,
            profiles_list,
            profile_save,
            profile_delete,
            connect,
            term_write,
            term_resize,
            disconnect,
            telemetry,
            files_home,
            files_list,
            files_download,
            files_upload,
            files_mkdir,
            files_remove,
            files_rename,
            desktop_start,
            desktop_stop,
            diag_run,
            provision_defaults,
            provision_images,
            provision_disks,
            provision_bootfs,
            provision_configure,
            provision_download,
            provision_flash,
            provision_cancel,
            provision_wait,
        ])
        .run(tauri::generate_context!())
        .expect("error while running BoardIt");
}
