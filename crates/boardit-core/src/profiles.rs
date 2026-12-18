//! Saved connection profiles ("Мои" group). Stored as JSON in the data dir.
//! Never holds passwords or key material: only paths to key files.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::MacAddr;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileSource {
    /// Imported from `~/.ssh/config`; `ssh_alias` names the Host block.
    SshConfig,
    Manual,
    /// Saved after connecting to a discovered board.
    Discovered,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    #[serde(default)]
    pub identity_files: Vec<PathBuf>,
    #[serde(default)]
    pub host_key_alias: Option<String>,
    #[serde(default)]
    pub ssh_alias: Option<String>,
    pub source: ProfileSource,
    /// Links the profile to a discovered device, so the card shows it as online.
    #[serde(default)]
    pub mac: Option<MacAddr>,
    #[serde(default)]
    pub last_address: Option<IpAddr>,
    #[serde(default)]
    pub last_connected_ms: Option<u64>,
    /// What the board turned out to be on its last connection (icon and model in the list).
    #[serde(default)]
    pub board: Option<crate::board::BoardProfile>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("p{nanos:x}")
}

impl Profile {
    pub fn new(name: impl Into<String>, host: impl Into<String>, user: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            host: host.into(),
            port: 22,
            user: user.into(),
            identity_files: Vec::new(),
            host_key_alias: None,
            ssh_alias: None,
            source: ProfileSource::Manual,
            mac: None,
            last_address: None,
            last_connected_ms: None,
            board: None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("profiles file {0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("profiles file {0} is corrupt: {1}")]
    Parse(PathBuf, serde_json::Error),
}

#[derive(Debug)]
pub struct ProfileStore {
    path: PathBuf,
    pub profiles: Vec<Profile>,
}

impl ProfileStore {
    /// Load `<dir>/profiles.json`; a missing file is an empty store.
    pub fn load(dir: &Path) -> Result<Self, StoreError> {
        let path = dir.join("profiles.json");
        let profiles = match std::fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).map_err(|e| StoreError::Parse(path.clone(), e))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(StoreError::Io(path, e)),
        };
        Ok(Self { path, profiles })
    }

    /// Write atomically (temp file + rename) so a crash never leaves a half-written file.
    /// A store with no profiles that saves to `dir` (used when the file is unreadable).
    pub fn empty(dir: &Path) -> Self {
        Self {
            path: dir.join("profiles.json"),
            profiles: Vec::new(),
        }
    }

    pub fn save(&self) -> Result<(), StoreError> {
        let io = |e| StoreError::Io(self.path.clone(), e);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(&self.profiles).expect("profiles serialize");
        std::fs::write(&tmp, json).map_err(io)?;
        std::fs::rename(&tmp, &self.path).map_err(io)
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Profile> {
        self.profiles.iter_mut().find(|p| p.id == id)
    }

    /// Find by id, name or ssh alias (what a user types on the command line).
    pub fn find(&self, key: &str) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.id == key || p.name == key || p.ssh_alias.as_deref() == Some(key))
    }

    /// Insert or replace by id.
    pub fn upsert(&mut self, profile: Profile) {
        match self.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(slot) => *slot = profile,
            None => self.profiles.push(profile),
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        before != self.profiles.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("boardit-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = ProfileStore::load(&dir).unwrap();
        assert!(store.profiles.is_empty());

        let mut p = Profile::new("pi-field-01", "192.168.1.42", "pi");
        p.ssh_alias = Some("field".into());
        p.mac = Some("2c:cf:67:00:00:01".parse().unwrap());
        let id = p.id.clone();
        store.upsert(p);
        store.save().unwrap();

        let store = ProfileStore::load(&dir).unwrap();
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.find("field").unwrap().id, id);
        assert_eq!(store.find("pi-field-01").unwrap().id, id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upsert_replaces_and_remove_works() {
        let dir = std::env::temp_dir();
        let mut store = ProfileStore {
            path: dir.join("unused.json"),
            profiles: vec![],
        };
        let mut p = Profile::new("a", "h", "u");
        store.upsert(p.clone());
        p.name = "b".into();
        store.upsert(p.clone());
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.profiles[0].name, "b");
        assert!(store.remove(&p.id));
        assert!(!store.remove(&p.id));
    }
}
