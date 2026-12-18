//! ESP devices on the network, found over mDNS: ESPHome (`_esphomelib._tcp`), Arduino OTA
//! (`_arduino._tcp`) and Tasmota (`_http._tcp` named `tasmota-…`). WebREPL announces
//! nothing, so those are added by address.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NetKind {
    Esphome,
    ArduinoOta,
    Tasmota,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetDevice {
    /// The instance name: what the firmware calls itself.
    pub name: String,
    /// `garden-relay.local.`
    pub host: String,
    pub addresses: Vec<IpAddr>,
    pub port: u16,
    pub kind: NetKind,
    /// TXT record: ESPHome's `version`, `platform`, `board`; Arduino's `board`, `auth_upload`.
    pub txt: BTreeMap<String, String>,
}

impl NetDevice {
    /// Arduino OTA asks for a password (its TXT says `auth_upload=yes`).
    pub fn ota_password(&self) -> bool {
        self.txt.get("auth_upload").is_some_and(|v| v == "yes")
    }
    /// The device's web page (ESPHome `web_server`, Tasmota), when it has one.
    pub fn web_url(&self) -> Option<String> {
        let ip = self.addresses.iter().find(|a| a.is_ipv4())?;
        match self.kind {
            NetKind::Tasmota => Some(format!("http://{ip}:{}/", self.port)),
            NetKind::Esphome => Some(format!("http://{ip}/")),
            NetKind::ArduinoOta => None,
        }
    }
}

const TYPES: &[(&str, NetKind)] = &[
    ("_esphomelib._tcp.local.", NetKind::Esphome),
    ("_arduino._tcp.local.", NetKind::ArduinoOta),
    ("_http._tcp.local.", NetKind::Tasmota),
];

fn instance(fullname: &str, ty: &str) -> String {
    fullname
        .strip_suffix(ty)
        .unwrap_or(fullname)
        .trim_end_matches('.')
        .replace("\\.", ".")
}

/// Kind of a resolved service, or `None` for HTTP services that are not Tasmota.
pub fn kind_of(ty: &str, name: &str, host: &str) -> Option<NetKind> {
    let (_, kind) = TYPES.iter().find(|(t, _)| *t == ty)?;
    if *kind == NetKind::Tasmota {
        let n = name.to_ascii_lowercase();
        let h = host.to_ascii_lowercase();
        if !(n.starts_with("tasmota") || h.starts_with("tasmota")) {
            return None;
        }
    }
    Some(*kind)
}

/// Listen for `wait` and return what answered.
pub fn browse(wait: Duration) -> Result<Vec<NetDevice>, String> {
    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    let mut rxs = Vec::new();
    for (ty, _) in TYPES {
        if let Ok(rx) = daemon.browse(ty) {
            rxs.push(rx);
        }
    }
    let deadline = Instant::now() + wait;
    let mut found: BTreeMap<String, NetDevice> = BTreeMap::new();
    while Instant::now() < deadline {
        for rx in &rxs {
            while let Ok(ev) = rx.try_recv() {
                let ServiceEvent::ServiceResolved(svc) = ev else {
                    continue;
                };
                let name = instance(&svc.fullname, &svc.ty_domain);
                let Some(kind) = kind_of(&svc.ty_domain, &name, &svc.host) else {
                    continue;
                };
                let mut addresses: Vec<IpAddr> =
                    svc.addresses.iter().map(|a| a.to_ip_addr()).collect();
                addresses.sort_by_key(|a| !a.is_ipv4());
                let txt = svc
                    .txt_properties
                    .iter()
                    .map(|p| (p.key().to_owned(), p.val_str().to_owned()))
                    .collect();
                found.insert(
                    format!("{}|{:?}", svc.host, kind),
                    NetDevice {
                        name,
                        host: svc.host.clone(),
                        addresses,
                        port: svc.port,
                        kind,
                        txt,
                    },
                );
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    for (ty, _) in TYPES {
        let _ = daemon.stop_browse(ty);
    }
    let _ = daemon.shutdown();
    Ok(found.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_names() {
        assert_eq!(
            kind_of("_esphomelib._tcp.local.", "garden", "garden.local."),
            Some(NetKind::Esphome)
        );
        assert_eq!(
            kind_of("_http._tcp.local.", "tasmota-1A2B", "tasmota-1a2b.local."),
            Some(NetKind::Tasmota)
        );
        assert_eq!(
            kind_of("_http._tcp.local.", "printer", "printer.local."),
            None
        );
        assert_eq!(
            instance(
                "garden\\.relay._arduino._tcp.local.",
                "_arduino._tcp.local."
            ),
            "garden.relay"
        );
        let d = NetDevice {
            name: "x".into(),
            host: "x.local.".into(),
            addresses: vec!["192.168.1.60".parse().unwrap()],
            port: 3232,
            kind: NetKind::ArduinoOta,
            txt: BTreeMap::from([("auth_upload".into(), "yes".into())]),
        };
        assert!(d.ota_password());
        assert_eq!(d.web_url(), None);
    }
}
