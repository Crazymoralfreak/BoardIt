//! The System canvas: systems on disk, the parts library, checks, the emulator, code and
//! the parts list. The canvas edits the system in the window and sends it whole.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use boardit_system::model::{Diff, System};
use boardit_system::parts::PartDef;
use boardit_system::sim::{Event, Sim, Snapshot};
use boardit_system::{bom, check, codegen, edit, store, templates, wokwi};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::AppState;
use crate::error::{UiError, UiResult};

fn err(e: impl std::fmt::Display) -> UiError {
    UiError::new("system", e)
}

fn lib(state: &AppState) -> Vec<PartDef> {
    edit::library(&state.data_dir).0
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    systems: Vec<store::Entry>,
    templates: Vec<templates::TemplateInfo>,
}

#[tauri::command]
pub fn system_list(state: State<'_, AppState>) -> Overview {
    Overview {
        systems: store::list(&state.data_dir),
        templates: templates::list(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    parts: Vec<PartDef>,
    /// User part files that could not be read.
    broken: Vec<String>,
    dir: std::path::PathBuf,
}

#[tauri::command]
pub fn system_parts(state: State<'_, AppState>) -> Library {
    let (parts, broken) = edit::library(&state.data_dir);
    Library {
        parts,
        broken,
        dir: state.data_dir.join("parts"),
    }
}

#[tauri::command]
pub fn system_new(
    state: State<'_, AppState>,
    name: String,
    template: Option<String>,
) -> UiResult<String> {
    let mut sys = match template {
        Some(t) => templates::get(&t).ok_or_else(|| err(format!("no template {t}")))?,
        None => System::new(&name),
    };
    sys.name = name.clone();
    let file = store::new_file(&state.data_dir, &name);
    store::save(&state.data_dir, &file, &sys).map_err(err)?;
    Ok(file)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    system: System,
    modified_ms: u64,
}

fn modified(state: &AppState, file: &str) -> u64 {
    std::fs::metadata(store::dir(&state.data_dir).join(file))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

#[tauri::command]
pub fn system_load(state: State<'_, AppState>, file: String) -> UiResult<Loaded> {
    let system = store::load(&state.data_dir, &file).map_err(err)?;
    Ok(Loaded {
        system,
        modified_ms: modified(&state, &file),
    })
}

/// When the file changed last: the canvas reloads when an agent changed it.
#[tauri::command]
pub fn system_modified(state: State<'_, AppState>, file: String) -> u64 {
    modified(&state, &file)
}

#[tauri::command]
pub fn system_save(state: State<'_, AppState>, file: String, system: System) -> UiResult<u64> {
    store::save(&state.data_dir, &file, &system).map_err(err)?;
    Ok(modified(&state, &file))
}

#[tauri::command]
pub fn system_delete(state: State<'_, AppState>, file: String) -> UiResult<()> {
    store::remove(&state.data_dir, &file).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    file: String,
    /// Opened from a Wokwi project: what did not come over.
    wokwi: Option<WokwiLoss>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WokwiLoss {
    unknown: Vec<String>,
    skipped_wires: usize,
    program: Option<String>,
}

/// Import a system file from anywhere (shared by a colleague, from git), or a Wokwi
/// `diagram.json` with the sketch or `main.py` beside it.
#[tauri::command]
pub fn system_import(state: State<'_, AppState>, path: std::path::PathBuf) -> UiResult<Imported> {
    let text = std::fs::read_to_string(&path).map_err(err)?;
    let is_wokwi = serde_json::from_str::<Value>(&text)
        .map(|v| v.get("connections").is_some() && v.get("nodes").is_none())
        .unwrap_or(false);
    let (sys, loss) = if is_wokwi {
        let dir = path.parent().unwrap_or(std::path::Path::new("."));
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Wokwi".into());
        let program = ["main.py", "sketch.ino"].iter().find_map(|f| {
            std::fs::read_to_string(dir.join(f))
                .ok()
                .map(|t| ((*f).to_owned(), t))
        });
        let out = wokwi::import(
            &name,
            &text,
            program.as_ref().map(|p| p.1.as_str()),
            &lib(&state),
        )
        .map_err(err)?;
        let loss = WokwiLoss {
            unknown: out.unknown,
            skipped_wires: out.skipped_wires,
            program: program.map(|p| p.0),
        };
        (out.system, Some(loss))
    } else {
        (System::from_json(&text).map_err(err)?, None)
    };
    let file = store::new_file(&state.data_dir, &sys.name);
    store::save(&state.data_dir, &file, &sys).map_err(err)?;
    Ok(Imported { file, wokwi: loss })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WokwiSaved {
    files: Vec<String>,
    skipped: Vec<String>,
    skipped_wires: usize,
}

/// Save one controller and its parts as a Wokwi project in `dir`.
#[tauri::command]
pub fn system_wokwi_export(
    state: State<'_, AppState>,
    system: System,
    node: String,
    dir: std::path::PathBuf,
) -> UiResult<WokwiSaved> {
    let out = wokwi::export(&system, &lib(&state), &node).map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    for (name, text) in &out.files {
        std::fs::write(dir.join(name), text).map_err(err)?;
    }
    Ok(WokwiSaved {
        files: out.files.into_keys().collect(),
        skipped: out.skipped,
        skipped_wires: out.skipped_wires,
    })
}

/// Keep a record of what "Deploy all" sent where.
#[tauri::command]
pub fn system_deploy_record(
    state: State<'_, AppState>,
    file: String,
    items: Vec<store::Deployed>,
) -> UiResult<store::Deploy> {
    store::record_deploy(&state.data_dir, &file, items).map_err(err)
}

#[tauri::command]
pub fn system_deploys(state: State<'_, AppState>, file: String) -> Vec<store::Deploy> {
    store::deploys(&state.data_dir, &file)
}

#[tauri::command]
pub fn system_check(state: State<'_, AppState>, system: System) -> Vec<check::Finding> {
    check::run(&system, &lib(&state))
}

/// Repairs one finding of the checks (see `fix::FIXABLE`).
#[tauri::command]
pub fn system_fix(
    state: State<'_, AppState>,
    system: System,
    code: String,
    nodes: Vec<String>,
    pins: Vec<boardit_system::model::End>,
) -> UiResult<System> {
    boardit_system::fix::apply(&system, &lib(&state), &code, &nodes, &pins).map_err(err)
}

#[tauri::command]
pub fn system_code(state: State<'_, AppState>, system: System) -> Vec<codegen::Program> {
    codegen::generate_all(&system, &lib(&state))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bom {
    lines: Vec<bom::Line>,
    csv: String,
}

#[tauri::command]
pub fn system_bom(state: State<'_, AppState>, system: System, russian: bool) -> Bom {
    let lines = bom::build(&system, &lib(&state));
    let csv = bom::csv(&lines, russian);
    Bom { lines, csv }
}

#[tauri::command]
pub fn system_versions(state: State<'_, AppState>, file: String) -> Vec<u64> {
    store::versions(&state.data_dir, &file)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    old: System,
    diff: Diff,
}

/// An earlier version and what changed since then.
#[tauri::command]
pub fn system_compare(
    state: State<'_, AppState>,
    file: String,
    stamp: u64,
    current: System,
) -> UiResult<Compared> {
    let old = store::version(&state.data_dir, &file, stamp).map_err(err)?;
    let diff = boardit_system::model::diff(&old, &current);
    Ok(Compared { old, diff })
}

/// Parts that answer on these I2C addresses (from a live board's scan).
#[tauri::command]
pub fn system_i2c_parts(state: State<'_, AppState>, addrs: Vec<u8>) -> HashMap<u8, Vec<String>> {
    let lib = lib(&state);
    addrs
        .into_iter()
        .map(|a| {
            let ids = boardit_system::parts::by_i2c(&lib, a)
                .into_iter()
                .map(|p| p.id.clone())
                .collect();
            (a, ids)
        })
        .collect()
}

// ---------- Emulator ----------

static SIMS: Mutex<Option<HashMap<u32, Sim>>> = Mutex::new(None);
static NEXT: AtomicU32 = AtomicU32::new(1);

fn with_sim<T>(id: u32, f: impl FnOnce(&mut Sim) -> T) -> UiResult<T> {
    let mut g = SIMS.lock().map_err(err)?;
    let sim = g
        .get_or_insert_with(HashMap::new)
        .get_mut(&id)
        .ok_or_else(|| err("the emulation has stopped"))?;
    Ok(f(sim))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    snapshot: Snapshot,
    /// Timeline entries after the one the canvas already has.
    events: Vec<Event>,
    total: usize,
}

fn frame(sim: &Sim, seen: usize) -> Frame {
    let tl = sim.timeline();
    // The timeline drops its oldest entries past its limit: then send all of it.
    let from = seen.min(tl.len());
    Frame {
        snapshot: sim.snapshot(),
        events: tl[from..].to_vec(),
        total: tl.len(),
    }
}

#[tauri::command]
pub fn system_sim_start(state: State<'_, AppState>, system: System) -> UiResult<(u32, Frame)> {
    let sim = Sim::new(system, lib(&state));
    let f = frame(&sim, 0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    SIMS.lock()
        .map_err(err)?
        .get_or_insert_with(HashMap::new)
        .insert(id, sim);
    Ok((id, f))
}

#[tauri::command]
pub fn system_sim_step(id: u32, ms: u64, seen: usize) -> UiResult<Frame> {
    with_sim(id, |s| {
        s.advance(ms.min(60_000));
        frame(s, seen)
    })
}

#[tauri::command]
pub fn system_sim_input(
    id: u32,
    node: String,
    input: String,
    value: f64,
    seen: usize,
) -> UiResult<Frame> {
    with_sim(id, |s| {
        s.input(&node, &input, value);
        frame(s, seen)
    })
}

#[tauri::command]
pub fn system_sim_vcd(id: u32) -> UiResult<String> {
    with_sim(id, |s| s.vcd())
}

#[tauri::command]
pub fn system_sim_stop(id: u32) {
    if let Ok(mut g) = SIMS.lock()
        && let Some(m) = g.as_mut()
    {
        m.remove(&id);
    }
}

/// For the smoke test: a template loads, passes its checks and works in the emulator.
pub fn smoke() -> Result<Value, String> {
    let lib = boardit_system::parts::builtin();
    let sys = templates::get("smart-relay").ok_or("no template")?;
    let errors = check::run(&sys, &lib)
        .into_iter()
        .filter(|f| f.level == check::Level::Error)
        .count();
    if errors > 0 {
        return Err(format!("{errors} check errors in the smart-relay template"));
    }
    let ev = [boardit_system::sim::ScriptEvent {
        at_ms: 100,
        node: "n3".into(),
        input: "press".into(),
        value: 1.0,
    }];
    let (_, snap) = boardit_system::sim::run_script(sys, lib, &ev, 400);
    let on = snap.nodes.get("n5").and_then(|m| m.get("on")).cloned();
    if on != Some(Value::Bool(true)) {
        return Err("the relay did not switch in the emulator".into());
    }
    Ok(serde_json::json!({"template": "smart-relay", "relay": true}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn smoke_passes() {
        super::smoke().unwrap();
    }
}

// ---------- VS Code ----------

/// Where VS Code's command line usually is, when it is not on PATH.
fn vscode_cli() -> Option<std::path::PathBuf> {
    let name = if cfg!(windows) { "code.cmd" } else { "code" };
    if let Some(p) = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join(name))
            .find(|f| f.is_file())
    }) {
        return Some(p);
    }
    let mut known: Vec<std::path::PathBuf> = Vec::new();
    if cfg!(windows) {
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            known.push(std::path::Path::new(&l).join("Programs/Microsoft VS Code/bin/code.cmd"));
        }
        for v in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(p) = std::env::var_os(v) {
                known.push(std::path::Path::new(&p).join("Microsoft VS Code/bin/code.cmd"));
            }
        }
    } else if cfg!(target_os = "macos") {
        known.push("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code".into());
    } else {
        known.extend(["/usr/bin/code".into(), "/snap/bin/code".into()]);
    }
    known.into_iter().find(|p| p.is_file())
}

/// The folder each controller's program is written to: `<systems>/<file>.code/<node>/`.
fn code_folder(state: &AppState, file: &str) -> std::path::PathBuf {
    let stem = file.strip_suffix(".json").unwrap_or(file);
    store::dir(&state.data_dir).join(format!("{stem}.code"))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeFolder {
    root: String,
    /// Each controller's own folder (an Arduino sketch folder is named like its .ino).
    nodes: std::collections::BTreeMap<String, String>,
}

/// Writes every controller's program (with the user's edits) into the system's code folder.
#[tauri::command]
pub fn system_code_folder(
    state: State<'_, AppState>,
    file: String,
    system: System,
) -> UiResult<CodeFolder> {
    if file.contains(['/', '\\']) || file.contains("..") {
        return Err(err("bad file name"));
    }
    let root = code_folder(&state, &file);
    let mut nodes = std::collections::BTreeMap::new();
    for p in codegen::generate_all(&system, &lib(&state)) {
        let label = system
            .node(&p.node)
            .map_or(p.node.as_str(), |n| n.label.as_str());
        let dir = root.join(store::slug(label));
        std::fs::create_dir_all(&dir).map_err(err)?;
        let name = p.file.rsplit('/').next().unwrap_or("main.py");
        std::fs::write(dir.join(name), &p.code).map_err(err)?;
        nodes.insert(p.node, dir.to_string_lossy().into_owned());
    }
    std::fs::create_dir_all(&root).map_err(err)?;
    Ok(CodeFolder {
        root: root.to_string_lossy().into_owned(),
        nodes,
    })
}

/// Characters an SSH host, a user and a folder on the board may have here.
fn plain(s: &str, extra: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c) || extra.contains(c))
}

/// Opens a folder in VS Code: on this computer, or on a board over Remote-SSH
/// (`remote` is an SSH host as in ~/.ssh/config or user@host, `path` absolute there).
#[tauri::command]
pub fn system_open_vscode(path: String, remote: Option<String>) -> UiResult<()> {
    let cli = vscode_cli().ok_or_else(|| UiError::new("vscode-missing", "VS Code is not found"))?;
    let mut cmd = std::process::Command::new(cli);
    match remote {
        Some(host) => {
            if !plain(&host, "@") || !path.starts_with('/') || !plain(&path, "/~") {
                return Err(err("bad remote folder"));
            }
            cmd.args([
                "--folder-uri",
                &format!("vscode-remote://ssh-remote+{host}{path}"),
            ]);
        }
        None => {
            if !std::path::Path::new(&path).is_dir() {
                return Err(err("no such folder"));
            }
            cmd.arg(&path);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window for code.cmd.
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map(|_| ()).map_err(err)
}

#[cfg(test)]
mod vscode_tests {
    use super::plain;

    #[test]
    fn remote_folders_are_plain() {
        assert!(plain("alice@192.168.1.50", "@"));
        assert!(plain("garden-pi", "@"));
        assert!(!plain("host;calc", "@"));
        assert!(!plain("a b", "@"));
        assert!(plain("/home/alice/boardit/greenhouse", "/~"));
        assert!(!plain("/home/alice/$(x)", "/~"));
    }
}
