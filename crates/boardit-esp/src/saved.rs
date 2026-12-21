//! ESP boards the user keeps ("my boards"): remembered by MAC, not by port name.
//!
//! A port name changes (COM13 while the program runs, COM18 in the bootloader, another
//! after a hub), and only the bootloader can tell the MAC, which restarts the board. So a
//! board is saved once its chip has been read, and found again on later runs by what the
//! port list tells without opening anything: the USB serial number when it is the board's
//! own, otherwise a port name it was seen on.

use std::path::Path;

use boardit_core::board::EspChip;
use boardit_core::store;
use serde::{Deserialize, Serialize};

/// The file format version of `esp-boards.json`.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedEsp {
    /// The MAC in lower case with colons: the board's identity.
    pub id: String,
    pub name: String,
    pub chip: EspChip,
    #[serde(default)]
    pub flash_bytes: u32,
    /// USB serial numbers that name this board alone (the chip's own USB gives its MAC).
    #[serde(default)]
    pub usb_serials: Vec<String>,
    /// Port names it was seen on, newest first.
    #[serde(default)]
    pub ports: Vec<String>,
    /// Network names it answered on (`garden-relay.local`), newest first.
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub added_ms: u64,
}

/// A MAC as BoardIt keeps it: lower case, colons. `None` when it is not one.
pub fn normalize_mac(mac: &str) -> Option<String> {
    let hex: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let other = mac
        .chars()
        .any(|c| !c.is_ascii_hexdigit() && !matches!(c, ':' | '-' | '_' | '.' | ' '));
    if hex.len() != 12 || other {
        return None;
    }
    let lower = hex.to_ascii_lowercase();
    Some(
        (0..6)
            .map(|i| &lower[i * 2..i * 2 + 2])
            .collect::<Vec<_>>()
            .join(":"),
    )
}

/// A serial number that names one board: long enough and not a placeholder some USB
/// stacks put in every device ("123456", "0001", all zeros).
pub fn distinctive_serial(serial: &str) -> bool {
    let s = serial.trim();
    if s.len() < 8 {
        return false;
    }
    let first = s.chars().next().unwrap_or('0');
    !s.chars().all(|c| c == first) && s != "12345678" && s != "123456789"
}

/// Puts `item` first in a newest-first list, without repeats, at most `keep` long.
fn push_front(list: &mut Vec<String>, item: &str, keep: usize) {
    list.retain(|x| x != item);
    list.insert(0, item.to_string());
    list.truncate(keep);
}

/// What became of a board when its chip was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Remembered {
    Added,
    Updated,
}

pub struct SavedBoards {
    pub boards: Vec<SavedEsp>,
}

impl SavedBoards {
    pub fn load(path: &Path) -> store::Result<Self> {
        let boards: Vec<SavedEsp> = store::load_json(path, VERSION, store::no_migration)?;
        Ok(Self { boards })
    }

    pub fn save(&self, path: &Path) -> store::Result<()> {
        store::save_json(path, VERSION, &self.boards)
    }

    /// Saves a board whose chip was just read on `port`, or brings a saved one up to date.
    /// `name` is used for a new board only; a saved board keeps the name the user gave it.
    #[allow(clippy::too_many_arguments)]
    pub fn remember(
        &mut self,
        mac: &str,
        name: &str,
        chip: EspChip,
        flash_bytes: u32,
        port: &str,
        serial: Option<&str>,
        now_ms: u64,
    ) -> Option<Remembered> {
        let id = normalize_mac(mac)?;
        let serial = serial.filter(|s| distinctive_serial(s)).map(str::to_string);
        // A serial number moves to the board it now belongs to.
        if let Some(s) = &serial {
            for b in self.boards.iter_mut().filter(|b| b.id != id) {
                b.usb_serials.retain(|x| x != s);
            }
        }
        // So does a port name: it is not someone else's any more.
        for b in self.boards.iter_mut().filter(|b| b.id != id) {
            b.ports.retain(|x| x != port);
        }
        if let Some(b) = self.boards.iter_mut().find(|b| b.id == id) {
            b.chip = chip;
            if flash_bytes > 0 {
                b.flash_bytes = flash_bytes;
            }
            if let Some(s) = serial
                && !b.usb_serials.contains(&s)
            {
                b.usb_serials.push(s);
            }
            push_front(&mut b.ports, port, 4);
            return Some(Remembered::Updated);
        }
        let name = name.trim();
        self.boards.push(SavedEsp {
            name: if name.is_empty() {
                id.clone()
            } else {
                name.to_string()
            },
            id,
            chip,
            flash_bytes,
            usb_serials: serial.into_iter().collect(),
            ports: vec![port.to_string()],
            hosts: Vec::new(),
            added_ms: now_ms,
        });
        Some(Remembered::Added)
    }

    /// The user says the board on `port` is this one (a port its program opens has no MAC).
    pub fn attach_port(&mut self, id: &str, port: &str) -> bool {
        if !self.boards.iter().any(|b| b.id == id) {
            return false;
        }
        for b in self.boards.iter_mut() {
            if b.id == id {
                push_front(&mut b.ports, port, 4);
            } else {
                b.ports.retain(|x| x != port);
            }
        }
        true
    }

    pub fn add_host(&mut self, id: &str, host: &str) -> bool {
        let host = host.trim().trim_end_matches('.');
        match self.boards.iter_mut().find(|b| b.id == id) {
            Some(b) if !host.is_empty() => {
                push_front(&mut b.hosts, host, 4);
                true
            }
            _ => false,
        }
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim();
        match self.boards.iter_mut().find(|b| b.id == id) {
            Some(b) if !name.is_empty() => {
                b.name = name.to_string();
                true
            }
            _ => false,
        }
    }

    pub fn forget(&mut self, id: &str) -> bool {
        let before = self.boards.len();
        self.boards.retain(|b| b.id != id);
        self.boards.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macs() {
        assert_eq!(
            normalize_mac("AA-BB-CC-00-11-22").as_deref(),
            Some("aa:bb:cc:00:11:22")
        );
        assert_eq!(
            normalize_mac("aabbcc001122").as_deref(),
            Some("aa:bb:cc:00:11:22")
        );
        assert_eq!(normalize_mac("aa:bb:cc"), None);
        assert_eq!(normalize_mac("zz:bb:cc:00:11:22"), None);
    }

    #[test]
    fn serials() {
        assert!(!distinctive_serial("123456"));
        assert!(!distinctive_serial("00000000"));
        assert!(!distinctive_serial("12345678"));
        assert!(distinctive_serial("AA:BB:CC:00:11:22"));
        assert!(distinctive_serial("A50285BI"));
    }

    #[test]
    fn remember_then_update() {
        let mut s = SavedBoards { boards: vec![] };
        let mac = "AA:BB:CC:00:11:22";
        assert_eq!(
            s.remember(
                mac,
                "Теплица",
                EspChip::Esp32S3,
                16 << 20,
                "COM18",
                Some("123456"),
                1
            ),
            Some(Remembered::Added)
        );
        let b = &s.boards[0];
        assert_eq!(b.id, "aa:bb:cc:00:11:22");
        assert_eq!(b.name, "Теплица");
        // A placeholder serial is not kept.
        assert!(b.usb_serials.is_empty());
        assert_eq!(
            s.remember(mac, "Другое", EspChip::Esp32S3, 0, "COM13", Some(mac), 2),
            Some(Remembered::Updated)
        );
        let b = &s.boards[0];
        assert_eq!(b.name, "Теплица");
        assert_eq!(b.flash_bytes, 16 << 20);
        assert_eq!(b.ports, vec!["COM13", "COM18"]);
        assert_eq!(b.usb_serials, vec![mac.to_string()]);
        assert_eq!(
            s.remember("nope", "x", EspChip::Esp32, 0, "COM1", None, 3),
            None
        );
    }

    #[test]
    fn a_port_belongs_to_one_board() {
        let mut s = SavedBoards { boards: vec![] };
        s.remember("aa:bb:cc:00:11:22", "A", EspChip::Esp32, 0, "COM5", None, 1);
        s.remember("aa:bb:cc:00:11:33", "B", EspChip::Esp32, 0, "COM6", None, 1);
        assert!(s.attach_port("aa:bb:cc:00:11:33", "COM5"));
        assert!(s.boards[0].ports.is_empty());
        assert_eq!(s.boards[1].ports, vec!["COM5", "COM6"]);
        assert!(!s.attach_port("missing", "COM5"));
    }

    #[test]
    fn rename_forget_host_and_file() {
        let mut s = SavedBoards { boards: vec![] };
        s.remember(
            "aa:bb:cc:00:11:22",
            "",
            EspChip::Esp32C3,
            0,
            "COM5",
            None,
            1,
        );
        assert_eq!(s.boards[0].name, "aa:bb:cc:00:11:22");
        assert!(!s.rename("aa:bb:cc:00:11:22", "  "));
        assert!(s.rename("aa:bb:cc:00:11:22", "Реле"));
        assert!(s.add_host("aa:bb:cc:00:11:22", "relay.local."));
        assert_eq!(s.boards[0].hosts, vec!["relay.local"]);

        let dir = std::env::temp_dir().join(format!("boardit-esp-saved-{}", std::process::id()));
        let path = dir.join("esp-boards.json");
        s.save(&path).unwrap();
        let back = SavedBoards::load(&path).unwrap();
        assert_eq!(back.boards, s.boards);
        let _ = std::fs::remove_dir_all(&dir);

        assert!(s.forget("aa:bb:cc:00:11:22"));
        assert!(!s.forget("aa:bb:cc:00:11:22"));
        assert!(SavedBoards::load(&path).unwrap().boards.is_empty());
    }
}
