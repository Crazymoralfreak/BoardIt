//! The canvas tests (app/src/system/*.test.ts) run on the real parts library and templates,
//! saved in a fixture. This keeps the fixture current: `BOARDIT_WRITE_FIXTURE=1 cargo test`
//! rewrites it.

use std::path::PathBuf;

fn fixture() -> String {
    let parts = boardit_system::parts::builtin();
    let templates: Vec<_> = boardit_system::templates::list()
        .iter()
        .map(|t| boardit_system::templates::get(t.id).expect("template"))
        .collect();
    let v = serde_json::json!({ "parts": parts, "templates": templates });
    serde_json::to_string_pretty(&v).unwrap() + "\n"
}

#[test]
fn canvas_fixture_is_current() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../app/src/system/fixtures/library.json");
    let want = fixture();
    if std::env::var_os("BOARDIT_WRITE_FIXTURE").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &want).unwrap();
    }
    let have = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        have == want,
        "app/src/system/fixtures/library.json is stale: run BOARDIT_WRITE_FIXTURE=1 cargo test -p boardit-system --test canvas_fixture"
    );
}
