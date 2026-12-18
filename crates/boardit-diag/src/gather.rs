//! Collect [`Facts`] about the path from this computer to a board. Read-only: never
//! changes anything on the board or in known_hosts.

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

use boardit_discovery::{arp, command, mdns::Mdns, net, probe};
use boardit_ssh::{Auth, HostKeyPolicy, Session, Target};
use regex::Regex;

use crate::diagnose::Facts;

/// One ICMP echo via the system `ping` (no raw-socket privileges needed).
pub async fn ping(ip: IpAddr) -> bool {
    let ip = ip.to_string();
    #[cfg(windows)]
    let args = ["-n", "1", "-w", "1000", ip.as_str()];
    #[cfg(target_os = "macos")]
    let args = ["-c", "1", "-t", "1", ip.as_str()];
    #[cfg(all(unix, not(target_os = "macos")))]
    let args = ["-c", "1", "-W", "1", ip.as_str()];
    match command("ping").args(args).output().await {
        // Windows `ping` exits 0 on "Destination host unreachable" replies too: require a TTL.
        Ok(o) => {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout)
                    .to_ascii_lowercase()
                    .contains("ttl=")
        }
        Err(_) => false,
    }
}

/// SSID of the current Wi-Fi network, best effort per OS.
pub async fn wifi_ssid() -> Option<String> {
    static WIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^\s*SSID\s*:\s*(.+?)\s*$").expect("regex"));
    #[cfg(windows)]
    {
        let o = command("netsh")
            .args(["wlan", "show", "interfaces"])
            .output()
            .await
            .ok()?;
        let text = String::from_utf8_lossy(&o.stdout);
        WIN.captures(&text).map(|c| c[1].to_owned())
    }
    #[cfg(target_os = "linux")]
    {
        let _ = &*WIN;
        let o = command("iwgetid").arg("-r").output().await.ok()?;
        let s = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = &*WIN;
        let o = command("ipconfig")
            .args(["getsummary", "en0"])
            .output()
            .await
            .ok()?;
        let text = String::from_utf8_lossy(&o.stdout);
        text.lines()
            .find_map(|l| l.trim().strip_prefix("SSID : ").map(str::to_owned))
    }
}

pub struct GatherOptions {
    pub target: Target,
    pub policy: HostKeyPolicy,
    pub extra_keys: Vec<PathBuf>,
    /// Try a key login (read-only, no new host keys are recorded).
    pub try_auth: bool,
}

pub async fn gather(input: &str, opts: GatherOptions) -> Facts {
    let mut f = Facts {
        target: input.to_owned(),
        networks: net::local_networks(),
        ..Default::default()
    };

    // Resolve: literal IP, then our mDNS, then the OS resolver (bounded: slow on Windows).
    // mDNS liveness is checked in parallel so an unknown name still diagnoses in < 5 s.
    let host = opts.target.host.clone();
    let mdns = Mdns::new().ok();
    let ssid = wifi_ssid();
    if let Ok(ip) = host.parse::<IpAddr>() {
        f.target_ips = vec![ip];
        f.resolved_via = Some("literal".into());
    } else if let Some(m) = &mdns {
        let local = host.ends_with(".local") || !host.contains('.');
        let (ips, alive) = tokio::join!(
            async {
                if local {
                    m.resolve(&host, Duration::from_millis(1500)).await
                } else {
                    Vec::new()
                }
            },
            m.any_answer(Duration::from_secs(2))
        );
        f.mdns_any_answer = Some(alive);
        if !ips.is_empty() {
            f.target_ips = ips;
            f.resolved_via = Some("mDNS".into());
        }
    }
    if let Some(m) = &mdns {
        m.shutdown();
    }
    if f.target_ips.is_empty()
        && let Ok(Ok(addrs)) = tokio::time::timeout(
            Duration::from_millis(2500),
            tokio::net::lookup_host((host.as_str(), 22)),
        )
        .await
    {
        f.target_ips = addrs.map(|a| a.ip()).collect();
        f.target_ips.sort_by_key(|a| !a.is_ipv4());
        if !f.target_ips.is_empty() {
            f.resolved_via = Some("DNS".into());
        }
    }

    // Gateway of the network the board is (or should be) on — not a VPN default route.
    let target_v4 = f.target_ips.iter().find_map(|a| match a {
        IpAddr::V4(v) => Some(*v),
        IpAddr::V6(_) => None,
    });
    let gateway = net::LocalNet::pick(&f.networks, target_v4).and_then(|n| n.gateway);
    let (gw_ok, ssid) = tokio::join!(
        async {
            match gateway {
                Some(g) => Some(ping(IpAddr::V4(g)).await),
                None => None,
            }
        },
        ssid
    );
    f.gateway_reachable = gw_ok;
    f.wifi_ssid = ssid;

    let Some(ip) = f.target_ips.iter().find(|a| a.is_ipv4()).copied() else {
        return f;
    };

    let (pinged, probed) = tokio::join!(
        ping(ip),
        probe::ssh(ip, opts.target.port, probe::PROBE_TIMEOUT)
    );
    f.target_ping = Some(pinged);
    f.ssh_status = Some(probed.status);
    f.ssh_banner = probed.banner;

    // After ping/probe the ARP cache holds the board's MAC if it is on our link.
    let table = arp::read_table().await;
    f.target_mac = table.iter().find(|(a, _)| *a == ip).map(|(_, m)| *m);
    if let IpAddr::V4(v4) = ip
        && let Some(n) = f.networks.iter().find(|n| n.contains(v4))
    {
        f.arp_neighbors = table
            .iter()
            .filter(|(a, _)| match a {
                IpAddr::V4(a4) => n.contains(*a4) && Some(*a4) != n.gateway && *a != ip,
                IpAddr::V6(_) => false,
            })
            .count();
    }

    if opts.try_auth && probed.status == boardit_core::SshStatus::Available {
        let mut t = opts.target.clone();
        t.addrs = vec![ip];
        let mut policy = opts.policy.clone();
        policy.accept_new = false;
        f.auth = Some(
            match Session::connect(&t, Auth::Keys, &policy, &opts.extra_keys).await {
                Ok(s) => {
                    s.close().await;
                    "ok".into()
                }
                Err(e) => e.kind().into(),
            },
        );
    }
    f
}
