//! Per-OS application directories (config, data, logs).

use std::path::PathBuf;

use directories::ProjectDirs;

fn project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("dev", "BoardIt", "BoardIt")
}

/// Windows: `%LOCALAPPDATA%\BoardIt\BoardIt\data\logs`,
/// macOS: `~/Library/Application Support/dev.BoardIt.BoardIt/logs`,
/// Linux: `~/.local/share/boardit/logs`.
pub fn log_dir() -> Option<PathBuf> {
    project_dirs().map(|d| d.data_local_dir().join("logs"))
}

/// Names a data folder to use instead of the usual one: for demos, screenshots and tests that
/// must not see the user's own boards. Such a run also skips importing `~/.ssh/config`.
pub const DATA_DIR_ENV: &str = "BOARDIT_DATA_DIR";

/// The folder from [`DATA_DIR_ENV`], when it is set.
pub fn data_dir_override() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Saved profiles and device history. Never holds secrets: those go to the OS keyring.
pub fn data_dir() -> Option<PathBuf> {
    data_dir_override().or_else(|| project_dirs().map(|d| d.data_dir().to_path_buf()))
}
