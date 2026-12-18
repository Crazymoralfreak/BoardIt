//! MAC vendor prefixes (OUI) and host names of single-board computers.
//! Source: IEEE MA-L registry entries for "Raspberry Pi Foundation", "Raspberry Pi (Trading)
//! Ltd" and "NVIDIA". Re-check the registry when new boards ship. Other boards (Orange Pi,
//! Radxa, Banana Pi…) use the network chip maker's prefix, so they are known by host name.

use boardit_core::MacAddr;

pub const RASPBERRY_PI_OUIS: &[[u8; 3]] = &[
    [0xb8, 0x27, 0xeb], // Pi 1–3, Zero (Foundation)
    [0xdc, 0xa6, 0x32], // Pi 4
    [0xe4, 0x5f, 0x01], // Pi 4, 400
    [0x28, 0xcd, 0xc1], // Pico W, CM4
    [0xd8, 0x3a, 0xdd], // Pi 5, Zero 2 W
    [0x2c, 0xcf, 0x67], // Pi 5, 500
    [0x88, 0xa2, 0x9e], // Pi 5, CM5
];

/// NVIDIA: Jetson developer kits.
pub const NVIDIA_OUIS: &[[u8; 3]] = &[[0x00, 0x04, 0x4b], [0x48, 0xb0, 0x2d]];

pub fn is_raspberry_pi(mac: &MacAddr) -> bool {
    RASPBERRY_PI_OUIS.contains(&mac.oui())
}

/// A Raspberry Pi or a Jetson by its network adapter.
pub fn is_board(mac: &MacAddr) -> bool {
    is_raspberry_pi(mac) || NVIDIA_OUIS.contains(&mac.oui())
}

/// Hostname heuristics for boards whose MAC we do not know (e.g. found via mDNS on another
/// subnet): default Raspberry Pi OS names and common variants.
pub fn hostname_looks_like_pi(hostname: &str) -> bool {
    let h = hostname.to_ascii_lowercase();
    h.starts_with("raspberrypi") || h.starts_with("rpi") || h.starts_with("pi-") || h == "pi"
}

/// Default host names of the images of other boards (Armbian names the host after the board).
pub fn hostname_looks_like_board(hostname: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "orangepi",
        "rock",
        "radxa",
        "bananapi",
        "bpi-",
        "jetson",
        "nvidia",
        "odroid",
        "lepotato",
        "libretech",
        "nanopi",
        "pine64",
        "rockpro64",
        "khadas",
        "visionfive",
    ];
    let h = hostname.to_ascii_lowercase();
    hostname_looks_like_pi(&h) || PREFIXES.iter().any(|p| h.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_prefixes() {
        assert!(is_raspberry_pi(&"2c:cf:67:aa:bb:c2".parse().unwrap()));
        assert!(is_raspberry_pi(&"B8-27-EB-00-00-01".parse().unwrap()));
        assert!(!is_raspberry_pi(&"00:11:22:33:44:55".parse().unwrap()));
        assert!(is_board(&"48:b0:2d:00:00:01".parse().unwrap()));
        assert!(!is_board(&"00:11:22:33:44:55".parse().unwrap()));
    }

    #[test]
    fn hostnames() {
        assert!(hostname_looks_like_pi("raspberrypi"));
        assert!(hostname_looks_like_pi("RaspberryPi5"));
        assert!(hostname_looks_like_pi("pi-field-01"));
        assert!(!hostname_looks_like_pi("nas"));
        assert!(!hostname_looks_like_pi("pixel"));
        assert!(hostname_looks_like_board("orangepi5"));
        assert!(hostname_looks_like_board("rock-5b"));
        assert!(hostname_looks_like_board("jetson-orin"));
        assert!(!hostname_looks_like_board("nas"));
        assert!(!hostname_looks_like_board("ubuntu"));
    }
}
