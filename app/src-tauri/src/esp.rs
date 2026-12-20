//! ESP boards on this computer's USB and on the network: serial monitor, MicroPython
//! (REPL, files, pins), flashing, Arduino OTA and Arduino CLI / PlatformIO builds.
//!
//! One serial link per port, kept open while the ESP page shows it: the monitor reads it,
//! REPL operations borrow it, and flashing closes it for the bootloader and reopens it.
//! Opening is quiet (no DTR pulse), and the page asks before the first open anyway.

use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use boardit_core::board::EspChip;
use boardit_esp::{build, flash, image, net, ota, panic, pins, ports, repl, saved};
use serde::Serialize;
use tauri::ipc::Channel;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::error::{UiError, UiResult};
use crate::serial::SerialEvent;

type Port = Box<dyn serialport::SerialPort>;

struct Link {
    baud: u32,
    port: Mutex<Option<Port>>,
    /// An operation wants the port: the reader steps aside.
    busy: AtomicBool,
    stop: AtomicBool,
    on: Channel<SerialEvent>,
}

fn links() -> &'static Mutex<HashMap<String, Arc<Link>>> {
    static L: OnceLock<Mutex<HashMap<String, Arc<Link>>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

fn link(name: &str) -> Option<Arc<Link>> {
    links().lock().expect("links").get(name).cloned()
}

fn err(kind: &str) -> impl Fn(String) -> UiError + '_ {
    move |e| UiError::new(kind, e)
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

// ---------- ports and the monitor ----------

pub fn list_ports() -> Vec<ports::EspPort> {
    ports::list()
}

// ---------- the user's own ESP boards ----------

fn saved_path() -> PathBuf {
    boardit_core::paths::data_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("BoardIt"))
        .join("esp-boards.json")
}

/// Reads, changes and writes `esp-boards.json` under one lock.
fn with_saved<T>(
    f: impl FnOnce(&mut saved::SavedBoards) -> T,
) -> UiResult<(T, Vec<saved::SavedEsp>)> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = saved_path();
    let mut boards =
        saved::SavedBoards::load(&path).map_err(|e| UiError::new("esp_saved", e.to_string()))?;
    let out = f(&mut boards);
    boards
        .save(&path)
        .map_err(|e| UiError::new("esp_saved", e.to_string()))?;
    Ok((out, boards.boards))
}

pub fn saved_list() -> UiResult<Vec<saved::SavedEsp>> {
    saved::SavedBoards::load(&saved_path())
        .map(|b| b.boards)
        .map_err(|e| UiError::new("esp_saved", e.to_string()))
}

/// Saves the board whose chip was just read on `port`; its USB serial number comes from the
/// port list, so nothing is opened.
pub fn saved_remember(
    mac: &str,
    name: &str,
    chip: EspChip,
    flash_bytes: u32,
    port: &str,
) -> UiResult<Vec<saved::SavedEsp>> {
    let serial = ports::list()
        .into_iter()
        .find(|p| p.name == port)
        .and_then(|p| p.serial);
    let now = boardit_core::profiles::now_ms();
    let (r, list) =
        with_saved(|s| s.remember(mac, name, chip, flash_bytes, port, serial.as_deref(), now))?;
    match r {
        Some(_) => Ok(list),
        None => Err(UiError::new("esp_saved", format!("not a MAC: {mac}"))),
    }
}

/// What to change in a saved board.
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SavedEdit {
    Rename { name: String },
    AttachPort { port: String },
    AddHost { host: String },
    Forget,
}

pub fn saved_edit(id: &str, edit: SavedEdit) -> UiResult<Vec<saved::SavedEsp>> {
    let (ok, list) = with_saved(|s| match edit {
        SavedEdit::Rename { name } => s.rename(id, &name),
        SavedEdit::AttachPort { port } => s.attach_port(id, &port),
        SavedEdit::AddHost { host } => s.add_host(id, &host),
        SavedEdit::Forget => s.forget(id),
    })?;
    if ok {
        Ok(list)
    } else {
        Err(UiError::new("esp_saved", format!("no change for {id}")))
    }
}

pub async fn browse(wait_ms: u64) -> UiResult<Vec<net::NetDevice>> {
    blocking(move || net::browse(Duration::from_millis(wait_ms.clamp(500, 10_000))))
        .await
        .map_err(err("esp_net"))
}

pub fn open(name: &str, baud: u32, on: Channel<SerialEvent>) -> UiResult<()> {
    close(name);
    let port = ports::open_quiet(name, baud)
        .map_err(|e| UiError::new("serial", format!("{name}: {e}")))?;
    let l = Arc::new(Link {
        baud,
        port: Mutex::new(Some(port)),
        busy: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        on,
    });
    links()
        .lock()
        .expect("links")
        .insert(name.to_owned(), l.clone());
    std::thread::Builder::new()
        .name(format!("esp {name}"))
        .spawn(move || reader(l))
        .map_err(|e| UiError::new("serial", e))?;
    Ok(())
}

fn reader(l: Arc<Link>) {
    let mut buf = [0u8; 4096];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        if l.stop.load(Ordering::Relaxed) {
            let _ = l.on.send(SerialEvent::Closed { error: None });
            return;
        }
        if l.busy.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        let res = {
            let mut g = l.port.lock().expect("port");
            g.as_mut().map(|p| p.read(&mut buf))
        };
        match res {
            None => std::thread::sleep(Duration::from_millis(50)),
            Some(Ok(0)) => {}
            Some(Ok(n)) => {
                carry.extend_from_slice(&buf[..n]);
                let cut = match std::str::from_utf8(&carry) {
                    Ok(_) => carry.len(),
                    Err(e) if e.error_len().is_none() => e.valid_up_to(),
                    Err(_) => carry.len(),
                };
                let data = String::from_utf8_lossy(&carry[..cut]).into_owned();
                carry.drain(..cut);
                if l.on.send(SerialEvent::Data { data }).is_err() {
                    return;
                }
            }
            Some(Err(e)) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Some(Err(e)) => {
                let _ = l.on.send(SerialEvent::Closed {
                    error: Some(e.to_string()),
                });
                return;
            }
        }
    }
}

pub fn send(name: &str, data: &str) -> UiResult<()> {
    with_port(name, |p| {
        p.write_all(data.as_bytes()).map_err(|e| e.to_string())
    })
    .map_err(err("serial"))
}

pub fn reset(name: &str) -> UiResult<()> {
    with_port(name, |p| ports::reset(p).map_err(|e| e.to_string())).map_err(err("serial"))
}

pub fn close(name: &str) {
    if let Some(l) = links().lock().expect("links").remove(name) {
        l.stop.store(true, Ordering::Relaxed);
        l.port.lock().expect("port").take();
    }
}

/// Run `f` on the port: borrowed from its open link, or opened just for this.
fn with_port<T>(
    name: &str,
    f: impl FnOnce(&mut dyn serialport::SerialPort) -> Result<T, String>,
) -> Result<T, String> {
    if let Some(l) = link(name) {
        l.busy.store(true, Ordering::Relaxed);
        let out = {
            let mut g = l.port.lock().expect("port");
            match g.as_mut() {
                Some(p) => f(p.as_mut()),
                None => Err("порт занят прошивкой".into()),
            }
        };
        l.busy.store(false, Ordering::Relaxed);
        out
    } else {
        let mut p = ports::open_quiet(name, 115_200).map_err(|e| format!("{name}: {e}"))?;
        f(p.as_mut())
    }
}

/// Close the link's port for the bootloader, run `f`, open it again.
fn without_link<T>(name: &str, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let l = link(name);
    if let Some(l) = &l {
        l.port.lock().expect("port").take();
    }
    let out = f();
    if let Some(l) = &l {
        std::thread::sleep(Duration::from_millis(300));
        match ports::open_quiet(name, l.baud) {
            Ok(p) => *l.port.lock().expect("port") = Some(p),
            Err(e) => {
                let _ = l.on.send(SerialEvent::Closed {
                    error: Some(e.to_string()),
                });
            }
        }
    }
    out
}

// ---------- MicroPython ----------

fn run_py(name: &str, steps: &[String]) -> Result<String, String> {
    with_port(name, |p| {
        let mut r = repl::Repl::new(p);
        let mut out = String::new();
        for code in steps {
            match r.exec(code, Duration::from_secs(20)) {
                Ok(o) => out.push_str(&o.stdout),
                Err(e) => {
                    let _ = r.exit();
                    return Err(e.to_string());
                }
            }
        }
        let _ = r.exit();
        Ok(out)
    })
}

pub async fn exec(name: String, code: String) -> UiResult<String> {
    blocking(move || run_py(&name, &[code]))
        .await
        .map_err(err("esp_repl"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub platform: String,
    pub machine: String,
    pub release: String,
    pub chip: EspChip,
}

pub async fn identify(name: String) -> UiResult<Identity> {
    blocking(move || {
        let out = run_py(&name, &[repl::IDENTIFY.to_owned()])?;
        let mut l = out.lines().map(str::trim);
        let platform = l.next().unwrap_or_default().to_owned();
        let machine = l.next().unwrap_or_default().to_owned();
        let release = l.next().unwrap_or_default().to_owned();
        Ok(Identity {
            chip: EspChip::from_machine(&machine),
            platform,
            machine,
            release,
        })
    })
    .await
    .map_err(err("esp_repl"))
}

pub async fn fs_list(name: String, path: String) -> UiResult<Vec<repl::Entry>> {
    blocking(move || run_py(&name, &[repl::list_code(&path)]).map(|o| repl::parse_list(&o)))
        .await
        .map_err(err("esp_repl"))
}

pub async fn fs_read(name: String, path: String) -> UiResult<String> {
    blocking(move || {
        let out = run_py(&name, &[repl::read_code(&path)])?;
        Ok(String::from_utf8_lossy(&repl::decode_read(&out)).into_owned())
    })
    .await
    .map_err(err("esp_repl"))
}

pub async fn fs_write(name: String, path: String, text: String) -> UiResult<()> {
    blocking(move || run_py(&name, &repl::write_steps(&path, text.as_bytes())).map(|_| ()))
        .await
        .map_err(err("esp_repl"))
}

pub async fn fs_upload(name: String, src: String, path: String) -> UiResult<()> {
    blocking(move || {
        let data = std::fs::read(&src).map_err(|e| format!("{src}: {e}"))?;
        run_py(&name, &repl::write_steps(&path, &data)).map(|_| ())
    })
    .await
    .map_err(err("esp_repl"))
}

pub async fn fs_download(name: String, path: String, dest: String) -> UiResult<()> {
    blocking(move || {
        let out = run_py(&name, &[repl::read_code(&path)])?;
        std::fs::write(&dest, repl::decode_read(&out)).map_err(|e| format!("{dest}: {e}"))
    })
    .await
    .map_err(err("esp_repl"))
}

pub async fn fs_remove(name: String, path: String, dir: bool) -> UiResult<()> {
    blocking(move || run_py(&name, &[repl::remove_code(&path, dir)]).map(|_| ()))
        .await
        .map_err(err("esp_repl"))
}

pub async fn fs_mkdir(name: String, path: String) -> UiResult<()> {
    blocking(move || run_py(&name, &[repl::mkdir_code(&path)]).map(|_| ()))
        .await
        .map_err(err("esp_repl"))
}

pub fn pin_table(chip: EspChip) -> Vec<pins::EspPin> {
    pins::pins(chip)
}

pub async fn gpio_read(name: String, chip: EspChip) -> UiResult<Vec<(u8, u8)>> {
    blocking(move || {
        let readable: Vec<u8> = pins::pins(chip)
            .into_iter()
            .filter(|p| p.can_read() && p.role != pins::Role::Usb && p.role != pins::Role::Console)
            .map(|p| p.gpio)
            .collect();
        if readable.is_empty() {
            return Ok(Vec::new());
        }
        run_py(&name, &[pins::read_code(&readable)]).map(|o| pins::parse_levels(&o))
    })
    .await
    .map_err(err("esp_gpio"))
}

pub async fn gpio_write(name: String, chip: EspChip, gpio: u8, level: bool) -> UiResult<()> {
    let code =
        pins::write_code(chip, gpio, level).map_err(|k| UiError::new(k, format!("GPIO{gpio}")))?;
    blocking(move || run_py(&name, &[code]).map(|_| ()))
        .await
        .map_err(err("esp_gpio"))
}

pub async fn gpio_release(name: String, gpio: u8) -> UiResult<()> {
    blocking(move || run_py(&name, &[pins::release_code(gpio)]).map(|_| ()))
        .await
        .map_err(err("esp_gpio"))
}

// ---------- the bootloader: chip, flash, erase, backup ----------

pub async fn chip(name: String) -> UiResult<flash::ChipInfo> {
    blocking(move || without_link(&name, || flash::info(&name).map_err(|e| e.to_string())))
        .await
        .map_err(err("esp_flash"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub size: u64,
    /// None: not an ESP image (a raw data file; the user picks the address).
    pub chip: Option<EspChip>,
    pub suggested: u32,
}

pub fn image_info(path: &str) -> UiResult<ImageInfo> {
    let data = std::fs::read(path).map_err(|e| UiError::new("io", format!("{path}: {e}")))?;
    let chip = image::chip_of(&data);
    let suggested = match (chip, image::starts_with_bootloader_at(&data)) {
        (Some(c), Some(0)) if looks_merged(&data) => image::merged_offset(c),
        (Some(_), Some(0x1000)) => 0,
        (Some(_), _) => image::APP_OFFSET,
        (None, _) => 0,
    };
    Ok(ImageInfo {
        size: data.len() as u64,
        chip,
        suggested,
    })
}

/// A merged image carries a partition table (magic AA 50) at 0x8000 from its start
/// (bootloader at 0) or at 0x7000 (bootloader at 0x1000, shifted).
fn looks_merged(data: &[u8]) -> bool {
    [0x8000usize, 0x7000]
        .iter()
        .any(|&o| data.get(o..o + 2) == Some(&[0xAA, 0x50]))
}

pub async fn write_flash(
    name: String,
    path: String,
    addr: u32,
    on: Channel<flash::Progress>,
) -> UiResult<String> {
    blocking(move || {
        let data = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
        without_link(&name, || {
            flash::write(&name, addr, &data, &mut |p| {
                let _ = on.send(p);
            })
            .map(|i| match i.chip {
                EspChip::Other => i.name,
                c => c.label().to_owned(),
            })
            .map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(err("esp_flash"))
}

pub async fn erase(name: String) -> UiResult<()> {
    blocking(move || without_link(&name, || flash::erase(&name).map_err(|e| e.to_string())))
        .await
        .map_err(err("esp_flash"))
}

pub async fn backup(name: String, dest: String, on: Channel<flash::Progress>) -> UiResult<u32> {
    blocking(move || {
        without_link(&name, || {
            flash::backup(&name, &PathBuf::from(&dest), &mut |p| {
                let _ = on.send(p);
            })
            .map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(err("esp_flash"))
}

/// MicroPython onto the board in one step: the official image for its chip, downloaded from
/// micropython.org, erased and written while the chip stays in its bootloader.
pub async fn install_micropython(
    name: String,
    on: Channel<flash::Progress>,
) -> UiResult<flash::Installed> {
    blocking(move || {
        without_link(&name, || {
            let feed = on.clone();
            flash::install_micropython(
                &name,
                &mut |b| tauri::async_runtime::block_on(download_micropython(b, &feed)),
                &mut |p| {
                    let _ = on.send(p);
                },
            )
            .map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(err("esp_flash"))
}

/// The newest stable image of `build` and its version; progress goes out as bytes downloaded.
async fn download_micropython(
    build: &boardit_esp::micropython::Build,
    on: &Channel<flash::Progress>,
) -> Result<(Vec<u8>, String), String> {
    let net = |e: reqwest::Error| format!("micropython.org: {e}");
    let client = reqwest::Client::builder()
        .user_agent(concat!("BoardIt/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(net)?;
    let page = client
        .get(build.page())
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(net)?
        .text()
        .await
        .map_err(net)?;
    let (url, version) = boardit_esp::micropython::newest(&page, build).ok_or_else(|| {
        format!(
            "на {} не нашлось выпуска MicroPython для {}",
            build.page(),
            build.name()
        )
    })?;
    let mut resp = client
        .get(&url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(net)?;
    let total = resp.content_length().unwrap_or(0) as usize;
    let _ = on.send(flash::Progress::Start { addr: 0, total });
    let mut data = Vec::with_capacity(total);
    while let Some(chunk) = resp.chunk().await.map_err(net)? {
        data.extend_from_slice(&chunk);
        let _ = on.send(flash::Progress::Step { done: data.len() });
    }
    Ok((data, version))
}

pub fn crashes(log: &str) -> Vec<panic::Crash> {
    panic::find(log)
}

// ---------- Wi-Fi ----------

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaProgress {
    pub done: usize,
    pub total: usize,
}

pub async fn ota_upload(
    ip: String,
    port: u16,
    password: Option<String>,
    path: String,
    on: Channel<OtaProgress>,
) -> UiResult<()> {
    let ip: std::net::IpAddr = ip
        .parse()
        .map_err(|_| UiError::new("esp_ota", format!("{ip}: не IP-адрес")))?;
    blocking(move || {
        let data = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
        if image::chip_of(&data).is_none() {
            return Err("это не образ прошивки ESP".into());
        }
        ota::upload(
            ip,
            port,
            password.as_deref().filter(|p| !p.is_empty()),
            &data,
            &mut |done, total| {
                let _ = on.send(OtaProgress { done, total });
            },
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(err("esp_ota"))
}

// ---------- Arduino CLI / PlatformIO ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub kind: Option<build::ProjectKind>,
    pub tools: build::Tools,
}

pub fn project(dir: &str) -> Project {
    Project {
        kind: build::project_kind(std::path::Path::new(dir)),
        tools: build::tools(),
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BuildEvent {
    Line {
        data: String,
    },
    Done {
        ok: bool,
        problems: Vec<build::Problem>,
    },
}

pub async fn run_build(
    dir: String,
    fqbn: Option<String>,
    upload_port: Option<String>,
    on: Channel<BuildEvent>,
) -> UiResult<()> {
    let path = PathBuf::from(&dir);
    let kind = build::project_kind(&path).ok_or_else(|| UiError::new("no_project", &dir))?;
    let tools = build::tools();
    let (prog, args) = build::command(kind, &tools, &path, fqbn.as_deref(), upload_port.as_deref())
        .map_err(|k| UiError::new(k, &dir))?;
    // The board's port is the tool's for the upload.
    if let Some(p) = &upload_port {
        close(p);
    }
    stream(prog, args, path, on).await
}

/// Runs a tool and sends its output line by line, then whether it worked.
async fn stream(
    prog: PathBuf,
    args: Vec<String>,
    dir: PathBuf,
    on: Channel<BuildEvent>,
) -> UiResult<()> {
    let _ = on.send(BuildEvent::Line {
        data: format!("$ {} {}", prog.display(), args.join(" ")),
    });
    let mut cmd = tokio::process::Command::new(&prog);
    cmd.args(&args)
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd
        .spawn()
        .map_err(|e| UiError::new("build", format!("{}: {e}", prog.display())))?;
    let mut out = BufReader::new(child.stdout.take().expect("piped")).lines();
    let mut errs = BufReader::new(child.stderr.take().expect("piped")).lines();
    let mut log = String::new();
    let (mut a, mut b) = (true, true);
    while a || b {
        let line = tokio::select! {
            l = out.next_line(), if a => match l { Ok(Some(l)) => Some(l), _ => { a = false; None } },
            l = errs.next_line(), if b => match l { Ok(Some(l)) => Some(l), _ => { b = false; None } },
        };
        if let Some(l) = line {
            log.push_str(&l);
            log.push('\n');
            let _ = on.send(BuildEvent::Line { data: l });
        }
    }
    let status = child.wait().await.map_err(|e| UiError::new("build", e))?;
    let _ = on.send(BuildEvent::Done {
        ok: status.success(),
        problems: build::problems(&log),
    });
    Ok(())
}

/// `arduino-cli core install <core>` or `arduino-cli lib install <lib>` on this computer.
pub async fn arduino_install(kind: String, name: String, on: Channel<BuildEvent>) -> UiResult<()> {
    let ok = !name.is_empty()
        && name.len() <= 100
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":_.- ".contains(c));
    if !ok || !matches!(kind.as_str(), "core" | "lib") {
        return Err(UiError::new("arduino_install", format!("{kind} {name}")));
    }
    let cli = build::tools()
        .arduino_cli
        .ok_or_else(|| UiError::new("no_arduino_cli", "arduino-cli"))?;
    let mut args = vec![kind, "install".into()];
    args.push(name);
    stream(cli, args, std::env::temp_dir(), on).await
}

/// Writes `text` to `path` on a MicroPython ESP over WebREPL and restarts its program.
pub async fn webrepl_put(
    host: String,
    port: Option<u16>,
    password: String,
    path: String,
    text: String,
) -> UiResult<()> {
    blocking(move || {
        boardit_esp::webrepl::deploy(
            &host,
            port.unwrap_or(boardit_esp::webrepl::PORT),
            &password,
            path.trim_start_matches('/'),
            text.as_bytes(),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| UiError::new("esp_webrepl", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_images_are_recognised() {
        let mut d = vec![0u8; 0x9000];
        d[0] = image::MAGIC;
        d[12] = 9; // ESP32-S3
        assert!(!looks_merged(&d));
        d[0x8000] = 0xAA;
        d[0x8001] = 0x50;
        assert!(looks_merged(&d));
    }
}
