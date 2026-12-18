//! Folder sync: a folder on this computer is mirrored to a folder on the board
//! (new and changed files are uploaded; nothing is deleted on the board), with an
//! optional command run after each batch, e.g. restarting the program.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use boardit_ssh::{SftpSession, files};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

use crate::AppState;
use crate::error::{UiError, UiResult};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSpec {
    pub local: PathBuf,
    pub remote: String,
    /// Names or `*.ext` patterns skipped anywhere in the tree.
    pub exclude: Vec<String>,
    /// Run in `remote` after each batch, when not empty.
    pub after: String,
    /// Upload every file once at the start.
    pub initial: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum SyncMsg {
    Uploaded { path: String, bytes: u64 },
    Batch { files: usize, ms: u64 },
    Command { code: Option<u32>, output: String },
    Error { message: String },
}

pub const DEFAULT_EXCLUDE: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    "target",
    ".DS_Store",
    "*.pyc",
    "*.swp",
    "*~",
];

pub fn excluded(rel: &Path, exclude: &[String]) -> bool {
    rel.components().any(|c| {
        let name = c.as_os_str().to_string_lossy();
        exclude.iter().any(|p| {
            if let Some(ext) = p.strip_prefix("*.") {
                name.ends_with(&format!(".{ext}"))
            } else if let Some(suffix) = p.strip_prefix('*') {
                name.ends_with(suffix)
            } else {
                name == *p
            }
        })
    })
}

fn remote_path(remote: &str, rel: &Path) -> String {
    let mut out = remote.trim_end_matches('/').to_owned();
    for c in rel.components() {
        out.push('/');
        out.push_str(&c.as_os_str().to_string_lossy());
    }
    out
}

fn walk(root: &Path, dir: &Path, exclude: &[String], out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(rel) = p.strip_prefix(root) else {
            continue;
        };
        if excluded(rel, exclude) {
            continue;
        }
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(root, &p, exclude, out),
            Ok(t) if t.is_file() => out.push(p),
            _ => {}
        }
    }
}

async fn ensure_dir(sftp: &SftpSession, path: &str, made: &mut BTreeSet<String>) {
    let mut cur = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        cur.push('/');
        cur.push_str(part);
        if made.insert(cur.clone()) {
            let _ = files::mkdir(sftp, &cur).await;
        }
    }
}

async fn upload_batch(
    sftp: &SftpSession,
    spec: &SyncSpec,
    paths: Vec<PathBuf>,
    made: &mut BTreeSet<String>,
    out: &Channel<SyncMsg>,
) -> usize {
    let mut n = 0;
    for p in paths {
        let Ok(rel) = p.strip_prefix(&spec.local) else {
            continue;
        };
        if !p.is_file() {
            continue;
        }
        let dest = remote_path(&spec.remote, rel);
        ensure_dir(sftp, &files::parent(&dest), made).await;
        match files::upload(sftp, &p, &dest, |_, _| {}).await {
            Ok(bytes) => {
                n += 1;
                let _ = out.send(SyncMsg::Uploaded {
                    path: rel.to_string_lossy().replace('\\', "/"),
                    bytes,
                });
            }
            Err(e) => {
                let _ = out.send(SyncMsg::Error {
                    message: format!("{}: {e}", rel.display()),
                });
            }
        }
    }
    n
}

pub async fn start(
    state: &AppState,
    id: u64,
    mut spec: SyncSpec,
    out: Channel<SyncMsg>,
) -> UiResult<u64> {
    if !spec.local.is_dir() {
        return Err(UiError::new(
            "sync_local",
            "the local folder does not exist",
        ));
    }
    let remote = spec.remote.trim().to_owned();
    if !remote.starts_with('/') || remote == "/" {
        return Err(UiError::new(
            "sync_remote",
            "the board folder must be an absolute path",
        ));
    }
    spec.remote = remote;
    let conn = state.conns.get(id).await?;
    let sftp = crate::conn::sftp(state, id).await?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res
            && !matches!(
                ev.kind,
                notify::EventKind::Access(_) | notify::EventKind::Remove(_)
            )
        {
            for p in ev.paths {
                let _ = tx.send(p);
            }
        }
    })
    .map_err(|e| UiError::new("sync_watch", e))?;
    watcher
        .watch(&spec.local, RecursiveMode::Recursive)
        .map_err(|e| UiError::new("sync_watch", e))?;
    let weak = Arc::downgrade(&conn);
    let handle = tokio::spawn(async move {
        let _watcher = watcher;
        let mut made = BTreeSet::new();
        ensure_dir(&sftp, &spec.remote, &mut made).await;
        let mut first = Vec::new();
        if spec.initial {
            walk(&spec.local, &spec.local, &spec.exclude, &mut first);
        }
        let mut pending: BTreeSet<PathBuf> = first.into_iter().collect();
        loop {
            if pending.is_empty() {
                match rx.recv().await {
                    Some(p) => {
                        pending.insert(p);
                    }
                    None => break,
                }
            }
            // Let an editor finish saving, then take everything that came in.
            tokio::time::sleep(Duration::from_millis(400)).await;
            while let Ok(p) = rx.try_recv() {
                pending.insert(p);
            }
            let batch: Vec<PathBuf> = std::mem::take(&mut pending)
                .into_iter()
                .filter(|p| {
                    p.strip_prefix(&spec.local)
                        .is_ok_and(|rel| !excluded(rel, &spec.exclude))
                })
                .collect();
            if batch.is_empty() {
                continue;
            }
            let started = std::time::Instant::now();
            let n = upload_batch(&sftp, &spec, batch, &mut made, &out).await;
            if n == 0 {
                continue;
            }
            let _ = out.send(SyncMsg::Batch {
                files: n,
                ms: started.elapsed().as_millis() as u64,
            });
            if !spec.after.trim().is_empty() {
                let Some(conn) = weak.upgrade() else { break };
                let cmd = format!(
                    "cd {} && {}",
                    boardit_recipes::sh_quote(&spec.remote),
                    spec.after
                );
                match tokio::time::timeout(Duration::from_secs(120), conn.session.exec(&cmd)).await
                {
                    Ok(Ok(o)) => {
                        let mut output = o.stdout;
                        output.push_str(&o.stderr);
                        if output.len() > 8000 {
                            output = output[output.len() - 8000..].to_owned();
                        }
                        let _ = out.send(SyncMsg::Command {
                            code: o.exit_status,
                            output,
                        });
                    }
                    Ok(Err(e)) => {
                        let _ = out.send(SyncMsg::Error {
                            message: e.to_string(),
                        });
                    }
                    Err(_) => {
                        let _ = out.send(SyncMsg::Error {
                            message: "the command did not finish in 120 s".into(),
                        });
                    }
                }
            }
        }
    });
    Ok(crate::board::insert(&conn, handle, None, None).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_and_paths() {
        let ex: Vec<String> = DEFAULT_EXCLUDE.iter().map(|s| s.to_string()).collect();
        assert!(excluded(Path::new("a/.git/HEAD"), &ex));
        assert!(excluded(Path::new("x/m.pyc"), &ex));
        assert!(excluded(Path::new("notes.txt~"), &ex));
        assert!(!excluded(Path::new("src/main.py"), &ex));
        assert_eq!(
            remote_path("/home/pi/app/", Path::new("src/main.py")),
            "/home/pi/app/src/main.py"
        );
    }
}
