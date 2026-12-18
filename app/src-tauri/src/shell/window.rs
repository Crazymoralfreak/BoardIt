//! The main window: its remembered size and place, zoom, and what closing does.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use boardit_core::settings::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewWindow, Window, WindowEvent};

use crate::AppState;

pub const MAIN: &str = "main";

/// A drag reports many sizes; the settings are written once it has settled.
const SAVE_PAUSE: Duration = Duration::from_millis(400);

static LAST_SAVE: AtomicU64 = AtomicU64::new(0);
static SAVE_WAITING: AtomicBool = AtomicBool::new(false);

pub fn show(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        show(&window);
    }
}

/// Zoom of the whole interface, `percent` of the natural size.
pub fn apply_zoom(app: &AppHandle, percent: u16) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.set_zoom(f64::from(percent) / 100.0);
    }
}

/// Puts a stored size back before the window is shown.
pub fn restore(app: &AppHandle, window: &WebviewWindow) {
    let settings = app.state::<AppState>().shell.get();
    if !settings.window_remembered {
        return;
    }
    let width = f64::from(settings.window_width.max(MIN_WINDOW_WIDTH));
    let height = f64::from(settings.window_height.max(MIN_WINDOW_HEIGHT));
    let _ = window.set_size(LogicalSize::new(width, height));
    if on_screen(window, settings.window_x, settings.window_y, width, height) {
        let _ = window.set_position(LogicalPosition::new(
            f64::from(settings.window_x),
            f64::from(settings.window_y),
        ));
    }
    if settings.window_maximized {
        let _ = window.maximize();
    }
}

/// Writes the current size. A drag writes once it has settled; closing writes at once.
pub fn remember(window: &WebviewWindow, immediate: bool) {
    if immediate {
        save(window);
        return;
    }
    let now = millis();
    if now.saturating_sub(LAST_SAVE.load(Ordering::Relaxed)) >= SAVE_PAUSE.as_millis() as u64 {
        save(window);
        return;
    }
    if SAVE_WAITING.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = window.app_handle().clone();
    thread::spawn(move || {
        thread::sleep(SAVE_PAUSE);
        SAVE_WAITING.store(false, Ordering::Relaxed);
        if let Some(window) = app.get_webview_window(MAIN) {
            save(&window);
        }
    });
}

fn save(window: &WebviewWindow) {
    // A minimized or hidden window reports a place far off the screen.
    if window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(true) {
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
    let maximized = window.is_maximized().unwrap_or(false);
    let size = window.inner_size().ok();
    let place = window.outer_position().ok();
    LAST_SAVE.store(millis(), Ordering::Relaxed);
    let state = window.app_handle().state::<AppState>();
    let _ = state.shell.update(|settings| {
        settings.window_remembered = true;
        settings.window_maximized = maximized;
        // A maximized window reports the screen size. Keep the size it had before.
        if maximized {
            return;
        }
        if let Some(size) = size {
            settings.window_width = (f64::from(size.width) / scale).round() as u32;
            settings.window_height = (f64::from(size.height) / scale).round() as u32;
        }
        if let Some(place) = place {
            settings.window_x = (f64::from(place.x) / scale).round() as i32;
            settings.window_y = (f64::from(place.y) / scale).round() as i32;
        }
    });
}

/// Whether the title bar would land on a connected screen.
fn on_screen(window: &WebviewWindow, x: i32, y: i32, width: f64, height: f64) -> bool {
    let Ok(monitors) = window.available_monitors() else {
        return true;
    };
    if monitors.is_empty() {
        return true;
    }
    let right = f64::from(x) + width;
    let bottom = f64::from(y) + height.min(80.0);
    monitors.iter().any(|monitor| {
        let scale = monitor.scale_factor().max(0.1);
        let left = f64::from(monitor.position().x) / scale;
        let top = f64::from(monitor.position().y) / scale;
        let far = left + f64::from(monitor.size().width) / scale;
        let low = top + f64::from(monitor.size().height) / scale;
        right > left + 80.0 && f64::from(x) < far - 80.0 && bottom > top && f64::from(y) < low
    })
}

fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| u64::try_from(t.as_millis()).unwrap_or(u64::MAX))
}

/// Size, place and closing of the main window.
pub fn on_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN {
        return;
    }
    let app = window.app_handle();
    let Some(main) = app.get_webview_window(MAIN) else {
        return;
    };
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => remember(&main, false),
        WindowEvent::CloseRequested { api, .. } => {
            remember(&main, true);
            if app.state::<AppState>().shell.get().close_to_tray {
                api.prevent_close();
                let _ = main.hide();
            } else {
                // Without the window nothing is left to show: quit, tray included.
                app.exit(0);
            }
        }
        _ => {}
    }
}
