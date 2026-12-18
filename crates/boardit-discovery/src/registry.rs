//! Merges observations from all channels into one device list (FR 3.1.2: dedup by MAC).
//! Pure logic, no I/O: the engine feeds it and forwards the changes.

use std::collections::HashMap;
use std::net::IpAddr;

use boardit_core::{Device, DeviceId, DiscoverySource, MacAddr, SshStatus};

use crate::oui;

/// One sighting of a device by one channel.
#[derive(Debug, Clone, Default)]
pub struct Observation {
    pub source: Option<DiscoverySource>,
    pub hostname: Option<String>,
    pub ips: Vec<IpAddr>,
    pub mac: Option<MacAddr>,
    pub model: Option<String>,
    pub service: Option<String>,
    pub ssh: Option<(SshStatus, Option<String>)>,
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Upsert(Device),
    Lost(DeviceId),
}

#[derive(Debug, Default)]
pub struct Registry {
    /// Only start tracking devices that look like a Raspberry Pi (MAC prefix or hostname).
    pub boards_only: bool,
    devices: Vec<Device>,
    /// Last ARP knowledge, used to attach MACs to mDNS-only sightings.
    arp: HashMap<IpAddr, MacAddr>,
    lost: Vec<DeviceId>,
}

fn normalize_host(h: &str) -> String {
    h.trim_end_matches('.')
        .trim_end_matches(".local")
        .to_ascii_lowercase()
}

impl Registry {
    pub fn new(boards_only: bool) -> Self {
        Self {
            boards_only,
            ..Default::default()
        }
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn is_online(&self, id: &DeviceId) -> bool {
        self.devices.iter().any(|d| &d.id == id) && !self.lost.contains(id)
    }

    pub fn set_arp(&mut self, table: &[(IpAddr, MacAddr)]) {
        self.arp = table.iter().copied().collect();
    }

    fn find(&self, obs: &Observation, mac: Option<MacAddr>) -> Option<usize> {
        if let Some(m) = mac
            && let Some(i) = self.devices.iter().position(|d| d.mac == Some(m))
        {
            return Some(i);
        }
        if let Some(h) = &obs.hostname {
            let h = normalize_host(h);
            if let Some(i) = self
                .devices
                .iter()
                .position(|d| d.hostname.as_deref().map(normalize_host).as_deref() == Some(&h))
            {
                return Some(i);
            }
        }
        // Same address and no conflicting MAC (a DHCP lease may move to another board).
        self.devices.iter().position(|d| {
            (d.mac.is_none() || mac.is_none() || d.mac == mac)
                && obs.ips.iter().any(|ip| d.addresses.contains(ip))
        })
    }

    /// Apply a sighting. Returns the device if anything visible changed.
    pub fn observe(&mut self, obs: Observation) -> Option<Change> {
        let mac = obs
            .mac
            .or_else(|| obs.ips.iter().find_map(|ip| self.arp.get(ip).copied()));
        let idx = match self.find(&obs, mac) {
            Some(i) => i,
            None => {
                let is_board = mac.as_ref().is_some_and(oui::is_board)
                    || obs
                        .hostname
                        .as_deref()
                        .is_some_and(oui::hostname_looks_like_board)
                    || obs.source == Some(DiscoverySource::Manual);
                if self.boards_only && !is_board {
                    return None;
                }
                let id = match (mac, &obs.hostname, obs.ips.first()) {
                    (Some(m), _, _) => DeviceId::Mac(m),
                    (None, Some(h), _) => DeviceId::Host(normalize_host(h)),
                    (None, None, Some(ip)) => DeviceId::Host(ip.to_string()),
                    (None, None, None) => return None,
                };
                self.devices.push(Device::new(id));
                self.devices.len() - 1
            }
        };
        let before = self.devices[idx].clone();
        let was_lost = self.lost.contains(&before.id);
        let d = &mut self.devices[idx];

        if d.mac.is_none() {
            d.mac = mac;
        }
        if let Some(h) = &obs.hostname {
            d.hostname = Some(normalize_host(h));
        }
        for ip in &obs.ips {
            if !d.addresses.contains(ip) {
                // IPv4 first: that is what we connect to.
                if ip.is_ipv4() {
                    d.addresses.insert(0, *ip);
                } else {
                    d.addresses.push(*ip);
                }
            }
        }
        if let Some(m) = &obs.model {
            d.model = Some(m.clone());
        }
        if let Some(src) = obs.source
            && !d.sources.contains(&src)
        {
            d.sources.push(src);
        }
        if let Some(svc) = &obs.service
            && !d.services.contains(svc)
        {
            d.services.push(svc.clone());
        }
        if let Some((status, banner)) = &obs.ssh {
            d.ssh = *status;
            if banner.is_some() {
                d.ssh_banner = banner.clone();
            }
        }
        d.is_raspberry_pi = d.mac.as_ref().is_some_and(oui::is_raspberry_pi)
            || d.hostname
                .as_deref()
                .is_some_and(oui::hostname_looks_like_pi);
        if d.model.is_none() && d.is_raspberry_pi {
            d.model = Some("Raspberry Pi".into());
        }

        let mut visible = d.clone();
        visible.last_seen_ms = before.last_seen_ms;
        let changed = visible != before || was_lost;
        d.last_seen_ms = Some(obs.at_ms.max(before.last_seen_ms.unwrap_or(0)));
        if was_lost {
            self.lost.retain(|id| id != &d.id);
        }
        changed.then(|| Change::Upsert(d.clone()))
    }

    /// Mark devices not seen for `ttl_ms` as lost. Each loss is reported once.
    pub fn expire(&mut self, now_ms: u64, ttl_ms: u64) -> Vec<Change> {
        let mut out = Vec::new();
        for d in &self.devices {
            let stale = d
                .last_seen_ms
                .is_none_or(|t| now_ms.saturating_sub(t) > ttl_ms);
            if stale && !self.lost.contains(&d.id) {
                self.lost.push(d.id.clone());
                out.push(Change::Lost(d.id.clone()));
            }
        }
        out
    }

    /// Online devices only.
    pub fn online(&self) -> Vec<Device> {
        self.devices
            .iter()
            .filter(|d| !self.lost.contains(&d.id))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn mdns(host: &str, addr: &str, at: u64) -> Observation {
        Observation {
            source: Some(DiscoverySource::Mdns),
            hostname: Some(format!("{host}.local.")),
            ips: vec![ip(addr)],
            service: Some("_ssh._tcp".into()),
            at_ms: at,
            ..Default::default()
        }
    }

    fn arp(addr: &str, mac: &str, at: u64) -> Observation {
        Observation {
            source: Some(DiscoverySource::Arp),
            ips: vec![ip(addr)],
            mac: Some(mac.parse().unwrap()),
            at_ms: at,
            ..Default::default()
        }
    }

    #[test]
    fn mdns_then_arp_merge_into_one_device() {
        let mut r = Registry::default();
        assert!(r.observe(mdns("raspberrypi", "192.168.1.50", 1)).is_some());
        let c = r
            .observe(arp("192.168.1.50", "2c:cf:67:aa:bb:c2", 2))
            .unwrap();
        let Change::Upsert(d) = c else { panic!() };
        assert_eq!(r.devices().len(), 1);
        assert_eq!(d.hostname.as_deref(), Some("raspberrypi"));
        assert_eq!(d.mac, Some("2c:cf:67:aa:bb:c2".parse().unwrap()));
        assert_eq!(d.sources, vec![DiscoverySource::Mdns, DiscoverySource::Arp]);
        assert!(d.is_raspberry_pi);
    }

    #[test]
    fn arp_knowledge_attaches_mac_to_mdns() {
        let mut r = Registry::default();
        r.set_arp(&[(ip("192.168.1.50"), "2c:cf:67:aa:bb:c2".parse().unwrap())]);
        let Some(Change::Upsert(d)) = r.observe(mdns("raspberrypi", "192.168.1.50", 1)) else {
            panic!()
        };
        assert_eq!(d.id, DeviceId::Mac("2c:cf:67:aa:bb:c2".parse().unwrap()));
    }

    #[test]
    fn boards_only_ignores_other_hosts() {
        let mut r = Registry::new(true);
        assert!(
            r.observe(arp("192.168.0.10", "00:11:22:33:44:55", 1))
                .is_none()
        );
        assert!(r.observe(mdns("nas", "192.168.0.11", 1)).is_none());
        assert!(r.observe(mdns("raspberrypi", "192.168.1.50", 1)).is_some());
        assert!(
            r.observe(arp("192.168.0.76", "d8:3a:dd:00:00:01", 1))
                .is_some()
        );
        assert_eq!(r.devices().len(), 2);
    }

    #[test]
    fn two_boards_stay_separate() {
        let mut r = Registry::default();
        r.observe(arp("192.168.1.50", "2c:cf:67:00:00:01", 1));
        r.observe(arp("192.168.0.76", "2c:cf:67:00:00:02", 1));
        assert_eq!(r.devices().len(), 2);
    }

    #[test]
    fn repeated_sighting_is_not_a_change() {
        let mut r = Registry::default();
        assert!(r.observe(mdns("pi", "10.0.0.5", 1)).is_some());
        assert!(r.observe(mdns("pi", "10.0.0.5", 2)).is_none());
    }

    #[test]
    fn expiry_reports_once_and_comes_back() {
        let mut r = Registry::default();
        r.observe(mdns("pi", "10.0.0.5", 1_000));
        assert!(r.expire(5_000, 10_000).is_empty());
        let lost = r.expire(20_000, 10_000);
        assert_eq!(lost.len(), 1);
        assert!(r.expire(30_000, 10_000).is_empty());
        assert!(r.online().is_empty());
        assert!(
            r.observe(mdns("pi", "10.0.0.5", 31_000)).is_some(),
            "back online is a change"
        );
        assert_eq!(r.online().len(), 1);
    }

    #[test]
    fn ssh_status_updates() {
        let mut r = Registry::default();
        r.observe(arp("10.0.0.5", "d8:3a:dd:00:00:01", 1));
        let obs = Observation {
            ips: vec![ip("10.0.0.5")],
            ssh: Some((SshStatus::Disabled, None)),
            at_ms: 2,
            ..Default::default()
        };
        let Some(Change::Upsert(d)) = r.observe(obs) else {
            panic!()
        };
        assert_eq!(d.ssh, SshStatus::Disabled);
    }
}
