//! Updates from the GitHub releases of BoardIt, checked only when the setting
//! allows it or the user presses "Check for updates".
//!
//! A check only tells that a newer version exists; nothing is downloaded until
//! the user agrees. Then the new installer is downloaded, its signature is
//! checked and it is run; the installer starts BoardIt again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use boardit_core::settings::UpdateChannel;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::AppState;
use crate::error::{UiError, UiResult};

/// The check must not compete with the start of the application.
const STARTUP_DELAY: Duration = Duration::from_secs(5);
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// The newest release, pre-releases included, kept in the permanent release
/// `beta-channel` that the release workflow refreshes.
const BETA_ENDPOINT: &str =
    "https://github.com/Crazymoralfreak/BoardIt/releases/download/beta-channel/latest.json";
const STABLE_ENDPOINT: &str =
    "https://github.com/Crazymoralfreak/BoardIt/releases/latest/download/latest.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub state: UpdateState,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub downloaded: u64,
    pub total: u64,
    /// The copy cannot replace itself (a development build or a portable copy).
    pub portable: bool,
    /// Why the last check or installation failed.
    pub error: Option<String>,
}

/// True for a copy put in place by an installer.
fn installed_copy() -> bool {
    if cfg!(debug_assertions) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    if cfg!(target_os = "windows") {
        exe.parent()
            .is_some_and(|dir| dir.join("uninstall.exe").is_file())
    } else if cfg!(target_os = "macos") {
        exe.ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .is_some_and(|app| !app.starts_with("/Volumes/"))
    } else {
        // An AppImage replaces itself; other Linux packages come from the package manager.
        std::env::var_os("APPIMAGE").is_some()
    }
}

pub struct Tracker {
    status: Mutex<UpdateStatus>,
    busy: AtomicBool,
    found: Mutex<Option<Update>>,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            status: Mutex::new(UpdateStatus {
                state: UpdateState::Idle,
                version: None,
                notes: None,
                downloaded: 0,
                total: 0,
                portable: !installed_copy(),
                error: None,
            }),
            busy: AtomicBool::new(false),
            found: Mutex::new(None),
        }
    }
}

impl Tracker {
    pub fn status(&self) -> UpdateStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn change(&self, change: impl FnOnce(&mut UpdateStatus)) -> UpdateStatus {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut status);
        status.clone()
    }
}

fn tracker(app: &AppHandle) -> &Tracker {
    &app.state::<AppState>().inner().updates
}

fn emit(app: &AppHandle, status: &UpdateStatus) {
    let _ = app.emit("update:status", status);
}

fn set(app: &AppHandle, state: UpdateState, version: Option<&str>, error: Option<String>) {
    let status = tracker(app).change(|s| {
        s.state = state;
        s.version = version.map(str::to_owned);
        s.error = error;
        if version.is_none() {
            s.notes = None;
        }
    });
    emit(app, &status);
}

/// Runs one piece of work with updates at a time; a second request is dropped.
fn alone<F>(app: AppHandle, work: fn(AppHandle) -> F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    tauri::async_runtime::spawn(async move {
        if tracker(&app).busy.swap(true, Ordering::SeqCst) {
            return;
        }
        work(app.clone()).await;
        tracker(&app).busy.store(false, Ordering::SeqCst);
    });
}

async fn find(app: &AppHandle) -> Result<Option<Update>, String> {
    let channel = app.state::<AppState>().shell.get().update_channel;
    let endpoints: Vec<Url> = match channel {
        UpdateChannel::Beta => vec![BETA_ENDPOINT, STABLE_ENDPOINT],
        UpdateChannel::Stable => vec![STABLE_ENDPOINT],
    }
    .into_iter()
    .filter_map(|e| Url::parse(e).ok())
    .collect();
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .endpoints(endpoints)
        .and_then(|b| b.build())
        .map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| e.to_string())
}

async fn check(app: AppHandle) {
    set(&app, UpdateState::Checking, None, None);
    match find(&app).await {
        Ok(Some(update)) => {
            let version = update.version.clone();
            tracing::info!(%version, "update found");
            tracker(&app).change(|s| {
                s.notes.clone_from(&update.body);
                s.downloaded = 0;
                s.total = 0;
            });
            *tracker(&app)
                .found
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(update);
            set(&app, UpdateState::Available, Some(&version), None);
            let skipped = app.state::<AppState>().shell.get().skipped_version == version;
            if !skipped {
                crate::notify::send_key(
                    &app,
                    "native.notify.updateTitle",
                    "native.notify.updateText",
                    &[("version", &version)],
                );
            }
        }
        Ok(None) => set(&app, UpdateState::UpToDate, None, None),
        Err(error) => {
            tracing::info!("update check failed: {error}");
            set(&app, UpdateState::Failed, None, Some(error));
        }
    }
}

async fn install(app: AppHandle) {
    let found = tracker(&app)
        .found
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let found = match found {
        Some(u) => Some(u),
        None => find(&app).await.ok().flatten(),
    };
    let Some(mut update) = found else {
        set(&app, UpdateState::Failed, None, Some("no update".into()));
        return;
    };
    let version = update.version.clone();
    tracker(&app).change(|s| {
        s.downloaded = 0;
        s.total = 0;
    });
    set(&app, UpdateState::Downloading, Some(&version), None);
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let progress_app = app.clone();
    let progress = move |chunk: usize, total: Option<u64>| {
        let status = tracker(&progress_app).change(|s| {
            s.downloaded += chunk as u64;
            s.total = total.unwrap_or(0);
        });
        emit(&progress_app, &status);
    };
    // The signature is checked inside download, before anything runs.
    let bytes = match update.download(progress, || {}).await {
        Ok(bytes) => bytes,
        Err(e) => {
            set(
                &app,
                UpdateState::Failed,
                Some(&version),
                Some(e.to_string()),
            );
            return;
        }
    };
    set(&app, UpdateState::Installing, Some(&version), None);
    if let Err(e) = update.install(&bytes) {
        set(
            &app,
            UpdateState::Failed,
            Some(&version),
            Some(e.to_string()),
        );
        return;
    }
    // Windows: the installer took over. macOS / AppImage: start the new copy.
    app.restart();
}

/// The check at startup, after a short delay, only when the settings allow it.
pub fn check_at_startup(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        if app.state::<AppState>().shell.get().check_updates {
            alone(app, check);
        }
    });
}

#[tauri::command]
pub fn update_status(state: State<'_, AppState>) -> UpdateStatus {
    state.updates.status()
}

#[tauri::command]
pub fn update_check(app: AppHandle) {
    alone(app, check);
}

#[tauri::command]
pub fn update_install(app: AppHandle, state: State<'_, AppState>) -> UiResult<()> {
    if state.updates.status().portable {
        return Err(UiError::new("updatePortable", "portable copy"));
    }
    alone(app, install);
    Ok(())
}

/// "Skip this version": it is no longer offered at startup.
#[tauri::command]
pub fn update_skip(app: AppHandle, state: State<'_, AppState>, version: String) -> UiResult<()> {
    let (old, new) = state.shell.update(|s| s.skipped_version = version)?;
    crate::shell::apply(&app, &old, &new);
    Ok(())
}
