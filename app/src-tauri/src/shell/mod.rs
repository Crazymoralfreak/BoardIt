//! The application shell: settings, the main window, zoom, the tray,
//! autostart and the single running copy. Same behaviour as the other
//! "It" apps (ClipIt, ClickIt, PixelIt).

pub mod text;
pub mod tray;
pub mod window;

use std::path::PathBuf;
use std::sync::Mutex;

use boardit_core::settings::Settings;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::AppState;
use crate::error::{UiError, UiResult};

/// Passed by the system when BoardIt starts with the user session.
pub const AUTOSTART_FLAG: &str = "--autostart";

const CHANGELOG_EN: &str = include_str!("../../../../CHANGELOG.md");
const CHANGELOG_RU: &str = include_str!("../../../../CHANGELOG.ru.md");

/// Settings kept in memory and on disk.
pub struct Shell {
    pub data_dir: PathBuf,
    pub settings: Mutex<Settings>,
}

impl Shell {
    pub fn load(data_dir: PathBuf) -> Self {
        let settings = Settings::load(&data_dir);
        Self {
            data_dir,
            settings: Mutex::new(settings),
        }
    }

    pub fn get(&self) -> Settings {
        self.settings.lock().expect("settings").clone()
    }

    /// Changes the settings and writes them, returning the old and the new value.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> UiResult<(Settings, Settings)> {
        let mut guard = self.settings.lock().expect("settings");
        let old = guard.clone();
        change(&mut guard);
        guard.normalize();
        if *guard != old {
            guard
                .save(&self.data_dir)
                .map_err(|e| UiError::new("settings", e))?;
        }
        Ok((old, guard.clone()))
    }

    /// The language shown: the chosen one, or the one of the system.
    pub fn language(&self) -> &'static str {
        resolve_language(&self.get().language)
    }
}

/// `ru` or `en`; an empty choice follows the system.
pub fn resolve_language(choice: &str) -> &'static str {
    match choice {
        "ru" => "ru",
        "en" => "en",
        _ => system_language(),
    }
}

fn system_language() -> &'static str {
    let locale = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    if locale.starts_with("ru") { "ru" } else { "en" }
}

fn platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    language: &'static str,
    system_language: &'static str,
    platform: &'static str,
    log_dir: Option<String>,
    data_dir: String,
}

/// Version, language and folders, shown in the status bar and "About".
#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        language: state.shell.language(),
        system_language: system_language(),
        platform: platform(),
        log_dir: boardit_core::paths::log_dir().map(|p| p.display().to_string()),
        data_dir: state.data_dir.display().to_string(),
    }
}

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings {
    state.shell.get()
}

/// Saves the settings from the settings page and applies what changed.
#[tauri::command]
pub fn settings_set(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> UiResult<Settings> {
    let (old, new) = state.shell.update(|current| {
        // The window keeps its own size; the page does not send it back.
        let window = (
            current.window_remembered,
            current.window_width,
            current.window_height,
            current.window_x,
            current.window_y,
            current.window_maximized,
        );
        *current = settings;
        (
            current.window_remembered,
            current.window_width,
            current.window_height,
            current.window_x,
            current.window_y,
            current.window_maximized,
        ) = window;
    })?;
    apply(&app, &old, &new);
    Ok(new)
}

/// Ctrl+= / Ctrl+- / Ctrl+0: `direction` is 1, -1 or 0 (reset).
#[tauri::command]
pub fn zoom_step(app: AppHandle, state: State<'_, AppState>, direction: i8) -> UiResult<u16> {
    let (old, new) = state.shell.update(|s| {
        s.ui_scale = match direction {
            0 => 100,
            d => s.step_scale(d > 0),
        };
    })?;
    apply(&app, &old, &new);
    Ok(new.ui_scale)
}

#[tauri::command]
pub fn changelog(state: State<'_, AppState>) -> &'static str {
    if state.shell.language() == "ru" {
        CHANGELOG_RU
    } else {
        CHANGELOG_EN
    }
}

#[tauri::command]
pub fn reveal_logs() -> UiResult<()> {
    let dir =
        boardit_core::paths::log_dir().ok_or_else(|| UiError::new("logs", "no log folder"))?;
    open_folder(&dir)
}

#[tauri::command]
pub fn reveal_data(state: State<'_, AppState>) -> UiResult<()> {
    open_folder(&state.data_dir)
}

fn open_folder(dir: &std::path::Path) -> UiResult<()> {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| UiError::new("open", e))
}

#[tauri::command]
pub fn app_quit(app: AppHandle) {
    quit(&app);
}

/// Saves the window and leaves.
pub fn quit(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(window::MAIN) {
        window::remember(&window, true);
    }
    app.exit(0);
}

/// Puts the effects of a settings change into place.
pub fn apply(app: &AppHandle, old: &Settings, new: &Settings) {
    if old.integrations != new.integrations {
        crate::integrations::apply(app, &new.integrations);
    }
    if old.gpio_api != new.gpio_api || old.gpio_api_port != new.gpio_api_port {
        crate::gpio_api::apply(app, new.gpio_api, new.gpio_api_port);
    }
    if old.ui_scale != new.ui_scale {
        window::apply_zoom(app, new.ui_scale);
    }
    if old.discover_all_hosts != new.discover_all_hosts {
        let on = !new.discover_all_hosts;
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<crate::AppState>();
            if let Some(d) = state.discovery.lock().await.as_ref() {
                d.set_boards_only(on);
            }
        });
    }
    if old.autostart != new.autostart {
        let manager = app.autolaunch();
        let switched = if new.autostart {
            manager.enable()
        } else {
            manager.disable()
        };
        if let Err(e) = switched {
            tracing::warn!("autostart: {e}");
        }
    }
    if old.language != new.language {
        tray::refresh(app);
    }
    let _ = app.emit("settings:changed", new);
}

/// Called once the app is built.
pub fn setup(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.shell.get();
    // The system may have lost the autostart entry (or the user removed it).
    // A smoke test has throwaway settings and must not change the installed copy's entry.
    if !crate::smoke::active()
        && let Ok(enabled) = app.autolaunch().is_enabled()
        && enabled != settings.autostart
    {
        let manager = app.autolaunch();
        let _ = if settings.autostart {
            manager.enable()
        } else {
            manager.disable()
        };
    }
    if let Err(e) = tray::create(app) {
        tracing::warn!("tray: {e}");
    }
    let autostarted = std::env::args().any(|a| a == AUTOSTART_FLAG);
    if let Some(main) = app.get_webview_window(window::MAIN) {
        window::restore(app, &main);
        window::apply_zoom(app, settings.ui_scale);
        if !settings.start_minimized && !autostarted {
            window::show(&main);
        }
    }
}

/// A second copy was started: bring this one forward instead.
pub fn second_instance(app: &AppHandle, arguments: &[String]) {
    if arguments.iter().any(|a| a == AUTOSTART_FLAG) {
        return;
    }
    window::show_main(app);
}

/// A named document of the interface (layout, snippets, projects, wiring, notes).
#[tauri::command]
pub fn doc_get(state: State<'_, AppState>, name: String) -> serde_json::Value {
    boardit_core::docs::load(&state.data_dir, &name)
}

#[tauri::command]
pub fn doc_set(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    value: serde_json::Value,
) -> UiResult<()> {
    boardit_core::docs::save(&state.data_dir, &name, &value)
        .map_err(|e| UiError::new("docs", e))?;
    let _ = app.emit("doc:changed", &name);
    Ok(())
}
