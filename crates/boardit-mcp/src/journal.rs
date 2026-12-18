//! What agents did: one JSON line per tool call in `agent-log.jsonl`.
//! The "Agents" page shows it. Secrets are cut out before writing.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE: &str = "agent-log.jsonl";
const KEEP: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub at_ms: u64,
    pub client: String,
    pub tool: String,
    pub board: String,
    /// ok, error, denied, off
    pub outcome: String,
    pub detail: String,
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

pub fn append(data_dir: &Path, mut entry: Entry) {
    entry.detail = boardit_core::logging::redact(&entry.detail).into_owned();
    if entry.detail.chars().count() > 300 {
        entry.detail = entry.detail.chars().take(300).collect::<String>() + "…";
    }
    let Ok(line) = serde_json::to_string(&entry) else {
        return;
    };
    let p = path(data_dir);
    let mut lines: Vec<String> = std::fs::read_to_string(&p)
        .map(|t| t.lines().map(str::to_owned).collect())
        .unwrap_or_default();
    lines.push(line);
    if lines.len() > KEEP {
        lines.drain(..lines.len() - KEEP);
    }
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(&p, lines.join("\n") + "\n");
}

/// Newest first.
pub fn recent(data_dir: &Path, limit: usize) -> Vec<Entry> {
    let text = std::fs::read_to_string(path(data_dir)).unwrap_or_default();
    text.lines()
        .rev()
        .filter_map(|l| serde_json::from_str(l).ok())
        .take(limit)
        .collect()
}

pub fn clear(data_dir: &Path) {
    let _ = std::fs::remove_file(path(data_dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_and_hides_secrets() {
        let dir =
            std::env::temp_dir().join(format!("boardit-journal-{}", crate::bridge::new_token()));
        for i in 0..(KEEP + 5) {
            append(
                &dir,
                Entry {
                    at_ms: i as u64,
                    client: "c".into(),
                    tool: "t".into(),
                    board: "b".into(),
                    outcome: "ok".into(),
                    detail: "password=hunter2".into(),
                },
            );
        }
        let all = recent(&dir, 10_000);
        assert_eq!(all.len(), KEEP);
        assert_eq!(all[0].at_ms, (KEEP + 4) as u64);
        assert!(!all[0].detail.contains("hunter2"));
        clear(&dir);
        assert!(recent(&dir, 10).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
