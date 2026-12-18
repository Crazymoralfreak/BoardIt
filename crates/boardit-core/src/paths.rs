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

/// Saved profiles and device history. Never holds secrets: those go to the OS keyring.
pub fn data_dir() -> Option<PathBuf> {
    project_dirs().map(|d| d.data_dir().to_path_buf())
}
