use std::net::SocketAddr;
use std::path::PathBuf;

/// Errors worded for the device card and the diagnostics wizard.
#[derive(Debug, thiserror::Error)]
pub enum SshError {
    #[error("cannot resolve {0}: {1}")]
    Resolve(String, String),
    #[error("cannot connect to {0}: {1}")]
    Connect(SocketAddr, String),
    #[error("SSH handshake failed: {0}")]
    Handshake(String),
    #[error("host key is not trusted yet ({fingerprint})")]
    HostKeyUnknown { fingerprint: String },
    #[error(
        "HOST KEY CHANGED ({fingerprint}); recorded key in {}:{line}. Possible MITM or reinstalled board",
        file.display()
    )]
    HostKeyChanged {
        fingerprint: String,
        file: PathBuf,
        line: usize,
    },
    #[error("authentication failed for user {user}: no key accepted")]
    AuthFailed { user: String },
    #[error("SFTP: {0}")]
    Sftp(String),
    #[error("remote command failed: {0}")]
    Command(String),
    #[error("SSH: {0}")]
    Protocol(#[from] russh::Error),
    #[error("key: {0}")]
    Key(String),
}

impl SshError {
    /// Short machine-readable kind for the UI and diagnostics.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Resolve(..) => "resolve",
            Self::Connect(_, msg) if msg.contains("refused") || msg.contains("10061") => "refused",
            Self::Connect(..) => "connect",
            Self::Handshake(_) | Self::Protocol(_) => "protocol",
            Self::HostKeyUnknown { .. } => "host_key_unknown",
            Self::HostKeyChanged { .. } => "host_key_changed",
            Self::AuthFailed { .. } => "auth_failed",
            Self::Sftp(_) => "sftp",
            Self::Command(_) => "command",
            Self::Key(_) => "key",
        }
    }
}
