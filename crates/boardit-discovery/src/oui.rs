//! MAC vendor prefixes (OUI) registered to Raspberry Pi.
//! Source: IEEE MA-L registry entries for "Raspberry Pi Foundation" and
//! "Raspberry Pi (Trading) Ltd". Re-check the registry when new boards ship.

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

pub fn is_raspberry_pi(mac: &MacAddr) -> bool {
    RASPBERRY_PI_OUIS.contains(&mac.oui())
}

/// Hostname heuristics for boards whose MAC we do not know (e.g. found via mDNS on another
/// subnet): default Raspberry Pi OS names and common variants.
pub fn hostname_looks_like_pi(hostname: &str) -> bool {
    let h = hostname.to_ascii_lowercase();
    h.starts_with("raspberrypi") || h.starts_with("rpi") || h.starts_with("pi-") || h == "pi"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_prefixes() {
        assert!(is_raspberry_pi(&"2c:cf:67:aa:bb:c2".parse().unwrap()));
        assert!(is_raspberry_pi(&"B8-27-EB-00-00-01".parse().unwrap()));
        assert!(!is_raspberry_pi(&"00:11:22:33:44:55".parse().unwrap()));
    }

    #[test]
    fn hostnames() {
        assert!(hostname_looks_like_pi("raspberrypi"));
        assert!(hostname_looks_like_pi("RaspberryPi5"));
        assert!(hostname_looks_like_pi("pi-field-01"));
        assert!(!hostname_looks_like_pi("nas"));
        assert!(!hostname_looks_like_pi("pixel"));
    }
}
