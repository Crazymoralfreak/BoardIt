//! Versioned JSON files written atomically.
//!
//! Every data file is `{"version": N, "data": ...}`. A file written by an
//! older version passes through migrations; a file written by a newer version
//! is refused so that nothing is lost by saving it back.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path} is damaged: {detail}")]
    BadFile { path: PathBuf, detail: String },
    #[error("{path} was written by a newer BoardIt (format {version})")]
    NewerFile { path: PathBuf, version: u64 },
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Upgrades the data of a file from version `from` to version `from + 1`.
pub type Migration = fn(from: u32, data: Value) -> Result<Value>;

/// A migration for formats that have had one version only.
pub fn no_migration(_from: u32, data: Value) -> Result<Value> {
    Ok(data)
}

fn temp_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    path.with_file_name(name)
}

/// Writes a file through a temporary file in the same folder, so a crash
/// leaves either the old content or the new one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let io = |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(io)?;
    }
    let temp = temp_path(path);
    let written = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&temp);
        return Err(io(error));
    }
    Ok(())
}

/// Saves data with its format version.
pub fn save_json<T: Serialize>(path: &Path, version: u32, data: &T) -> Result<()> {
    let document = json!({ "version": version, "data": data });
    let text = serde_json::to_vec_pretty(&document).map_err(|e| StoreError::BadFile {
        path: path.to_path_buf(),
        detail: e.to_string(),
    })?;
    write_atomic(path, &text)
}

/// Loads data, migrating older files. A missing file gives the default value.
pub fn load_json<T>(path: &Path, version: u32, migrate: Migration) -> Result<T>
where
    T: DeserializeOwned + Default,
{
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
        Err(source) => {
            return Err(StoreError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let bad = |detail: String| StoreError::BadFile {
        path: path.to_path_buf(),
        detail,
    };
    let mut document: Value =
        serde_json::from_slice(&text).map_err(|error| bad(error.to_string()))?;
    let stored = document
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| bad("no version".into()))?;
    if stored > u64::from(version) {
        return Err(StoreError::NewerFile {
            path: path.to_path_buf(),
            version: stored,
        });
    }
    let mut data = document
        .get_mut("data")
        .map(Value::take)
        .ok_or_else(|| bad("no data".into()))?;
    for from in (stored as u32)..version {
        data = migrate(from, data)?;
    }
    serde_json::from_value(data).map_err(|error| bad(error.to_string()))
}

/// Loads data and falls back to the default when the file is damaged. The
/// damaged file is kept beside the original with a `.bad` suffix.
pub fn load_or_default<T>(path: &Path, version: u32, migrate: Migration) -> T
where
    T: DeserializeOwned + Default,
{
    match load_json(path, version, migrate) {
        Ok(data) => data,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "data file replaced by defaults");
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            name.push(".bad");
            let _ = fs::rename(path, path.with_file_name(name));
            T::default()
        }
    }
}

#[cfg(test)]
pub(crate) fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "boardit-test-{name}-{}-{}",
        std::process::id(),
        crate::profiles::now_ms()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Sample {
        name: String,
        #[serde(default)]
        count: u32,
    }

    #[allow(clippy::unnecessary_wraps)]
    fn add_count(from: u32, mut data: Value) -> Result<Value> {
        if from == 1 {
            data["count"] = json!(7);
        }
        Ok(data)
    }

    #[test]
    fn round_trip_leaves_no_temp_files() {
        let folder = test_dir("store-rt");
        let path = folder.join("deep").join("sample.json");
        let sample = Sample {
            name: "a".into(),
            count: 3,
        };
        save_json(&path, 1, &sample).unwrap();
        let loaded: Sample = load_json(&path, 1, no_migration).unwrap();
        assert_eq!(loaded, sample);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn missing_file_is_default_and_old_files_migrate() {
        let folder = test_dir("store-mig");
        let loaded: Sample = load_json(&folder.join("none.json"), 1, no_migration).unwrap();
        assert_eq!(loaded, Sample::default());
        let path = folder.join("sample.json");
        fs::write(&path, r#"{"version":1,"data":{"name":"old"}}"#).unwrap();
        let loaded: Sample = load_json(&path, 2, add_count).unwrap();
        assert_eq!(loaded.count, 7);
    }

    #[test]
    fn newer_and_damaged_files_are_set_aside() {
        let folder = test_dir("store-bad");
        let path = folder.join("sample.json");
        fs::write(&path, r#"{"version":9,"data":{"name":"new"}}"#).unwrap();
        assert!(matches!(
            load_json::<Sample>(&path, 2, no_migration),
            Err(StoreError::NewerFile { .. })
        ));
        let loaded: Sample = load_or_default(&path, 2, no_migration);
        assert_eq!(loaded, Sample::default());
        assert!(folder.join("sample.json.bad").exists());

        fs::write(&path, "{ not json").unwrap();
        let _: Sample = load_or_default(&path, 1, no_migration);
        assert!(!path.exists());
        for text in [
            r#"{"data":{}}"#,
            r#"{"version":1}"#,
            r#"{"version":1,"data":{"name":7}}"#,
        ] {
            fs::write(&path, text).unwrap();
            assert!(matches!(
                load_json::<Sample>(&path, 1, no_migration),
                Err(StoreError::BadFile { .. })
            ));
        }
    }
}
