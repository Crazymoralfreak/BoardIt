//! System notifications (updates, board alerts), texts from the shared dictionaries.

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;
use crate::shell::text::text;

pub fn send(app: &AppHandle, title: &str, body: &str) {
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        tracing::warn!("notification: {e}");
    }
}

/// A notification whose texts are dictionary keys in the current language.
pub fn send_key(app: &AppHandle, title_key: &str, body_key: &str, params: &[(&str, &str)]) {
    let lang = app.state::<AppState>().shell.language();
    send(
        app,
        &text(lang, title_key, params),
        &text(lang, body_key, params),
    );
}
