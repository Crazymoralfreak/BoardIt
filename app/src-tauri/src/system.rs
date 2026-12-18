//! The System canvas: systems on disk, the parts library, checks, the emulator, code and
//! the parts list. The canvas edits the system in the window and sends it whole.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use boardit_system::model::{Diff, System};
use boardit_system::parts::PartDef;
use boardit_system::sim::{Event, Sim, Snapshot};
use boardit_system::{bom, check, codegen, edit, store, templates};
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

/// Import a system file from anywhere (shared by a colleague, from git).
#[tauri::command]
pub fn system_import(state: State<'_, AppState>, path: std::path::PathBuf) -> UiResult<String> {
    let text = std::fs::read_to_string(&path).map_err(err)?;
    let sys = System::from_json(&text).map_err(err)?;
    let file = store::new_file(&state.data_dir, &sys.name);
    store::save(&state.data_dir, &file, &sys).map_err(err)?;
    Ok(file)
}

#[tauri::command]
pub fn system_check(state: State<'_, AppState>, system: System) -> Vec<check::Finding> {
    check::run(&system, &lib(&state))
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
