//! BoardIt's own ed25519 key: generated once, installed on boards via a one-time password.

use std::path::{Path, PathBuf};

use russh::keys::ssh_key::{LineEnding, PrivateKey};
use russh::keys::{Algorithm, load_secret_key};

use crate::SshError;

/// Path of the private key; the public one is next to it with `.pub`.
pub fn key_path(data_dir: &Path) -> PathBuf {
    data_dir.join("id_ed25519")
}

/// Load BoardIt's key, generating it on first use. Returns the OpenSSH public key line.
pub fn ensure_key(data_dir: &Path, comment: &str) -> Result<String, SshError> {
    let path = key_path(data_dir);
    if path.is_file() {
        let key = load_secret_key(&path, None).map_err(|e| SshError::Key(e.to_string()))?;
        return key
            .public_key()
            .to_openssh()
            .map_err(|e| SshError::Key(e.to_string()));
    }
    std::fs::create_dir_all(data_dir).map_err(|e| SshError::Key(e.to_string()))?;
    let mut key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
        .map_err(|e| SshError::Key(e.to_string()))?;
    key.set_comment(comment);
    // Written unencrypted, like `ssh-keygen -N ""`; on Unix the file is 0600.
    key.write_openssh_file(&path, LineEnding::LF)
        .map_err(|e| SshError::Key(e.to_string()))?;
    let public = key
        .public_key()
        .to_openssh()
        .map_err(|e| SshError::Key(e.to_string()))?;
    std::fs::write(path.with_extension("pub"), format!("{public}\n"))
        .map_err(|e| SshError::Key(e.to_string()))?;
    Ok(public)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_once_and_reloads() {
        let dir = std::env::temp_dir().join(format!("boardit-keygen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = ensure_key(&dir, "boardit-test").unwrap();
        assert!(first.starts_with("ssh-ed25519 "));
        assert!(first.ends_with("boardit-test"));
        let second = ensure_key(&dir, "ignored").unwrap();
        assert_eq!(first, second);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
