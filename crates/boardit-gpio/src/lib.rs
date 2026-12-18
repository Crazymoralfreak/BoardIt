//! The Raspberry Pi 40-pin header and everything BoardIt does with it.
//!
//! * [`header`] — the pin table (physical number ↔ BCM, power, ground, functions);
//! * [`HELPER`] — the Python helper that runs on the board (JSON lines over SSH);
//! * [`protocol`] — the messages of that helper;
//! * [`safety`] — limits and the explanation of a locked pin;
//! * [`vcd`] — logic capture export for PulseView / GTKWave;
//! * [`i2c`] — names of the chips found on an I2C bus;
//! * [`wiring`] — parts on pins, resistor advice, dangerous circuits, gpiozero code;
//! * [`virtual_board`] — the same protocol without hardware, for lessons and tests.

pub mod header;
pub mod i2c;
pub mod protocol;
pub mod safety;
pub mod vcd;
pub mod virtual_board;
pub mod wiring;

/// The helper script; `python3 -c` cannot take it (stdin is the protocol),
/// so it is written to a temporary file by [`launch_command`].
pub const HELPER: &str = include_str!("helper.py");

/// Shell command that starts the helper on the board: the script travels in
/// base64 inside the command, is written to `$XDG_RUNTIME_DIR` (or /tmp),
/// started, and removed two seconds later (Python has read it by then).
pub fn launch_command() -> String {
    launch_command_with(None)
}

/// [`launch_command`] for a board that is not a Raspberry Pi: `map` says which gpiochip
/// line each header pin is ([`header::PinMap::helper_json`]).
pub fn launch_command_with(map: Option<&header::PinMap>) -> String {
    let b64 = base64_encode(HELPER.as_bytes());
    let env = map
        .map(|m| {
            format!(
                "BOARDIT_GPIO_MAP_B64='{}' ",
                base64_encode(m.helper_json().as_bytes())
            )
        })
        .unwrap_or_default();
    format!(
        "d=\"${{XDG_RUNTIME_DIR:-/tmp}}\"; f=\"$d/boardit-gpio-$$.py\"; \
         umask 077; echo '{b64}' | base64 -d > \"$f\" && \
         {{ (sleep 2; rm -f \"$f\") & {env}python3 -u \"$f\"; }}"
    )
}

/// Minimal standard base64 (the helper travels inside a shell command).
pub fn base64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes standard base64; invalid input gives `None`.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = (n << 6) | val(c)?;
        }
        n <<= 6 * pad as u32;
        let decoded = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&decoded[..3 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for s in ["", "a", "ab", "abc", "abcd", "привет, GPIO!"] {
            let e = base64_encode(s.as_bytes());
            assert_eq!(base64_decode(&e).unwrap(), s.as_bytes());
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert!(base64_decode("@@@@").is_none());
    }

    #[test]
    fn launch_command_carries_the_helper() {
        let cmd = launch_command();
        assert!(cmd.contains("python3 -u"));
        let start = cmd.find("echo '").unwrap() + 6;
        let end = cmd[start..].find('\'').unwrap() + start;
        let script = base64_decode(&cmd[start..end]).unwrap();
        assert_eq!(script, HELPER.as_bytes());
        assert!(!cmd[start..end].contains('\''));
    }
}
