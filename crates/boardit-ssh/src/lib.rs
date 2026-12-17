//! SSH for BoardIt: `~/.ssh/config` reuse, host-key checking (TOFU into BoardIt's own
//! known_hosts, user's file read-only), command execution, PTY shells, SFTP, key setup.

pub mod config;
pub mod desktop;
mod error;
pub mod files;
pub mod keygen;
pub mod profiles;
mod session;

pub use error::SshError;
pub use russh_sftp::client::SftpSession;
pub use session::{
    Auth, ExecOutput, HostKeyPolicy, HostKeyStatus, Session, Shell, ShellEvent, ShellReader,
    ShellWriter, Target, resolve,
};
