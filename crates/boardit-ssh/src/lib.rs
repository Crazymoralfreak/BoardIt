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
    ShellWriter, StreamEvent, StreamReader, Target, resolve,
};

/// Shell command for a terminal that survives a dropped connection: attach to (or
/// create) the tmux session `name`, or start a plain login shell when tmux is missing.
/// Mouse mode lets the wheel scroll tmux history; Shift+drag still selects text.
pub fn tmux_command(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!(
        "if command -v tmux >/dev/null 2>&1; then exec tmux new-session -A -s {safe} \\; set -g mouse on \\; set -g history-limit 20000; else exec \"${{SHELL:-/bin/bash}}\" -l; fi"
    )
}

#[cfg(test)]
mod tmux_tests {
    #[test]
    fn tmux_name_is_sanitized() {
        let c = super::tmux_command("boardit-1; rm -rf /");
        assert!(c.contains("-s boardit-1--rm--rf--"));
        assert!(!c.contains("; rm"));
    }
}
