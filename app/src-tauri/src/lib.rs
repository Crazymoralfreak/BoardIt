//! Tauri shell: exposes the core crates to the React UI as commands and channels.

mod agents;
mod assistant;
mod board;
mod build;
mod conn;
mod desktop;
mod error;
mod esp;
mod gpio;
mod gpio_api;
mod integrations;
mod monitor;
mod nettools;
mod notify;
mod serial;
mod share;
mod shell;
mod smoke;
mod support;
mod sync;
mod system;
mod update;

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
use tauri::ipc::Channel;
use tauri::{Manager, State};

use conn::{ConnInfo, ConnectRequest, Conns, Progress, TermEvent};
use error::{UiError, UiResult};

pub struct AppState {
    data_dir: PathBuf,
    shell: shell::Shell,
    updates: update::Tracker,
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
    let boards_only = !boardit_core::settings::Settings::load(&state.data_dir).discover_all_hosts;
    let (disc, mut rx) = Discovery::start(Config {
        hostnames,
        boards_only,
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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    req: ConnectRequest,
    on_term: Channel<TermEvent>,
) -> UiResult<ConnInfo> {
    let info = conn::connect(&state, req, on_term).await?;
    if let Ok(c) = state.conns.get(info.id).await {
        monitor::spawn(app, c, info.profile_id.clone(), info.title.clone());
    }
    Ok(info)
}

#[tauri::command]
fn history(
    state: State<'_, AppState>,
    profile_id: String,
    seconds: u64,
    points: usize,
) -> Vec<boardit_core::history::Sample> {
    let file = boardit_core::history::file(&state.data_dir, &profile_id);
    let since = boardit_core::history::now_s().saturating_sub(seconds);
    boardit_core::history::downsample(
        &boardit_core::history::read(&file, since),
        points.clamp(10, 2000),
    )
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
async fn files_read_text(state: State<'_, AppState>, id: u64, path: String) -> UiResult<String> {
    conn::files_read_text(&state, id, path).await
}

#[tauri::command]
async fn files_write_text(
    state: State<'_, AppState>,
    id: u64,
    path: String,
    text: String,
) -> UiResult<()> {
    conn::files_write_text(&state, id, path, text).await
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

// ---------- GPIO (stage D) ----------

#[tauri::command]
async fn gpio_open(
    state: State<'_, AppState>,
    id: u64,
    on_event: Channel<serde_json::Value>,
) -> UiResult<serde_json::Value> {
    if id == gpio::VIRTUAL {
        return Ok(gpio::virtual_open(on_event));
    }
    gpio::open(&state, id, on_event).await
}

#[tauri::command]
async fn gpio_call(
    state: State<'_, AppState>,
    id: u64,
    request: boardit_gpio::protocol::Request,
) -> UiResult<serde_json::Value> {
    if id == gpio::VIRTUAL {
        return Ok(gpio::virtual_call(&request).await);
    }
    gpio::call(&state, id, request).await
}

#[tauri::command]
async fn gpio_unlock(state: State<'_, AppState>, id: u64, on: bool) -> UiResult<()> {
    if id == gpio::VIRTUAL {
        gpio::virtual_unlock(on);
        return Ok(());
    }
    gpio::unlock(&state, id, on).await
}

#[tauri::command]
async fn gpio_close(state: State<'_, AppState>, id: u64) -> UiResult<()> {
    if id == gpio::VIRTUAL {
        gpio::virtual_close();
        return Ok(());
    }
    if let Ok(c) = state.conns.get(id).await {
        gpio::stop(&c).await;
    }
    Ok(())
}

/// Linux machines in the user's tailnet, from the Tailscale client on this computer.
/// Empty when Tailscale is not installed or not signed in.
#[tauri::command]
async fn tailscale_peers() -> Vec<serde_json::Value> {
    let candidates = [
        "tailscale",
        r"C:\Program Files\Tailscale\tailscale.exe",
        "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
    ];
    for exe in candidates {
        let mut cmd = tokio::process::Command::new(exe);
        cmd.args(["status", "--json"]);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let Ok(Ok(out)) =
            tokio::time::timeout(std::time::Duration::from_secs(5), cmd.output()).await
        else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
            continue;
        };
        return v["Peer"]
            .as_object()
            .map(|m| {
                m.values()
                    .filter(|p| p["OS"].as_str() == Some("linux"))
                    .map(|p| {
                        serde_json::json!({
                            "name": p["HostName"],
                            "dnsName": p["DNSName"].as_str().unwrap_or("").trim_end_matches('.'),
                            "ip": p["TailscaleIPs"].get(0),
                            "online": p["Online"],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
    }
    Vec::new()
}

#[tauri::command]
async fn drop_dir(state: State<'_, AppState>, id: u64, kind: String) -> UiResult<String> {
    conn::drop_dir(&state, id, &kind).await
}

/// Write bytes the page made (a screenshot or a recording of the board's screen) to a
/// file the user picked in a save dialog.
#[tauri::command]
fn local_write(request: tauri::ipc::Request<'_>) -> UiResult<()> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(UiError::new("input", "нет данных"));
    };
    let path = request
        .headers()
        .get("x-path")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| UiError::new("input", "не указан файл"))?;
    std::fs::write(&path, bytes).map_err(|e| UiError::new("io", e))?;
    Ok(())
}

/// Read a file the user picked in an open dialog (photos for the passport, an
/// exported board). Capped at 32 MB.
#[tauri::command]
fn local_read(path: PathBuf) -> UiResult<tauri::ipc::Response> {
    let meta = std::fs::metadata(&path).map_err(|e| UiError::new("io", e))?;
    if meta.len() > 32 * 1024 * 1024 {
        return Err(UiError::new("input", "файл больше 32 МБ"));
    }
    let bytes = std::fs::read(&path).map_err(|e| UiError::new("io", e))?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// `encodeURIComponent` undone (the path travels in a header, which must be ASCII).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serial_ports_state() -> &'static serial::Ports {
    static P: std::sync::OnceLock<serial::Ports> = std::sync::OnceLock::new();
    P.get_or_init(serial::Ports::default)
}

#[tauri::command]
fn serial_list() -> Vec<serial::PortInfo> {
    serial::list()
}

#[tauri::command]
fn serial_open(name: String, baud: u32, on_event: Channel<serial::SerialEvent>) -> UiResult<u64> {
    serial::open(serial_ports_state(), &name, baud, on_event)
}

#[tauri::command]
fn serial_write(id: u64, data: String) -> UiResult<()> {
    serial::write(serial_ports_state(), id, &data)
}

#[tauri::command]
fn serial_close(id: u64) {
    serial::close(serial_ports_state(), id);
}

// ---------- ESP ----------

#[tauri::command]
fn esp_ports() -> Vec<boardit_esp::ports::EspPort> {
    esp::list_ports()
}
#[tauri::command]
fn esp_saved() -> UiResult<Vec<boardit_esp::saved::SavedEsp>> {
    esp::saved_list()
}
#[tauri::command]
fn esp_saved_remember(
    mac: String,
    name: String,
    chip: boardit_core::board::EspChip,
    flash_bytes: u32,
    port: String,
) -> UiResult<Vec<boardit_esp::saved::SavedEsp>> {
    esp::saved_remember(&mac, &name, chip, flash_bytes, &port)
}
#[tauri::command]
fn esp_saved_edit(id: String, edit: esp::SavedEdit) -> UiResult<Vec<boardit_esp::saved::SavedEsp>> {
    esp::saved_edit(&id, edit)
}
#[tauri::command]
async fn esp_net(wait_ms: u64) -> UiResult<Vec<boardit_esp::net::NetDevice>> {
    esp::browse(wait_ms).await
}
#[tauri::command]
fn esp_open(port: String, baud: u32, on_event: Channel<serial::SerialEvent>) -> UiResult<()> {
    esp::open(&port, baud, on_event)
}
#[tauri::command]
fn esp_send(port: String, data: String) -> UiResult<()> {
    esp::send(&port, &data)
}
#[tauri::command]
fn esp_reset(port: String) -> UiResult<()> {
    esp::reset(&port)
}
#[tauri::command]
fn esp_close(port: String) {
    esp::close(&port)
}
#[tauri::command]
async fn esp_exec(port: String, code: String) -> UiResult<String> {
    esp::exec(port, code).await
}
#[tauri::command]
async fn esp_identify(port: String) -> UiResult<esp::Identity> {
    esp::identify(port).await
}
#[tauri::command]
async fn esp_fs_list(port: String, path: String) -> UiResult<Vec<boardit_esp::repl::Entry>> {
    esp::fs_list(port, path).await
}
#[tauri::command]
async fn esp_fs_read(port: String, path: String) -> UiResult<String> {
    esp::fs_read(port, path).await
}
#[tauri::command]
async fn esp_fs_write(port: String, path: String, text: String) -> UiResult<()> {
    esp::fs_write(port, path, text).await
}
#[tauri::command]
async fn esp_fs_upload(port: String, src: String, path: String) -> UiResult<()> {
    esp::fs_upload(port, src, path).await
}
#[tauri::command]
async fn esp_fs_download(port: String, path: String, dest: String) -> UiResult<()> {
    esp::fs_download(port, path, dest).await
}
#[tauri::command]
async fn esp_fs_remove(port: String, path: String, dir: bool) -> UiResult<()> {
    esp::fs_remove(port, path, dir).await
}
#[tauri::command]
async fn esp_fs_mkdir(port: String, path: String) -> UiResult<()> {
    esp::fs_mkdir(port, path).await
}
#[tauri::command]
fn esp_pins(chip: boardit_core::board::EspChip) -> Vec<boardit_esp::pins::EspPin> {
    esp::pin_table(chip)
}
#[tauri::command]
async fn esp_gpio_read(
    port: String,
    chip: boardit_core::board::EspChip,
) -> UiResult<Vec<(u8, u8)>> {
    esp::gpio_read(port, chip).await
}
#[tauri::command]
async fn esp_gpio_write(
    port: String,
    chip: boardit_core::board::EspChip,
    gpio: u8,
    level: bool,
) -> UiResult<()> {
    esp::gpio_write(port, chip, gpio, level).await
}
#[tauri::command]
async fn esp_gpio_release(port: String, gpio: u8) -> UiResult<()> {
    esp::gpio_release(port, gpio).await
}
#[tauri::command]
async fn esp_chip(port: String) -> UiResult<boardit_esp::flash::ChipInfo> {
    esp::chip(port).await
}
#[tauri::command]
fn esp_image(path: String) -> UiResult<esp::ImageInfo> {
    esp::image_info(&path)
}
#[tauri::command]
async fn esp_flash(
    port: String,
    path: String,
    addr: u32,
    on_event: Channel<boardit_esp::flash::Progress>,
) -> UiResult<String> {
    esp::write_flash(port, path, addr, on_event).await
}
#[tauri::command]
async fn esp_micropython(
    port: String,
    on_event: Channel<boardit_esp::flash::Progress>,
) -> UiResult<boardit_esp::flash::Installed> {
    esp::install_micropython(port, on_event).await
}
#[tauri::command]
async fn esp_erase(port: String) -> UiResult<()> {
    esp::erase(port).await
}
#[tauri::command]
async fn esp_backup(
    port: String,
    dest: String,
    on_event: Channel<boardit_esp::flash::Progress>,
) -> UiResult<u32> {
    esp::backup(port, dest, on_event).await
}
#[tauri::command]
fn esp_crashes(log: String) -> Vec<boardit_esp::panic::Crash> {
    esp::crashes(&log)
}
#[tauri::command]
async fn esp_ota(
    ip: String,
    port: u16,
    password: Option<String>,
    path: String,
    on_event: Channel<esp::OtaProgress>,
) -> UiResult<()> {
    esp::ota_upload(ip, port, password, path, on_event).await
}
#[tauri::command]
fn esp_project(dir: String) -> esp::Project {
    esp::project(&dir)
}
#[tauri::command]
async fn esp_build(
    dir: String,
    fqbn: Option<String>,
    upload_port: Option<String>,
    on_event: Channel<esp::BuildEvent>,
) -> UiResult<()> {
    esp::run_build(dir, fqbn, upload_port, on_event).await
}

#[tauri::command]
async fn esp_arduino_install(
    kind: String,
    name: String,
    on_event: Channel<esp::BuildEvent>,
) -> UiResult<()> {
    esp::arduino_install(kind, name, on_event).await
}
#[tauri::command]
async fn esp_webrepl_put(
    host: String,
    port: Option<u16>,
    password: String,
    path: String,
    text: String,
) -> UiResult<()> {
    esp::webrepl_put(host, port, password, path, text).await
}

#[tauri::command]
fn integrations_secret_has(name: String) -> bool {
    integrations::secret(&name).is_some()
}

#[tauri::command]
fn integrations_secret_set(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: String,
    value: String,
) -> UiResult<()> {
    integrations::set_secret(&name, &value).map_err(|e| UiError::new("secret", e))?;
    integrations::apply(&app, &state.shell.get().integrations);
    Ok(())
}

#[tauri::command]
async fn integrations_test(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    kind: String,
) -> UiResult<String> {
    let s = state.shell.get().integrations;
    let r = if kind == "mqtt" {
        integrations::test_mqtt(&s).await
    } else {
        integrations::test_telegram(&app).await
    };
    r.map_err(|e| UiError::new("integration", e))
}

/// Open a folder of BoardIt's data (plugins, logs) in the file manager. Nothing else.
#[tauri::command]
fn open_path(state: State<'_, AppState>, path: std::path::PathBuf) -> UiResult<()> {
    let base = state
        .data_dir
        .canonicalize()
        .map_err(|e| UiError::new("open", e.to_string()))?;
    let _ = std::fs::create_dir_all(&path);
    let full = path
        .canonicalize()
        .map_err(|e| UiError::new("open", e.to_string()))?;
    if !full.starts_with(&base) || !full.is_dir() {
        return Err(UiError::new("open", "only BoardIt's own folders"));
    }
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(&full)
        .spawn()
        .map(|_| ())
        .map_err(|e| UiError::new("open", e.to_string()))
}

#[tauri::command]
async fn support_preview(app: tauri::AppHandle) -> Vec<support::BundleFile> {
    support::preview(&app).await
}

#[tauri::command]
fn support_save(path: std::path::PathBuf, files: Vec<support::BundleFile>) -> UiResult<()> {
    support::save(&path, &files)
}

#[tauri::command]
async fn build_tools() -> build::Tools {
    tokio::task::spawn_blocking(build::tools)
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn build_detect(dir: std::path::PathBuf) -> Option<&'static str> {
    build::detect(&dir)
}

#[tauri::command]
async fn build_run(
    dir: std::path::PathBuf,
    lang: Option<String>,
    on_event: tauri::ipc::Channel<build::BuildMsg>,
) -> UiResult<()> {
    build::build(dir, lang, on_event).await
}

#[tauri::command]
async fn net_link_test(state: State<'_, AppState>, id: u64) -> UiResult<nettools::LinkTest> {
    nettools::link_test(&state, id).await
}

#[tauri::command]
fn net_wake(mac: String) -> UiResult<()> {
    nettools::wake(&mac)
}

#[tauri::command]
fn share_status() -> share::Status {
    share::status()
}

#[tauri::command]
async fn share_start(app: tauri::AppHandle, port: u16) -> UiResult<share::Status> {
    share::start(&app, port).await
}

#[tauri::command]
fn share_stop(app: tauri::AppHandle) {
    share::stop(&app)
}

#[tauri::command]
fn share_grant(
    app: tauri::AppHandle,
    mode: String,
    minutes: u32,
    label: String,
) -> UiResult<share::Link> {
    share::grant(&app, &mode, minutes, &label)
}

#[tauri::command]
fn share_revoke(app: tauri::AppHandle, token: String) {
    share::revoke(&app, &token)
}

#[tauri::command]
fn share_kick_all(app: tauri::AppHandle) {
    share::kick_all(&app)
}

#[tauri::command]
async fn task_write(state: State<'_, AppState>, id: u64, task: u64, data: String) -> UiResult<()> {
    board::write(&state, id, task, &data).await
}

#[tauri::command]
fn plugin_list(state: State<'_, AppState>) -> serde_json::Value {
    let (ok, bad) = boardit_recipes::plugins::load(&state.data_dir);
    serde_json::json!({
        "dir": state.data_dir.join("plugins"),
        "plugins": ok,
        "broken": bad,
    })
}

/// Copy the example plugins shipped with BoardIt into the plugins folder (never overwrites).
#[tauri::command]
fn plugin_examples(state: State<'_, AppState>) -> UiResult<u32> {
    const EXAMPLES: &[(&str, &str, &str)] = &[
        (
            "disk-top",
            include_str!("../../../tools/plugins/disk-top/plugin.json"),
            include_str!("../../../tools/plugins/disk-top/run.sh"),
        ),
        (
            "blink-pin",
            include_str!("../../../tools/plugins/blink-pin/plugin.json"),
            include_str!("../../../tools/plugins/blink-pin/run.sh"),
        ),
    ];
    let mut n = 0;
    for (name, manifest, script) in EXAMPLES {
        let dir = state.data_dir.join("plugins").join(name);
        if dir.exists() {
            continue;
        }
        std::fs::create_dir_all(&dir).map_err(|e| UiError::new("io", e.to_string()))?;
        std::fs::write(dir.join("plugin.json"), manifest)
            .map_err(|e| UiError::new("io", e.to_string()))?;
        std::fs::write(dir.join("run.sh"), script)
            .map_err(|e| UiError::new("io", e.to_string()))?;
        n += 1;
    }
    Ok(n)
}

#[tauri::command]
fn gpio_api_token(state: State<'_, AppState>) -> String {
    gpio_api::token(&state.data_dir)
}

fn assistant_ctx() -> &'static boardit_mcp::tools::Ctx {
    static CTX: std::sync::OnceLock<boardit_mcp::tools::Ctx> = std::sync::OnceLock::new();
    CTX.get_or_init(|| {
        boardit_mcp::tools::Ctx::new(
            boardit_core::paths::data_dir().unwrap_or_else(|| std::env::temp_dir().join("BoardIt")),
        )
    })
}

#[tauri::command]
async fn assistant_models(base_url: String) -> Result<Vec<String>, String> {
    assistant::models(&base_url).await
}

#[tauri::command]
fn assistant_has_key() -> bool {
    assistant::has_key()
}

#[tauri::command]
fn assistant_set_key(key: String) -> Result<(), String> {
    assistant::set_key(&key)
}

#[tauri::command]
async fn assistant_chat(
    history: Vec<assistant::Msg>,
    context: Option<String>,
) -> Result<assistant::Reply, String> {
    assistant::chat(assistant_ctx(), history, context).await
}

/// A desktop notification from the page (GPIO scenarios).
#[tauri::command]
fn notify_text(app: tauri::AppHandle, title: String, body: String) {
    notify::send(&app, &title, &body);
}

/// A command the user wrote on the page (a GPIO scenario), run on the board.
#[tauri::command]
async fn board_exec(
    state: State<'_, AppState>,
    id: u64,
    command: String,
) -> UiResult<serde_json::Value> {
    let conn = state.conns.get(id).await?;
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        conn.session.exec(&command),
    )
    .await
    .map_err(|_| error::UiError::new("timeout", "the command did not finish in 60 s"))??;
    Ok(serde_json::json!({
        "code": out.exit_status,
        "stdout": out.stdout,
        "stderr": out.stderr,
    }))
}

#[tauri::command]
fn vgpio_parts(parts: Vec<boardit_gpio::wiring::Part>) {
    gpio::virtual_parts(parts);
}

#[tauri::command]
fn vgpio_press(part: String, down: bool) -> std::collections::BTreeMap<String, f64> {
    gpio::virtual_press(&part, down)
}

#[tauri::command]
fn vgpio_outputs() -> std::collections::BTreeMap<String, f64> {
    gpio::virtual_outputs()
}

/// Writes a text file the user chose in a save dialog (VCD, generated code…).
#[tauri::command]
async fn save_text(path: std::path::PathBuf, text: String) -> UiResult<()> {
    tokio::fs::write(&path, text)
        .await
        .map_err(|e| error::UiError::new("save", e))
}

#[tauri::command]
async fn save_base64(path: std::path::PathBuf, data: String) -> UiResult<()> {
    let bytes = boardit_gpio::base64_decode(&data)
        .ok_or_else(|| error::UiError::new("save", "bad data"))?;
    tokio::fs::write(&path, bytes)
        .await
        .map_err(|e| error::UiError::new("save", e))
}

#[tauri::command]
fn gpio_vcd(capture: serde_json::Value) -> String {
    gpio::vcd(&capture)
}

#[tauri::command]
fn gpio_header(
    layout: Option<boardit_core::board::GpioLayout>,
) -> Vec<boardit_gpio::header::HeaderPin> {
    layout.map_or_else(boardit_gpio::header::pins, boardit_gpio::header::pins_for)
}

/// Pin map of a Pi-compatible board: which gpiochip line is on which header pin.
#[tauri::command]
fn gpio_map_get(state: State<'_, AppState>, profile_id: String) -> boardit_gpio::header::PinMap {
    serde_json::from_value(boardit_core::docs::load(
        &state.data_dir,
        &gpio::map_doc(&profile_id),
    ))
    .unwrap_or_default()
}

#[tauri::command]
async fn gpio_map_set(
    state: State<'_, AppState>,
    id: u64,
    map: boardit_gpio::header::PinMap,
) -> UiResult<()> {
    map.validate()
        .map_err(|e| error::UiError::new("gpio_map_bad", e))?;
    let conn = state.conns.get(id).await?;
    boardit_core::docs::save(
        &state.data_dir,
        &gpio::map_doc(&conn.profile_id),
        &serde_json::to_value(&map).unwrap_or_default(),
    )
    .map_err(|e| error::UiError::new("docs", e))?;
    // The helper reads the map when it starts: start it again with the new one.
    gpio::stop(&conn).await;
    Ok(())
}

#[tauri::command]
fn gpio_i2c_names(addrs: Vec<u8>) -> std::collections::BTreeMap<u8, Vec<&'static str>> {
    addrs
        .into_iter()
        .map(|a| (a, boardit_gpio::i2c::candidates(a).to_vec()))
        .collect()
}

#[derive(Serialize)]
struct WiringReport {
    advice: Vec<boardit_gpio::wiring::Advice>,
    code: String,
}

#[tauri::command]
fn gpio_wiring(parts: Vec<boardit_gpio::wiring::Part>) -> WiringReport {
    WiringReport {
        advice: boardit_gpio::wiring::check(&parts),
        code: boardit_gpio::wiring::gpiozero(&parts),
    }
}

#[tauri::command]
fn recipe_list() -> Vec<board::RecipeInfo> {
    board::list()
}

#[tauri::command]
async fn recipe_run(
    state: State<'_, AppState>,
    id: u64,
    recipe: String,
    params: serde_json::Map<String, serde_json::Value>,
    password: Option<String>,
) -> UiResult<serde_json::Value> {
    board::run(&state, id, &recipe, params, password).await
}

#[tauri::command]
async fn recipe_stream(
    state: State<'_, AppState>,
    id: u64,
    recipe: String,
    params: serde_json::Map<String, serde_json::Value>,
    password: Option<String>,
    on_event: Channel<board::StreamMsg>,
) -> UiResult<u64> {
    board::stream(&state, id, &recipe, params, password, on_event).await
}

#[tauri::command]
async fn task_stop(state: State<'_, AppState>, id: u64, task: u64) -> UiResult<()> {
    board::stop(&state, id, task).await
}

#[tauri::command]
async fn port_forward(state: State<'_, AppState>, id: u64, port: u16) -> UiResult<board::Forward> {
    board::forward(&state, id, port).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn recipe_to_file(
    state: State<'_, AppState>,
    id: u64,
    recipe: String,
    params: serde_json::Map<String, serde_json::Value>,
    password: Option<String>,
    path: std::path::PathBuf,
    on_event: Channel<board::FileMsg>,
) -> UiResult<u64> {
    board::to_file(&state, id, &recipe, params, password, path, on_event).await
}

#[tauri::command]
async fn sync_start(
    state: State<'_, AppState>,
    id: u64,
    spec: sync::SyncSpec,
    on_event: Channel<sync::SyncMsg>,
) -> UiResult<u64> {
    sync::start(&state, id, spec, on_event).await
}

#[tauri::command]
fn sync_default_exclude() -> Vec<&'static str> {
    sync::DEFAULT_EXCLUDE.to_vec()
}

#[tauri::command]
fn open_url(url: String) -> UiResult<()> {
    board::open_url(&url)
}

#[tauri::command]
async fn desktop_start(
    state: State<'_, AppState>,
    id: u64,
    output: Option<String>,
) -> UiResult<desktop::DesktopInfo> {
    desktop::start(&state, id, output).await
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
/// `BoardIt mcp`: serve MCP on stdio for an agent and return the exit code.
pub fn run_mcp() -> i32 {
    let log_dir = boardit_core::paths::log_dir();
    let _log = boardit_core::logging::init("boardit-mcp", log_dir.as_deref(), "warn");
    let data_dir =
        boardit_core::paths::data_dir().unwrap_or_else(|| std::env::temp_dir().join("BoardIt"));
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("BoardIt mcp: {e}");
            return 1;
        }
    };
    match rt.block_on(boardit_mcp::serve_stdio(data_dir)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("BoardIt mcp: {e}");
            1
        }
    }
}

pub fn run() {
    let log_dir = boardit_core::paths::log_dir();
    let _log = boardit_core::logging::init("boardit", log_dir.as_deref(), "info");
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "BoardIt starting");

    let smoke = smoke::active();
    let data_dir = if smoke {
        smoke::start_watchdog();
        smoke::data_dir()
    } else {
        boardit_core::paths::data_dir().unwrap_or_else(|| std::env::temp_dir().join("BoardIt"))
    };
    let mut store = ProfileStore::load(&data_dir).unwrap_or_else(|e| {
        tracing::error!("profiles: {e}; starting empty");
        ProfileStore::empty(&data_dir)
    });
    let imported = if boardit_core::paths::data_dir_override().is_some() {
        0
    } else {
        boardit_ssh::profiles::import_ssh_config(&mut store)
    };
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
        updates: update::Tracker::default(),
        data_dir,
        store: Mutex::new(store),
        conns: Conns::default(),
        discovery: tokio::sync::Mutex::new(None),
        disc_channel: Arc::new(Mutex::new(None)),
        devices: Arc::new(Mutex::new(Vec::new())),
        cancel: Arc::new(AtomicBool::new(false)),
    };

    let mut builder = tauri::Builder::default();
    // Has to be the first plugin: a second copy hands over to the running one and exits.
    // A smoke test runs next to an installed copy, so it skips the hand-over.
    if !smoke {
        builder = builder.plugin(tauri_plugin_single_instance::init(
            |app, arguments, _cwd| {
                shell::second_instance(app, &arguments);
            },
        ));
    }
    builder
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![shell::AUTOSTART_FLAG]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // Only the Rust side talks to the updater: the web view has no permission for it.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .manage(state)
        .manage(Arc::new(agents::Confirmations::default()))
        .setup(|app| {
            shell::setup(app.handle());
            let data_dir = app.state::<AppState>().data_dir.clone();
            {
                let s = boardit_core::settings::Settings::load(&data_dir);
                gpio_api::apply(app.handle(), s.gpio_api, s.gpio_api_port);
                integrations::apply(app.handle(), &s.integrations);
            }
            agents::start(app.handle(), data_dir);
            if !smoke::active() {
                update::check_at_startup(app.handle());
            }
            Ok(())
        })
        .on_window_event(shell::window::on_event)
        .invoke_handler(tauri::generate_handler![
            shell::app_info,
            smoke::smoke_mode,
            smoke::smoke_report,
            agents::agent_answer,
            agents::agent_journal,
            agents::agent_journal_clear,
            agents::agent_client_config,
            shell::settings_get,
            shell::settings_set,
            shell::zoom_step,
            shell::changelog,
            shell::reveal_logs,
            shell::reveal_data,
            shell::app_quit,
            shell::doc_get,
            shell::doc_set,
            update::update_status,
            update::update_check,
            update::update_install,
            update::update_skip,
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
            files_read_text,
            files_write_text,
            files_mkdir,
            files_remove,
            files_rename,
            save_base64,
            history,
            recipe_list,
            recipe_run,
            recipe_stream,
            task_stop,
            port_forward,
            open_url,
            recipe_to_file,
            sync_start,
            sync_default_exclude,
            desktop_start,
            desktop_stop,
            gpio_open,
            vgpio_parts,
            notify_text,
            tailscale_peers,
            assistant_models,
            assistant_has_key,
            assistant_set_key,
            assistant_chat,
            drop_dir,
            local_write,
            local_read,
            serial_list,
            gpio_api_token,
            plugin_list,
            task_write,
            share_status,
            share_start,
            share_stop,
            share_grant,
            share_revoke,
            share_kick_all,
            net_link_test,
            net_wake,
            build_tools,
            build_detect,
            build_run,
            support_preview,
            support_save,
            open_path,
            plugin_examples,
            integrations_secret_has,
            integrations_secret_set,
            integrations_test,
            serial_open,
            serial_write,
            serial_close,
            system::system_list,
            system::system_parts,
            system::system_new,
            system::system_load,
            system::system_modified,
            system::system_save,
            system::system_delete,
            system::system_import,
            system::system_wokwi_export,
            system::system_deploy_record,
            system::system_deploys,
            system::system_check,
            system::system_fix,
            system::system_code,
            system::system_code_folder,
            system::system_open_vscode,
            system::system_bom,
            system::system_versions,
            system::system_compare,
            system::system_i2c_parts,
            system::system_sim_start,
            system::system_sim_step,
            system::system_sim_input,
            system::system_sim_vcd,
            system::system_sim_stop,
            esp_ports,
            esp_saved,
            esp_saved_remember,
            esp_saved_edit,
            esp_net,
            esp_open,
            esp_send,
            esp_reset,
            esp_close,
            esp_exec,
            esp_identify,
            esp_fs_list,
            esp_fs_read,
            esp_fs_write,
            esp_fs_upload,
            esp_fs_download,
            esp_fs_remove,
            esp_fs_mkdir,
            esp_pins,
            esp_gpio_read,
            esp_gpio_write,
            esp_gpio_release,
            esp_chip,
            esp_image,
            esp_flash,
            esp_erase,
            esp_micropython,
            esp_backup,
            esp_crashes,
            esp_ota,
            esp_project,
            esp_build,
            esp_arduino_install,
            esp_webrepl_put,
            board_exec,
            vgpio_press,
            vgpio_outputs,
            gpio_call,
            gpio_unlock,
            gpio_close,
            gpio_vcd,
            save_text,
            gpio_header,
            gpio_map_get,
            gpio_map_set,
            gpio_i2c_names,
            gpio_wiring,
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
        .build(tauri::generate_context!())
        .expect("error while building BoardIt")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let data_dir = app.state::<AppState>().data_dir.clone();
                agents::stop(app, &data_dir);
            }
        });
}
