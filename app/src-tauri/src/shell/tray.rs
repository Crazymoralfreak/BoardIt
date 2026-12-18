//! The tray icon: open the window, connect to a saved board, quit.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use super::text::text;
use super::window;
use crate::AppState;

const TRAY_ID: &str = "main";
const OPEN: &str = "open";
const QUIT: &str = "quit";
/// The id of a board item is this and the id of its profile.
const CONNECT: &str = "connect:";
/// More boards than this make the menu hard to read.
const MAX_BOARDS: usize = 12;

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let state = app.state::<AppState>();
    let lang = state.shell.language();
    let mut boards: Vec<(String, String)> = state
        .store
        .lock()
        .expect("store")
        .profiles
        .iter()
        .map(|p| (p.id.clone(), p.name.clone()))
        .collect();
    boards.truncate(MAX_BOARDS);

    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(
        app,
        OPEN,
        text(lang, "native.tray.open", &[]),
        true,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    if boards.is_empty() {
        menu.append(&MenuItem::new(
            app,
            text(lang, "native.tray.noBoards", &[]),
            false,
            None::<&str>,
        )?)?;
    }
    for (id, name) in boards {
        // An ampersand marks the letter of a shortcut in a menu of Windows.
        let name = name.replace('&', "&&");
        menu.append(&MenuItem::with_id(
            app,
            format!("{CONNECT}{id}"),
            text(lang, "native.tray.connect", &[("name", &name)]),
            true,
            None::<&str>,
        )?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        QUIT,
        text(lang, "native.tray.quit", &[]),
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        OPEN => window::show_main(app),
        QUIT => super::quit(app),
        other => {
            if let Some(profile) = other.strip_prefix(CONNECT) {
                window::show_main(app);
                let _ = app.emit("tray:connect", profile.to_owned());
            }
        }
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let menu_bar = cfg!(target_os = "macos");
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("BoardIt")
        .menu(&build_menu(app)?)
        .show_menu_on_left_click(menu_bar)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(move |tray, event| {
            if !menu_bar
                && let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
            {
                window::show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Rebuilds the menu after the boards or the language changed.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match build_menu(app) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(e) => tracing::warn!("tray menu: {e}"),
    }
}
