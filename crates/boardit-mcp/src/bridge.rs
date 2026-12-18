//! The local channel between `BoardIt mcp` and the BoardIt window.
//!
//! The window listens on 127.0.0.1 (random port) and writes the port and a random
//! token to `agent-bridge.json` in the data folder. Before a risky action the MCP
//! server sends one JSON line with the token and what it is about to do; the window
//! asks the user and answers `{"allowed":true|false}`. No window, no answer in time,
//! a wrong token: the action is refused.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

pub const BRIDGE_FILE: &str = "agent-bridge.json";
/// How long the user has to answer in the window.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BridgeInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmRequest {
    pub token: String,
    /// The agent's name as its MCP client reports it.
    pub client: String,
    pub tool: String,
    /// Board name as the user saved it.
    pub board: String,
    /// What exactly will happen, shown to the user as is.
    pub summary: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConfirmReply {
    pub allowed: bool,
}

pub fn info_path(data_dir: &Path) -> PathBuf {
    data_dir.join(BRIDGE_FILE)
}

/// 128 random bits as hex. `RandomState` is seeded by the operating system.
pub fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Written by the window when it starts listening.
pub fn write_info(data_dir: &Path, info: &BridgeInfo) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = info_path(data_dir);
    let text = serde_json::to_string(info).unwrap_or_default();
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    use std::io::Write;
    opts.open(path)?.write_all(text.as_bytes())
}

/// Removed by the window when it quits, if it is still the one that wrote it.
pub fn remove_info(data_dir: &Path, token: &str) {
    if read_info(data_dir).is_some_and(|i| i.token == token) {
        let _ = std::fs::remove_file(info_path(data_dir));
    }
}

pub fn read_info(data_dir: &Path) -> Option<BridgeInfo> {
    let text = std::fs::read_to_string(info_path(data_dir)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Why a confirmation did not end with a yes.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    NoWindow,
    Declined,
    TimedOut,
}

/// Ask the user in the window. Only `Ok(())` lets the action go ahead.
pub async fn ask(data_dir: &Path, mut req: ConfirmRequest) -> Result<(), Refusal> {
    let info = read_info(data_dir).ok_or(Refusal::NoWindow)?;
    req.token = info.token;
    let stream = tokio::time::timeout(
        Duration::from_secs(2),
        TcpStream::connect(("127.0.0.1", info.port)),
    )
    .await
    .map_err(|_| Refusal::NoWindow)?
    .map_err(|_| Refusal::NoWindow)?;
    let (read, mut write) = stream.into_split();
    let mut line = serde_json::to_string(&req).map_err(|_| Refusal::NoWindow)?;
    line.push('\n');
    write
        .write_all(line.as_bytes())
        .await
        .map_err(|_| Refusal::NoWindow)?;
    let mut answer = String::new();
    let mut reader = BufReader::new(read);
    match tokio::time::timeout(
        ANSWER_TIMEOUT + Duration::from_secs(2),
        reader.read_line(&mut answer),
    )
    .await
    {
        Err(_) => Err(Refusal::TimedOut),
        Ok(Err(_)) | Ok(Ok(0)) => Err(Refusal::NoWindow),
        Ok(Ok(_)) => match serde_json::from_str::<ConfirmReply>(answer.trim()) {
            Ok(ConfirmReply { allowed: true }) => Ok(()),
            Ok(_) => Err(Refusal::Declined),
            Err(_) => Err(Refusal::NoWindow),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_hex_and_differ() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[tokio::test]
    async fn no_window_means_refused() {
        let dir = std::env::temp_dir().join(format!("boardit-mcp-test-{}", new_token()));
        let req = ConfirmRequest {
            token: String::new(),
            client: "test".into(),
            tool: "run_command".into(),
            board: "pi".into(),
            summary: "ls".into(),
        };
        assert_eq!(ask(&dir, req).await, Err(Refusal::NoWindow));
    }

    #[tokio::test]
    async fn the_window_answers() {
        let dir = std::env::temp_dir().join(format!("boardit-mcp-test-{}", new_token()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let token = new_token();
        let info = BridgeInfo {
            port: listener.local_addr().unwrap().port(),
            token: token.clone(),
            pid: 1,
        };
        write_info(&dir, &info).unwrap();
        let server = tokio::spawn(async move {
            for allowed in [true, false] {
                let (s, _) = listener.accept().await.unwrap();
                let (r, mut w) = s.into_split();
                let mut line = String::new();
                BufReader::new(r).read_line(&mut line).await.unwrap();
                let req: ConfirmRequest = serde_json::from_str(line.trim()).unwrap();
                assert_eq!(req.token, token);
                w.write_all(format!("{{\"allowed\":{allowed}}}\n").as_bytes())
                    .await
                    .unwrap();
            }
        });
        let req = ConfirmRequest {
            token: String::new(),
            client: "test".into(),
            tool: "run_command".into(),
            board: "pi".into(),
            summary: "ls".into(),
        };
        assert_eq!(ask(&dir, req.clone()).await, Ok(()));
        assert_eq!(ask(&dir, req).await, Err(Refusal::Declined));
        server.await.unwrap();
        remove_info(&dir, &info.token);
        assert!(read_info(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
