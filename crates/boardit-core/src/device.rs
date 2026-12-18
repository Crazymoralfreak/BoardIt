//! Device model: what BoardIt knows about a board, with or without a connection.

use std::fmt;
use std::net::IpAddr;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// MAC address. Devices found by several channels are deduplicated by it (FR 3.1.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MacAddr(pub [u8; 6]);

impl MacAddr {
    /// First three bytes: the vendor prefix (OUI).
    pub fn oui(&self) -> [u8; 3] {
        [self.0[0], self.0[1], self.0[2]]
    }
}

impl fmt::Display for MacAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = self.0;
        write!(
            f,
            "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            b[0], b[1], b[2], b[3], b[4], b[5]
        )
    }
}

impl fmt::Debug for MacAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invalid MAC address: {0:?}")]
pub struct ParseMacError(String);

impl FromStr for MacAddr {
    type Err = ParseMacError;

    /// Accepts `aa:bb:cc:dd:ee:ff` and `aa-bb-cc-dd-ee-ff` (Windows `arp -a`), any case.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseMacError(s.to_owned());
        let parts: Vec<&str> = s.split([':', '-']).collect();
        if parts.len() != 6 {
            return Err(err());
        }
        let mut out = [0u8; 6];
        for (slot, part) in out.iter_mut().zip(parts) {
            if part.len() != 2 {
                return Err(err());
            }
            *slot = u8::from_str_radix(part, 16).map_err(|_| err())?;
        }
        Ok(MacAddr(out))
    }
}

impl TryFrom<String> for MacAddr {
    type Error = ParseMacError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<MacAddr> for String {
    fn from(m: MacAddr) -> Self {
        m.to_string()
    }
}

/// Stable identity of a device: MAC when known, otherwise the address it was first seen at.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum DeviceId {
    Mac(MacAddr),
    Host(String),
}

/// How the client reaches the board (FR 3.1.8), in default priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Wifi,
    Ethernet,
    UsbGadget,
    Serial,
}

/// Which discovery channel reported the device (FR 3.1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoverySource {
    Mdns,
    HostnameProbe,
    Arp,
    /// Polite TCP sweep of the local subnet (port 22).
    Scan,
    Ble,
    Usb,
    Manual,
}

/// What we know about SSH on the board without logging in (FR 3.1.4, 3.2.6, 3.2.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SshStatus {
    #[default]
    Unknown,
    /// Port 22 answers with an SSH banner.
    Available,
    /// The board answers, but port 22 is closed.
    Disabled,
    /// SSH answers, but no saved credentials work.
    AuthRequired,
}

/// Level of control: 0 = plain SSH, 1 = boardit-agent installed on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Tier {
    #[default]
    Tier0,
    Tier1,
}

/// A board as shown on its card, before or after connecting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub hostname: Option<String>,
    /// e.g. "Raspberry Pi 5 Model B Rev 1.0", from mDNS TXT or `/proc/device-tree/model`.
    pub model: Option<String>,
    pub addresses: Vec<IpAddr>,
    pub mac: Option<MacAddr>,
    pub transport: Option<Transport>,
    pub sources: Vec<DiscoverySource>,
    pub ssh: SshStatus,
    /// First line the SSH server sent, e.g. `SSH-2.0-OpenSSH_10.0p2 Debian-7`.
    #[serde(default)]
    pub ssh_banner: Option<String>,
    /// MAC vendor prefix or hostname says this is a Raspberry Pi.
    #[serde(default)]
    pub is_raspberry_pi: bool,
    /// mDNS service types seen, e.g. `_ssh._tcp`.
    #[serde(default)]
    pub services: Vec<String>,
    pub tier: Tier,
    /// Unix time in milliseconds when any channel last saw the device.
    pub last_seen_ms: Option<u64>,
}

impl Device {
    pub fn new(id: DeviceId) -> Self {
        let mac = match &id {
            DeviceId::Mac(m) => Some(*m),
            DeviceId::Host(_) => None,
        };
        Self {
            id,
            hostname: None,
            model: None,
            addresses: Vec::new(),
            mac,
            transport: None,
            sources: Vec::new(),
            ssh: SshStatus::Unknown,
            ssh_banner: None,
            is_raspberry_pi: false,
            services: Vec::new(),
            tier: Tier::Tier0,
            last_seen_ms: None,
        }
    }

    /// Display name for lists: hostname, else first address, else the id.
    pub fn display_name(&self) -> String {
        if let Some(h) = &self.hostname {
            return h.clone();
        }
        if let Some(a) = self.addresses.first() {
            return a.to_string();
        }
        match &self.id {
            DeviceId::Mac(m) => m.to_string(),
            DeviceId::Host(h) => h.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_parses_colon_and_dash_forms() {
        let a: MacAddr = "D8:3A:DD:01:02:03".parse().unwrap();
        let b: MacAddr = "d8-3a-dd-01-02-03".parse().unwrap();
        assert_eq!(a, b);
        assert_eq!(a.to_string(), "d8:3a:dd:01:02:03");
        assert_eq!(a.oui(), [0xd8, 0x3a, 0xdd]);
    }

    #[test]
    fn mac_rejects_garbage() {
        for bad in [
            "",
            "d8:3a:dd:01:02",
            "d8:3a:dd:01:02:zz",
            "d83add010203",
            "d8:3a:dd:01:02:003",
        ] {
            assert!(bad.parse::<MacAddr>().is_err(), "{bad} should fail");
        }
    }

    #[test]
    fn device_roundtrips_through_json() {
        let mut d = Device::new(DeviceId::Mac("2c:cf:67:00:00:01".parse().unwrap()));
        d.hostname = Some("pi-field-01".into());
        d.addresses.push("192.168.1.42".parse().unwrap());
        d.sources.push(DiscoverySource::Mdns);
        d.ssh = SshStatus::Available;
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"2c:cf:67:00:00:01\""));
        let back: Device = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn display_name_falls_back() {
        let mut d = Device::new(DeviceId::Host("raspberrypi.local".into()));
        assert_eq!(d.display_name(), "raspberrypi.local");
        d.addresses.push("10.0.0.5".parse().unwrap());
        assert_eq!(d.display_name(), "10.0.0.5");
        d.hostname = Some("pi".into());
        assert_eq!(d.display_name(), "pi");
    }
}
