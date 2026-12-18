//! Named JSON documents of the interface: the split layout, snippets, projects,
//! wiring diagrams and notes of boards. Each one is `data/ui/<name>.json` in
//! the versioned store format; the interface owns their content.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::store::{self, StoreError};

const DOCS_VERSION: u32 = 1;

/// Only `[a-z0-9-]`, 1..=64 characters, so a name never leaves the folder.
pub fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn path(data_dir: &Path, name: &str) -> PathBuf {
    data_dir.join("ui").join(format!("{name}.json"))
}

/// The document, or `null` when there is none (or it was damaged and set aside).
pub fn load(data_dir: &Path, name: &str) -> Value {
    if !valid_name(name) {
        return Value::Null;
    }
    store::load_or_default(&path(data_dir, name), DOCS_VERSION, store::no_migration)
}

pub fn save(data_dir: &Path, name: &str, value: &Value) -> Result<(), StoreError> {
    if !valid_name(name) {
        return Err(StoreError::BadFile {
            path: PathBuf::from(name),
            detail: "invalid document name".into(),
        });
    }
    store::save_json(&path(data_dir, name), DOCS_VERSION, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::test_dir;

    #[test]
    fn names_are_checked() {
        assert!(valid_name("layout"));
        assert!(valid_name("wiring-abc123"));
        assert!(!valid_name("../x"));
        assert!(!valid_name("A"));
        assert!(!valid_name(""));
    }

    #[test]
    fn round_trip_and_missing() {
        let dir = test_dir("docs");
        assert_eq!(load(&dir, "layout"), Value::Null);
        let v = serde_json::json!({"kind": "pane", "id": "x"});
        save(&dir, "layout", &v).unwrap();
        assert_eq!(load(&dir, "layout"), v);
        assert!(save(&dir, "../bad", &v).is_err());
    }
}
