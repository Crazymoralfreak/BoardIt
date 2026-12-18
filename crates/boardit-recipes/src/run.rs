//! Running a recipe over an SSH session.

use std::time::Duration;

use boardit_ssh::{Session, StreamEvent};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{Recipe, command, needs_password, parse_output};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub exit_code: Option<u32>,
    /// The parsed JSON result (or `{"text": stdout}`).
    pub value: Value,
    pub stderr: String,
}

#[derive(Debug)]
pub enum RunError {
    /// sudo wants a password and none was given.
    NeedsPassword,
    /// sudo refused the given password.
    WrongPassword,
    Bad(String),
    Failed {
        exit_code: Option<u32>,
        stderr: String,
    },
    TimedOut,
    Ssh(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::NeedsPassword => write!(f, "sudo needs the user's password"),
            RunError::WrongPassword => write!(f, "sudo did not accept the password"),
            RunError::Bad(e) => write!(f, "{e}"),
            RunError::Failed { exit_code, stderr } => {
                let s = stderr.trim();
                match exit_code {
                    Some(c) if s.is_empty() => write!(f, "exit code {c}"),
                    Some(c) => write!(f, "exit code {c}: {s}"),
                    None => write!(f, "{s}"),
                }
            }
            RunError::TimedOut => write!(f, "timed out"),
            RunError::Ssh(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RunError {}

fn sudo_error(stderr: &str) -> Option<RunError> {
    if needs_password(stderr) {
        return Some(RunError::NeedsPassword);
    }
    if stderr.contains("incorrect password") || stderr.contains("Sorry, try again") {
        return Some(RunError::WrongPassword);
    }
    None
}

/// Run a one-shot recipe and wait for its result.
pub async fn run_once(
    sess: &Session,
    r: &Recipe,
    params: &Map<String, Value>,
    password: Option<&str>,
) -> Result<Outcome, RunError> {
    let cmd = command(r, params, password.is_some()).map_err(RunError::Bad)?;
    let (mut reader, writer) = sess
        .exec_stream(&cmd)
        .await
        .map_err(|e| RunError::Ssh(e.to_string()))?;
    if let Some(pw) = password.filter(|_| r.sudo) {
        writer
            .write(format!("{pw}\n").as_bytes())
            .await
            .map_err(|e| RunError::Ssh(e.to_string()))?;
    }
    writer.eof().await;
    let mut out = Vec::new();
    let mut err = Vec::new();
    let collect = async {
        loop {
            match reader.next().await {
                StreamEvent::Stdout(b) => out.extend(b),
                StreamEvent::Stderr(b) => err.extend(b),
                StreamEvent::Exit(code) => break code,
            }
        }
    };
    let code = tokio::time::timeout(Duration::from_secs(u64::from(r.timeout_s)), collect)
        .await
        .map_err(|_| RunError::TimedOut)?;
    let stdout = String::from_utf8_lossy(&out).into_owned();
    let stderr = String::from_utf8_lossy(&err).into_owned();
    if r.sudo
        && let Some(e) = sudo_error(&stderr)
    {
        return Err(e);
    }
    if code != Some(0) {
        return Err(RunError::Failed {
            exit_code: code,
            stderr: if stderr.trim().is_empty() {
                stdout
            } else {
                stderr
            },
        });
    }
    Ok(Outcome {
        exit_code: code,
        value: parse_output(&stdout),
        stderr,
    })
}

/// Start a streaming recipe: the caller reads events and closes the writer to stop it.
pub async fn start_stream(
    sess: &Session,
    r: &Recipe,
    params: &Map<String, Value>,
    password: Option<&str>,
) -> Result<(boardit_ssh::StreamReader, boardit_ssh::ShellWriter), RunError> {
    let cmd = command(r, params, password.is_some()).map_err(RunError::Bad)?;
    let (reader, writer) = sess
        .exec_stream(&cmd)
        .await
        .map_err(|e| RunError::Ssh(e.to_string()))?;
    if let Some(pw) = password.filter(|_| r.sudo) {
        writer
            .write(format!("{pw}\n").as_bytes())
            .await
            .map_err(|e| RunError::Ssh(e.to_string()))?;
    }
    Ok((reader, writer))
}
