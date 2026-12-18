//! Systems on disk: `<data>/systems/<name>.boardit-system.json`, with the earlier
//! versions of each kept in `.history/` for the comparison.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::model::System;

pub const EXT: &str = ".boardit-system.json";
const HISTORY_KEEP: usize = 20;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub file: String,
    pub name: String,
    pub modified_ms: u64,
    pub nodes: usize,
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("systems")
}

/// A file name from a system name: letters and digits kept, the rest becomes "-".
pub fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                '-'
            }
        })
        .collect();
    let s = s
        .split('-')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let s: String = s.chars().take(60).collect();
    if s.is_empty() { "system".into() } else { s }
}

fn ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// Only plain file names inside the systems folder.
fn checked(data_dir: &Path, file: &str) -> Result<PathBuf, String> {
    if file.is_empty() || file.contains(['/', '\\']) || file.contains("..") || !file.ends_with(EXT)
    {
        return Err(format!("bad system file name: {file}"));
    }
    Ok(dir(data_dir).join(file))
}

pub fn list(data_dir: &Path) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(dir(data_dir)) else {
        return Vec::new();
    };
    let mut v: Vec<Entry> = rd
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            if !file.ends_with(EXT) {
                return None;
            }
            let text = std::fs::read_to_string(e.path()).ok()?;
            let sys = System::from_json(&text).ok()?;
            Some(Entry {
                modified_ms: e
                    .metadata()
                    .and_then(|m| m.modified())
                    .map(ms)
                    .unwrap_or_default(),
                file,
                name: sys.name,
                nodes: sys.nodes.len(),
            })
        })
        .collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.modified_ms));
    v
}

pub fn load(data_dir: &Path, file: &str) -> Result<System, String> {
    let p = checked(data_dir, file)?;
    let text = std::fs::read_to_string(&p).map_err(|e| format!("{file}: {e}"))?;
    System::from_json(&text).map_err(|e| e.to_string())
}

/// Save; the version being replaced goes to the history first (when it differs).
pub fn save(data_dir: &Path, file: &str, sys: &System) -> Result<(), String> {
    let p = checked(data_dir, file)?;
    std::fs::create_dir_all(dir(data_dir)).map_err(|e| e.to_string())?;
    let text = sys.to_json();
    if let Ok(old) = std::fs::read_to_string(&p)
        && old != text
    {
        let h = dir(data_dir).join(".history");
        let _ = std::fs::create_dir_all(&h);
        let stamp = ms(SystemTime::now());
        let _ = std::fs::write(h.join(format!("{file}.{stamp}")), old);
        prune(&h, file);
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

fn prune(h: &Path, file: &str) {
    let mut v = versions_in(h, file);
    while v.len() > HISTORY_KEEP {
        let (_, p) = v.remove(v.len() - 1);
        let _ = std::fs::remove_file(p);
    }
}

fn versions_in(h: &Path, file: &str) -> Vec<(u64, PathBuf)> {
    let prefix = format!("{file}.");
    let mut v: Vec<(u64, PathBuf)> = std::fs::read_dir(h)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let stamp = n.strip_prefix(&prefix)?.parse().ok()?;
            Some((stamp, e.path()))
        })
        .collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.0));
    v
}

/// Earlier versions of a system, newest first (their save times).
pub fn versions(data_dir: &Path, file: &str) -> Vec<u64> {
    versions_in(&dir(data_dir).join(".history"), file)
        .into_iter()
        .map(|(t, _)| t)
        .collect()
}

pub fn version(data_dir: &Path, file: &str, stamp: u64) -> Result<System, String> {
    checked(data_dir, file)?;
    let p = dir(data_dir)
        .join(".history")
        .join(format!("{file}.{stamp}"));
    let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    System::from_json(&text).map_err(|e| e.to_string())
}

pub fn remove(data_dir: &Path, file: &str) -> Result<(), String> {
    let p = checked(data_dir, file)?;
    std::fs::remove_file(p).map_err(|e| e.to_string())
}

/// A free file name for a new system called `name`.
pub fn new_file(data_dir: &Path, name: &str) -> String {
    let base = slug(name);
    (1..)
        .map(|i| {
            if i == 1 {
                format!("{base}{EXT}")
            } else {
                format!("{base}-{i}{EXT}")
            }
        })
        .find(|f| !dir(data_dir).join(f).exists())
        .expect("names")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_list_history() {
        let d = std::env::temp_dir().join(format!("boardit-systems-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut s = crate::templates::get("alarm").unwrap();
        let f = new_file(&d, &s.name);
        assert_eq!(f, format!("охранная-сигнализация{EXT}"));
        save(&d, &f, &s).unwrap();
        s.remove_node("n3");
        save(&d, &f, &s).unwrap();
        assert_eq!(list(&d).len(), 1);
        let v = versions(&d, &f);
        assert_eq!(v.len(), 1);
        let old = version(&d, &f, v[0]).unwrap();
        assert_eq!(old.nodes.len(), s.nodes.len() + 1);
        assert!(load(&d, "../x.boardit-system.json").is_err());
        remove(&d, &f).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }
}
