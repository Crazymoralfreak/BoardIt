use serde::Serialize;

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    log_dir: Option<String>,
}

/// Version and log location, shown in the status bar and used to check the UI ↔ core bridge.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        log_dir: boardit_core::paths::log_dir().map(|p| p.display().to_string()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let log_dir = boardit_core::paths::log_dir();
    let _log = boardit_core::logging::init("boardit", log_dir.as_deref(), "info");
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "BoardIt starting");

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("error while running BoardIt");
}
