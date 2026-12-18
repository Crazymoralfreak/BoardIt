//! `BoardIt --smoke-test`: start the real app, let the interface check itself, report, exit.
//!
//! CI runs the release build this way on every platform. The app uses a fresh data folder in
//! the temp directory, does not hand over to (or touch the autostart entry of) an installed
//! copy, and does not check for updates. The interface reports through `smoke_report` once it
//! has rendered; the backend adds its own checks and the process exits with 0 when all passed.
//! If the interface never reports (a blank window, a script that failed to load), a watchdog
//! ends the run with an error.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Value, json};
use tauri::AppHandle;

pub const FLAG: &str = "--smoke-test";
/// How long the interface has to render and report.
const DEADLINE: Duration = Duration::from_secs(90);

static ACTIVE: OnceLock<bool> = OnceLock::new();

/// True when the app was started with `--smoke-test`.
pub fn active() -> bool {
    *ACTIVE.get_or_init(|| std::env::args().any(|a| a == FLAG))
}

/// A data folder of its own for this run, so a smoke test never reads or changes real profiles.
pub fn data_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("boardit-smoke-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Ends the run with an error if the interface has not reported in time.
pub fn start_watchdog() {
    std::thread::spawn(|| {
        std::thread::sleep(DEADLINE);
        finish(&json!({
            "ok": false,
            "error": format!("the interface did not report within {} s", DEADLINE.as_secs()),
        }));
        std::process::exit(2);
    });
}

/// Prints the report (and writes it to `BOARDIT_SMOKE_OUT` when set).
fn finish(report: &Value) {
    let line = format!("BOARDIT_SMOKE {report}");
    println!("{line}");
    if let Ok(path) = std::env::var("BOARDIT_SMOKE_OUT") {
        let _ = std::fs::write(path, format!("{line}\n"));
    }
    if report["ok"] == true {
        tracing::info!("smoke test passed");
    } else {
        tracing::error!(%report, "smoke test failed");
    }
}

/// Backend checks: the parts the window relies on that do not need a board.
async fn backend_checks() -> Vec<(String, Result<(), String>)> {
    let mut out = Vec::new();

    let state = crate::gpio::virtual_call(&boardit_gpio::protocol::Request::State).await;
    out.push((
        "virtual board answers".into(),
        match state["ok"].as_bool() {
            Some(true)
                if state["state"]["pins"]
                    .as_array()
                    .is_some_and(|p| !p.is_empty()) =>
            {
                Ok(())
            }
            _ => Err(state.to_string()),
        },
    ));

    out.push((
        "System template passes checks and runs".into(),
        crate::system::smoke().map(|_| ()),
    ));

    let header = boardit_gpio::header::pins();
    out.push((
        "40-pin header map".into(),
        if header.len() == 40 {
            Ok(())
        } else {
            Err(format!("{} pins", header.len()))
        },
    ));

    let defaults = boardit_core::settings::Settings::default();
    out.push((
        "default settings are valid".into(),
        serde_json::to_value(&defaults)
            .map(|_| ())
            .map_err(|e| e.to_string()),
    ));
    out
}

#[tauri::command]
pub fn smoke_mode() -> bool {
    active()
}

/// The interface's report; the backend adds its checks, prints the result and quits.
#[tauri::command]
pub async fn smoke_report(app: AppHandle, report: Value) -> Result<(), String> {
    if !active() {
        return Err("not a smoke test".into());
    }
    let mut checks = report["checks"].as_array().cloned().unwrap_or_default();
    for (name, result) in backend_checks().await {
        checks.push(match result {
            Ok(()) => json!({"name": name, "ok": true}),
            Err(e) => json!({"name": name, "ok": false, "error": e}),
        });
    }
    let ui_ok = report["ok"].as_bool().unwrap_or(false);
    let all_ok = ui_ok && checks.iter().all(|c| c["ok"] == true);
    finish(&json!({
        "ok": all_ok,
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "checks": checks,
        "errors": report["errors"],
    }));
    let _ = std::fs::remove_dir_all(data_dir());
    app.exit(if all_ok { 0 } else { 1 });
    Ok(())
}
