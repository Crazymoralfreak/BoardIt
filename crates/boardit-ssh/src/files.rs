//! File operations over SFTP for the file browser (stage 4).

use std::path::Path;

use russh_sftp::client::SftpSession;
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::SshError;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    /// Unix seconds.
    pub modified: Option<u32>,
    /// `rwxr-xr-x` style.
    pub mode: String,
}

fn sftp_err(e: impl std::fmt::Display) -> SshError {
    SshError::Sftp(e.to_string())
}

fn mode_string(perm: Option<u32>) -> String {
    let Some(p) = perm else { return String::new() };
    let mut s = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let bits = (p >> shift) & 7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        s.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    s
}

/// Join a remote POSIX path and a name.
pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// Parent of a remote POSIX path (`/` stays `/`).
pub fn parent(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => trimmed[..i].into(),
    }
}

/// Absolute home directory of the logged-in user.
pub async fn home(sftp: &SftpSession) -> Result<String, SshError> {
    sftp.canonicalize(".").await.map_err(sftp_err)
}

/// Directory listing, directories first, then by name. `.` and `..` are skipped.
pub async fn list(sftp: &SftpSession, dir: &str) -> Result<Vec<FileEntry>, SshError> {
    let mut out = Vec::new();
    for e in sftp.read_dir(dir).await.map_err(sftp_err)? {
        let name = e.file_name();
        if name == "." || name == ".." {
            continue;
        }
        let meta = e.metadata();
        let ft = e.file_type();
        out.push(FileEntry {
            path: join(dir, &name),
            name,
            is_dir: ft.is_dir(),
            is_symlink: ft.is_symlink(),
            size: meta.size.unwrap_or(0),
            modified: meta.mtime,
            mode: mode_string(meta.permissions),
        });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

const CHUNK: usize = 256 * 1024;

/// Copy a remote file to `local`. `progress(done, total)` is called after each chunk.
pub async fn download(
    sftp: &SftpSession,
    remote: &str,
    local: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<u64, SshError> {
    let total = sftp
        .metadata(remote)
        .await
        .map_err(sftp_err)?
        .size
        .unwrap_or(0);
    let mut src = sftp.open(remote).await.map_err(sftp_err)?;
    let tmp = local.with_extension("boardit-part");
    let mut dst = tokio::fs::File::create(&tmp).await.map_err(sftp_err)?;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    loop {
        let n = src.read(&mut buf).await.map_err(sftp_err)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).await.map_err(sftp_err)?;
        done += n as u64;
        progress(done, total);
    }
    dst.flush().await.map_err(sftp_err)?;
    drop(dst);
    tokio::fs::rename(&tmp, local).await.map_err(sftp_err)?;
    Ok(done)
}

/// Copy `local` to a remote path, replacing it.
pub async fn upload(
    sftp: &SftpSession,
    local: &Path,
    remote: &str,
    mut progress: impl FnMut(u64, u64),
) -> Result<u64, SshError> {
    let mut src = tokio::fs::File::open(local).await.map_err(sftp_err)?;
    let total = src.metadata().await.map_err(sftp_err)?.len();
    let mut dst = sftp.create(remote).await.map_err(sftp_err)?;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    loop {
        let n = src.read(&mut buf).await.map_err(sftp_err)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).await.map_err(sftp_err)?;
        done += n as u64;
        progress(done, total);
    }
    dst.shutdown().await.map_err(sftp_err)?;
    Ok(done)
}

/// Largest file the text editor opens.
pub const MAX_TEXT: u64 = 2 * 1024 * 1024;

/// Read a small text file. Err `too_big` / `not_text` keep the editor from opening binaries.
pub async fn read_text(sftp: &SftpSession, path: &str) -> Result<String, SshError> {
    let size = sftp
        .metadata(path)
        .await
        .map_err(sftp_err)?
        .size
        .unwrap_or(0);
    if size > MAX_TEXT {
        return Err(SshError::Sftp(format!("too_big:{size}")));
    }
    let mut f = sftp.open(path).await.map_err(sftp_err)?;
    let mut buf = Vec::with_capacity(size as usize);
    f.read_to_end(&mut buf).await.map_err(sftp_err)?;
    if buf.contains(&0) {
        return Err(SshError::Sftp("not_text".into()));
    }
    String::from_utf8(buf).map_err(|_| SshError::Sftp("not_text".into()))
}

/// Replace a file with `text`, through a temporary file in the same folder, so a dropped
/// connection never leaves half a file. The file keeps its permissions.
pub async fn write_text(sftp: &SftpSession, path: &str, text: &str) -> Result<(), SshError> {
    let perm = sftp.metadata(path).await.ok().and_then(|m| m.permissions);
    let tmp = format!("{}.boardit-{}", path, std::process::id());
    let mut f = sftp.create(&tmp).await.map_err(sftp_err)?;
    f.write_all(text.as_bytes()).await.map_err(sftp_err)?;
    f.shutdown().await.map_err(sftp_err)?;
    drop(f);
    if let Some(p) = perm {
        let mut attrs = russh_sftp::protocol::FileAttributes::empty();
        attrs.permissions = Some(p);
        let _ = sftp.set_metadata(&tmp, attrs).await;
    }
    // SFTP rename does not replace: remove the old file first.
    if perm.is_some() {
        sftp.remove_file(path).await.map_err(sftp_err)?;
    }
    sftp.rename(&tmp, path).await.map_err(sftp_err)
}

pub async fn mkdir(sftp: &SftpSession, path: &str) -> Result<(), SshError> {
    sftp.create_dir(path).await.map_err(sftp_err)
}

/// Remove a file or an empty directory.
pub async fn remove(sftp: &SftpSession, path: &str) -> Result<(), SshError> {
    let meta = sftp.symlink_metadata(path).await.map_err(sftp_err)?;
    if meta.is_dir() {
        sftp.remove_dir(path).await.map_err(sftp_err)
    } else {
        sftp.remove_file(path).await.map_err(sftp_err)
    }
}

pub async fn rename(sftp: &SftpSession, from: &str, to: &str) -> Result<(), SshError> {
    sftp.rename(from, to).await.map_err(sftp_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(join("/home/pi", "a.txt"), "/home/pi/a.txt");
        assert_eq!(join("/", "etc"), "/etc");
        assert_eq!(parent("/home/pi/"), "/home");
        assert_eq!(parent("/home"), "/");
        assert_eq!(parent("/"), "/");
    }

    #[test]
    fn modes() {
        assert_eq!(mode_string(Some(0o100755)), "rwxr-xr-x");
        assert_eq!(mode_string(Some(0o640)), "rw-r-----");
        assert_eq!(mode_string(None), "");
    }
}
