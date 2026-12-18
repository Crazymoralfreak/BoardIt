//! Reading the OS neighbour (ARP) table without raw sockets or drivers.
//! Linux: `/proc/net/arp`; Windows: `arp -a`; macOS: `arp -an`.

use std::net::IpAddr;
use std::sync::LazyLock;

use boardit_core::MacAddr;
use regex::Regex;

pub type ArpEntry = (IpAddr, MacAddr);

fn usable(mac: &MacAddr) -> bool {
    // Skip incomplete (00:..), broadcast (ff:..) and multicast (01:00:5e / 33:33) entries.
    let b = mac.0;
    b != [0; 6] && b != [0xff; 6] && b[0] & 0x01 == 0
}

/// Windows `arp -a`: `  192.168.1.50          2c-cf-67-aa-bb-c2     dynamic`
/// (the type column is localized, so only the first two columns are used).
pub fn parse_windows(text: &str) -> Vec<ArpEntry> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^\s*(\d{1,3}(?:\.\d{1,3}){3})\s+([0-9a-fA-F]{2}(?:-[0-9a-fA-F]{2}){5})\s")
            .expect("regex")
    });
    collect(
        RE.captures_iter(text)
            .map(|c| (c[1].to_owned(), c[2].to_owned())),
    )
}

/// Linux `/proc/net/arp`: `192.168.1.50 0x1 0x2 2c:cf:67:aa:bb:c2 * wlan0`
pub fn parse_linux(text: &str) -> Vec<ArpEntry> {
    collect(text.lines().skip(1).filter_map(|l| {
        let cols: Vec<&str> = l.split_whitespace().collect();
        // Flags 0x0 means incomplete.
        (cols.len() >= 4 && cols[2] != "0x0").then(|| (cols[0].to_owned(), cols[3].to_owned()))
    }))
}

/// macOS `arp -an`: `? (192.168.1.50) at 2c:cf:67:aa:bb:c2 on en0 ifscope [ethernet]`.
/// macOS drops leading zeros (`b8:27:eb:1:2:3`), so octets are padded before parsing.
pub fn parse_macos(text: &str) -> Vec<ArpEntry> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\((\d{1,3}(?:\.\d{1,3}){3})\) at ([0-9a-fA-F]{1,2}(?::[0-9a-fA-F]{1,2}){5})\b")
            .expect("regex")
    });
    collect(RE.captures_iter(text).map(|c| {
        let mac = c[2]
            .split(':')
            .map(|o| format!("{o:0>2}"))
            .collect::<Vec<_>>()
            .join(":");
        (c[1].to_owned(), mac)
    }))
}

fn collect(rows: impl Iterator<Item = (String, String)>) -> Vec<ArpEntry> {
    let mut out: Vec<ArpEntry> = rows
        .filter_map(|(ip, mac)| Some((ip.parse().ok()?, mac.parse().ok()?)))
        .filter(|(_, mac)| usable(mac))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Current ARP table of this machine. Errors are logged and yield an empty table.
pub async fn read_table() -> Vec<ArpEntry> {
    #[cfg(target_os = "linux")]
    {
        match tokio::fs::read_to_string("/proc/net/arp").await {
            Ok(t) => parse_linux(&t),
            Err(e) => {
                tracing::debug!("read /proc/net/arp: {e}");
                Vec::new()
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        type Parser = fn(&str) -> Vec<ArpEntry>;
        #[cfg(windows)]
        let (args, parse): (&[&str], Parser) = (&["-a"], parse_windows);
        #[cfg(not(windows))]
        let (args, parse): (&[&str], Parser) = (&["-an"], parse_macos);
        match crate::util::command("arp").args(args).output().await {
            Ok(o) => parse(&String::from_utf8_lossy(&o.stdout)),
            Err(e) => {
                tracing::debug!("arp: {e}");
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_output() {
        // Real `arp -a` output from a Russian Windows 11 (type column localized).
        let t = "\nИнтерфейс: 192.168.1.20 --- 0x5\n  адрес в Интернете      Физический адрес      Тип\n  192.168.0.1           c8-3a-35-11-22-33     динамический\n  192.168.1.50          2c-cf-67-aa-bb-c2     динамический\n  192.168.0.255         ff-ff-ff-ff-ff-ff     статический\n  224.0.0.22            01-00-5e-00-00-16     статический\n";
        let e = parse_windows(t);
        assert_eq!(e.len(), 2);
        assert!(e.contains(&(
            "192.168.1.50".parse().unwrap(),
            "2c:cf:67:aa:bb:c2".parse().unwrap()
        )));
    }

    #[test]
    fn linux_output() {
        let t = "IP address       HW type     Flags       HW address            Mask     Device\n192.168.1.50     0x1         0x2         2c:cf:67:aa:bb:c2     *        wlan0\n192.168.0.9      0x1         0x0         00:00:00:00:00:00     *        wlan0\n";
        assert_eq!(
            parse_linux(t),
            vec![(
                "192.168.1.50".parse().unwrap(),
                "2c:cf:67:aa:bb:c2".parse().unwrap()
            )]
        );
    }

    #[test]
    fn macos_output_pads_octets() {
        let t = "? (192.168.1.50) at b8:27:eb:1:2:a on en0 ifscope [ethernet]\n? (192.168.0.1) at (incomplete) on en0 ifscope [ethernet]\n";
        assert_eq!(
            parse_macos(t),
            vec![(
                "192.168.1.50".parse().unwrap(),
                "b8:27:eb:01:02:0a".parse().unwrap()
            )]
        );
    }
}
