//! SSH port probe: tells "SSH available" from "board up, SSH off" without logging in.

use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use boardit_core::SshStatus;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    pub status: SshStatus,
    /// Host answered at all (open or refused): counts as "seen" for presence tracking.
    pub reachable: bool,
    pub banner: Option<String>,
    pub rtt: Option<Duration>,
}

/// Timeout that still sees "connection refused" on Windows, which retries the SYN after
/// an RST and reports refusal only after ~2 s.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(3500);

pub async fn ssh(ip: IpAddr, port: u16, timeout: Duration) -> ProbeResult {
    let addr = SocketAddr::new(ip, port);
    let started = std::time::Instant::now();
    match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
        Ok(Ok(mut stream)) => {
            let rtt = started.elapsed();
            let mut buf = [0u8; 256];
            let banner = match tokio::time::timeout(timeout, stream.read(&mut buf)).await {
                Ok(Ok(n)) if n > 0 => {
                    let line = String::from_utf8_lossy(&buf[..n]);
                    line.lines().next().map(|l| l.trim().to_owned())
                }
                _ => None,
            };
            let is_ssh = banner.as_deref().is_some_and(|b| b.starts_with("SSH-"));
            ProbeResult {
                status: if is_ssh {
                    SshStatus::Available
                } else {
                    SshStatus::Unknown
                },
                reachable: true,
                banner: banner.filter(|_| is_ssh),
                rtt: Some(rtt),
            }
        }
        Ok(Err(e)) if e.kind() == ErrorKind::ConnectionRefused => ProbeResult {
            status: SshStatus::Disabled,
            reachable: true,
            banner: None,
            rtt: Some(started.elapsed()),
        },
        _ => ProbeResult {
            status: SshStatus::Unknown,
            reachable: false,
            banner: None,
            rtt: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn detects_ssh_banner_and_refused_port() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            s.write_all(b"SSH-2.0-OpenSSH_10.0p2 Debian-7\r\n")
                .await
                .unwrap();
        });
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let r = ssh(ip, port, Duration::from_secs(2)).await;
        assert_eq!(r.status, SshStatus::Available);
        assert_eq!(r.banner.as_deref(), Some("SSH-2.0-OpenSSH_10.0p2 Debian-7"));

        // Bind and drop to get a port that is (almost certainly) closed.
        let closed = TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let r = ssh(ip, closed, PROBE_TIMEOUT).await;
        assert_eq!(r.status, SshStatus::Disabled);
        assert!(r.reachable);
    }
}
