//! Local network facts: which interfaces are up, their IPv4 subnets and gateways.

use std::net::Ipv4Addr;

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LocalNet {
    pub interface: String,
    pub addr: Ipv4Addr,
    pub prefix_len: u8,
    pub gateway: Option<Ipv4Addr>,
    pub is_default: bool,
}

impl LocalNet {
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        let mask = if self.prefix_len == 0 {
            0
        } else {
            u32::MAX << (32 - self.prefix_len)
        };
        (u32::from(ip) & mask) == (u32::from(self.addr) & mask)
    }

    /// Host addresses of the subnet, excluding ours, network and broadcast.
    /// Only for /22 and smaller subnets: larger ones are not swept (NFR 5.2.2).
    pub fn sweep_hosts(&self) -> Vec<Ipv4Addr> {
        if self.prefix_len < 22 || self.prefix_len > 30 {
            return Vec::new();
        }
        let mask = u32::MAX << (32 - self.prefix_len);
        let net = u32::from(self.addr) & mask;
        let bcast = net | !mask;
        (net + 1..bcast)
            .map(Ipv4Addr::from)
            .filter(|ip| *ip != self.addr)
            .collect()
    }
}

/// Up, non-loopback interfaces with a private IPv4 address. Virtual adapters (Hyper-V,
/// WSL, Docker, VPN) are kept but sorted after the one with the default route.
pub fn local_networks() -> Vec<LocalNet> {
    let default_idx = netdev::get_default_interface().ok().map(|i| i.index);
    let mut out = Vec::new();
    for iface in netdev::get_interfaces() {
        if !iface.is_up() || iface.is_loopback() {
            continue;
        }
        let gateway = iface.gateway.as_ref().and_then(|g| g.ipv4.first().copied());
        let name = iface
            .friendly_name
            .clone()
            .unwrap_or_else(|| iface.name.clone());
        for net in &iface.ipv4 {
            let addr = net.addr();
            if !addr.is_private() || addr.is_link_local() {
                continue;
            }
            out.push(LocalNet {
                interface: name.clone(),
                addr,
                prefix_len: net.prefix_len(),
                gateway,
                is_default: Some(iface.index) == default_idx,
            });
        }
    }
    out.sort_by_key(LocalNet::rank);
    out
}

impl LocalNet {
    /// Lower is better: a real LAN (has a gateway, not a /32 point-to-point VPN link)
    /// beats the default route, which on a VPN machine is the tunnel.
    fn rank(&self) -> (bool, bool, bool) {
        (
            self.prefix_len >= 31,
            self.gateway.is_none(),
            !self.is_default,
        )
    }

    /// The network a board at `ip` would be reached through, else the best LAN.
    pub fn pick(nets: &[LocalNet], ip: Option<Ipv4Addr>) -> Option<&LocalNet> {
        ip.and_then(|ip| nets.iter().find(|n| n.prefix_len < 31 && n.contains(ip)))
            .or_else(|| nets.iter().min_by_key(|n| n.rank()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subnet_math() {
        let n = LocalNet {
            interface: "wlan".into(),
            addr: "192.168.1.20".parse().unwrap(),
            prefix_len: 24,
            gateway: None,
            is_default: true,
        };
        assert!(n.contains("192.168.1.50".parse().unwrap()));
        assert!(!n.contains("192.168.2.75".parse().unwrap()));
        let hosts = n.sweep_hosts();
        assert_eq!(hosts.len(), 253);
        assert!(!hosts.contains(&"192.168.1.20".parse().unwrap()));
        assert_eq!(hosts[0], "192.168.1.1".parse::<Ipv4Addr>().unwrap());
        let big = LocalNet {
            prefix_len: 16,
            ..n.clone()
        };
        assert!(big.sweep_hosts().is_empty());
    }

    #[test]
    fn vpn_default_route_does_not_win() {
        let vpn = LocalNet {
            interface: "vpn".into(),
            addr: "10.67.60.115".parse().unwrap(),
            prefix_len: 32,
            gateway: None,
            is_default: true,
        };
        let wifi = LocalNet {
            interface: "wifi".into(),
            addr: "192.168.1.20".parse().unwrap(),
            prefix_len: 24,
            gateway: Some("192.168.0.1".parse().unwrap()),
            is_default: false,
        };
        let nets = vec![vpn, wifi];
        assert_eq!(LocalNet::pick(&nets, None).unwrap().interface, "wifi");
        assert_eq!(
            LocalNet::pick(&nets, Some("192.168.1.50".parse().unwrap()))
                .unwrap()
                .interface,
            "wifi"
        );
    }
}
