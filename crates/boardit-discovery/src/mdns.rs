//! mDNS/DNS-SD: browse SSH-ish services and resolve `*.local` names ourselves.
//! Resolving here instead of via the OS matters: Windows takes ~11 s for `raspberrypi.local`.

use std::net::IpAddr;
use std::time::Duration;

use boardit_core::DiscoverySource;
use boardit_core::profiles::now_ms;
use mdns_sd::{HostnameResolutionEvent, ServiceDaemon, ServiceEvent};
use tokio::sync::mpsc;

use crate::registry::Observation;

pub const SERVICE_TYPES: &[&str] = &[
    "_ssh._tcp.local.",
    "_sftp-ssh._tcp.local.",
    "_rfb._tcp.local.",
    "_workstation._tcp.local.",
];

pub struct Mdns {
    daemon: ServiceDaemon,
}

/// avahi's `_workstation._tcp` instance is `hostname [aa:bb:cc:dd:ee:ff]`: a free MAC.
fn mac_from_instance(fullname: &str) -> Option<boardit_core::MacAddr> {
    let start = fullname.find('[')?;
    let end = fullname[start..].find(']')? + start;
    fullname[start + 1..end].parse().ok()
}

fn short_type(ty: &str) -> String {
    ty.trim_end_matches(".local.").to_owned()
}

impl Mdns {
    pub fn new() -> Result<Self, mdns_sd::Error> {
        Ok(Self {
            daemon: ServiceDaemon::new()?,
        })
    }

    /// Start browsing; each resolved service becomes an [`Observation`] on `tx`.
    pub(crate) fn browse(&self, tx: mpsc::Sender<crate::Msg>) {
        for ty in SERVICE_TYPES {
            let rx = match self.daemon.browse(ty) {
                Ok(rx) => rx,
                Err(e) => {
                    tracing::warn!("mdns browse {ty}: {e}");
                    continue;
                }
            };
            let tx = tx.clone();
            std::thread::Builder::new()
                .name(format!("mdns {ty}"))
                .spawn(move || {
                    while let Ok(ev) = rx.recv() {
                        let ServiceEvent::ServiceResolved(svc) = ev else {
                            continue;
                        };
                        let obs = Observation {
                            source: Some(DiscoverySource::Mdns),
                            hostname: Some(svc.host.clone()),
                            ips: svc.addresses.iter().map(|a| a.to_ip_addr()).collect(),
                            mac: mac_from_instance(&svc.fullname),
                            service: Some(short_type(&svc.ty_domain)),
                            at_ms: now_ms(),
                            ..Default::default()
                        };
                        tracing::debug!(host = %svc.host, ty = %svc.ty_domain, "mdns resolved");
                        if tx.blocking_send(crate::Msg::Obs(obs)).is_err() {
                            break;
                        }
                    }
                })
                .expect("spawn mdns thread");
        }
    }

    /// Resolve `name` (`raspberrypi` or `raspberrypi.local`) via multicast. IPv4 first.
    pub async fn resolve(&self, name: &str, timeout: Duration) -> Vec<IpAddr> {
        let host = format!(
            "{}.local.",
            name.trim_end_matches('.').trim_end_matches(".local")
        );
        let rx = match self
            .daemon
            .resolve_hostname(&host, Some(timeout.as_millis() as u64))
        {
            Ok(rx) => rx,
            Err(e) => {
                tracing::debug!("mdns resolve {host}: {e}");
                return Vec::new();
            }
        };
        let daemon = self.daemon.clone();
        let found = tokio::task::spawn_blocking(move || {
            let deadline = std::time::Instant::now() + timeout;
            let mut out: Vec<IpAddr> = Vec::new();
            while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(HostnameResolutionEvent::AddressesFound(_, addrs)) => {
                        out.extend(addrs.iter().map(|a| a.to_ip_addr()));
                        // One IPv4 answer is enough to connect; don't wait for more.
                        if out.iter().any(IpAddr::is_ipv4) {
                            break;
                        }
                    }
                    Ok(HostnameResolutionEvent::SearchTimeout(_)) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            let _ = daemon.stop_resolve_hostname(&host);
            out
        })
        .await
        .unwrap_or_default();
        let mut found = found;
        found.sort_by_key(|a| !a.is_ipv4());
        found.dedup();
        found
    }

    /// Does anything answer mDNS at all? Browses the DNS-SD meta-service for `timeout`.
    /// `false` in a network with other devices suggests multicast is blocked (FR 3.2.4).
    pub async fn any_answer(&self, timeout: Duration) -> bool {
        let ty = "_services._dns-sd._udp.local.";
        let Ok(rx) = self.daemon.browse(ty) else {
            return false;
        };
        let daemon = self.daemon.clone();
        tokio::task::spawn_blocking(move || {
            let deadline = std::time::Instant::now() + timeout;
            let mut found = false;
            while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(ServiceEvent::ServiceFound(..) | ServiceEvent::ServiceResolved(_)) => {
                        found = true;
                        break;
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            let _ = daemon.stop_browse(ty);
            found
        })
        .await
        .unwrap_or(false)
    }

    pub fn shutdown(&self) {
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workstation_instance_mac() {
        let m = mac_from_instance("raspberrypi [2c:cf:67:aa:bb:c2]._workstation._tcp.local.");
        assert_eq!(m, Some("2c:cf:67:aa:bb:c2".parse().unwrap()));
        assert_eq!(mac_from_instance("raspberrypi._ssh._tcp.local."), None);
    }
}
