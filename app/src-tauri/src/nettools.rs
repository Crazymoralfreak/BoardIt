//! Link between this computer and a board: latency and throughput over the SSH connection
//! (nothing to install on either side), and Wake-on-LAN.

use std::time::{Duration, Instant};

use boardit_ssh::StreamEvent;
use serde::Serialize;

use crate::AppState;
use crate::error::{UiError, UiResult};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkTest {
    pub latency_ms: Vec<f64>,
    pub down_mbps: f64,
    pub up_mbps: f64,
}

const BYTES: usize = 24 * 1024 * 1024;

pub async fn link_test(state: &AppState, id: u64) -> UiResult<LinkTest> {
    let conn = state.conns.get(id).await?;
    let s = &conn.session;
    let mut latency_ms = Vec::new();
    for _ in 0..6 {
        let t = Instant::now();
        s.exec("true").await?;
        latency_ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Board → PC.
    let t = Instant::now();
    let (mut rd, _w) = s.exec_stream(&format!("head -c {BYTES} /dev/zero")).await?;
    let mut got = 0usize;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match tokio::time::timeout_at(deadline.into(), rd.next()).await {
            Ok(StreamEvent::Stdout(d)) => got += d.len(),
            Ok(StreamEvent::Stderr(_)) => {}
            Ok(StreamEvent::Exit(_)) => break,
            Err(_) => return Err(UiError::new("timeout", "download test took over a minute")),
        }
    }
    let down_mbps = got as f64 * 8.0 / 1e6 / t.elapsed().as_secs_f64();

    // PC → board: the board counts what it got, so the time includes the whole path.
    let t = Instant::now();
    let (mut rd, w) = s.exec_stream("wc -c").await?;
    let chunk = vec![0u8; 32 * 1024];
    let mut sent = 0;
    while sent < BYTES {
        w.write(&chunk).await?;
        sent += chunk.len();
    }
    w.eof().await;
    let mut out = Vec::new();
    loop {
        match tokio::time::timeout(Duration::from_secs(60), rd.next()).await {
            Ok(StreamEvent::Stdout(d)) => out.extend(d),
            Ok(StreamEvent::Stderr(_)) => {}
            Ok(StreamEvent::Exit(_)) | Err(_) => break,
        }
    }
    let counted: usize = String::from_utf8_lossy(&out).trim().parse().unwrap_or(0);
    let up_mbps = counted as f64 * 8.0 / 1e6 / t.elapsed().as_secs_f64();
    Ok(LinkTest {
        latency_ms,
        down_mbps,
        up_mbps,
    })
}

/// Send the Wake-on-LAN packet to the LAN broadcast.
pub fn wake(mac: &str) -> UiResult<()> {
    boardit_core::wol::wake(mac).map_err(|e| UiError::new("wol", e.to_string()))
}
