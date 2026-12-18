//! The 40-pin header shared by Raspberry Pi 5, 4, 3, Zero 2 W, 400 and 500, and by the
//! "Raspberry Pi compatible" headers of other boards.
//!
//! On a Pi-compatible board only the supply and ground positions are known for sure:
//! which SoC line sits on each signal pin differs from board to board and from one
//! board revision to the next, so BoardIt does not guess it. The user maps the signal
//! pins to gpiochip lines ([`PinMap`]) and the pins have no named functions.

use std::collections::BTreeMap;

use boardit_core::board::GpioLayout;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PinKind {
    /// 3.3 V supply, about 500 mA for everything together on a Pi 5.
    Power3v3,
    /// 5 V straight from the supply: never connect it to a GPIO.
    Power5v,
    Ground,
    /// A GPIO line by its BCM number.
    Gpio {
        bcm: u8,
    },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeaderPin {
    /// 1..=40, odd numbers on the inner row (towards the SoC on most boards).
    pub physical: u8,
    #[serde(flatten)]
    pub kind: PinKind,
    /// Well-known functions of the line, most common first.
    pub functions: Vec<&'static str>,
}

const LAYOUT: [(u8, Option<u8>, &str); 40] = [
    (1, None, "3v3"),
    (2, None, "5v"),
    (3, Some(2), ""),
    (4, None, "5v"),
    (5, Some(3), ""),
    (6, None, "gnd"),
    (7, Some(4), ""),
    (8, Some(14), ""),
    (9, None, "gnd"),
    (10, Some(15), ""),
    (11, Some(17), ""),
    (12, Some(18), ""),
    (13, Some(27), ""),
    (14, None, "gnd"),
    (15, Some(22), ""),
    (16, Some(23), ""),
    (17, None, "3v3"),
    (18, Some(24), ""),
    (19, Some(10), ""),
    (20, None, "gnd"),
    (21, Some(9), ""),
    (22, Some(25), ""),
    (23, Some(11), ""),
    (24, Some(8), ""),
    (25, None, "gnd"),
    (26, Some(7), ""),
    (27, Some(0), ""),
    (28, Some(1), ""),
    (29, Some(5), ""),
    (30, None, "gnd"),
    (31, Some(6), ""),
    (32, Some(12), ""),
    (33, Some(13), ""),
    (34, None, "gnd"),
    (35, Some(19), ""),
    (36, Some(16), ""),
    (37, Some(26), ""),
    (38, Some(20), ""),
    (39, None, "gnd"),
    (40, Some(21), ""),
];

/// Functions of a BCM line that people actually use.
pub fn functions(bcm: u8) -> Vec<&'static str> {
    match bcm {
        0 => vec!["ID_SD (HAT EEPROM)", "I2C0 SDA"],
        1 => vec!["ID_SC (HAT EEPROM)", "I2C0 SCL"],
        2 => vec!["I2C1 SDA"],
        3 => vec!["I2C1 SCL"],
        4 => vec!["GPCLK0", "1-Wire"],
        5 => vec!["GPCLK1"],
        6 => vec!["GPCLK2"],
        7 => vec!["SPI0 CE1"],
        8 => vec!["SPI0 CE0"],
        9 => vec!["SPI0 MISO"],
        10 => vec!["SPI0 MOSI"],
        11 => vec!["SPI0 SCLK"],
        12 => vec!["PWM0 CH0"],
        13 => vec!["PWM0 CH1"],
        14 => vec!["UART0 TX"],
        15 => vec!["UART0 RX"],
        16 => vec!["SPI1 CE2"],
        17 => vec!["SPI1 CE1"],
        18 => vec!["PCM CLK", "PWM0 CH2", "SPI1 CE0"],
        19 => vec!["PCM FS", "PWM0 CH3", "SPI1 MISO"],
        20 => vec!["PCM DIN", "SPI1 MOSI"],
        21 => vec!["PCM DOUT", "SPI1 SCLK"],
        _ => vec![],
    }
}

/// The header of a board with this GPIO layout (ESP boards have no 40-pin header: empty).
pub fn pins_for(layout: GpioLayout) -> Vec<HeaderPin> {
    match layout {
        GpioLayout::PiRp1 | GpioLayout::PiBcm => pins(),
        GpioLayout::PiCompatible => pins()
            .into_iter()
            .map(|mut p| {
                p.functions.clear();
                p
            })
            .collect(),
        GpioLayout::Esp32 | GpioLayout::Esp32S3 | GpioLayout::Esp32C3 => Vec::new(),
    }
}

/// Which gpiochip line each signal pin of a Pi-compatible header is. Pins are named by
/// the BCM number of the same position on a Raspberry Pi (pin 11 is "17").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinMap {
    /// What the user calls the board or chip, shown in the GPIO view.
    #[serde(default)]
    pub label: String,
    /// Header position (BCM number of the same position on a Pi) → (gpiochip, line).
    #[serde(default)]
    pub lines: BTreeMap<u8, (u32, u32)>,
}

impl PinMap {
    /// Positions that are signal pins, chips and lines in a sane range, each line once.
    pub fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        for (&pos, &(chip, line)) in &self.lines {
            if physical_of(pos).is_none() {
                return Err(format!("{pos} is not a signal pin of the header"));
            }
            if chip > 64 || line > 4096 {
                return Err(format!("gpiochip{chip} line {line} is out of range"));
            }
            if !seen.insert((chip, line)) {
                return Err(format!("gpiochip{chip} line {line} is mapped twice"));
            }
        }
        if self.label.len() > 64 {
            return Err("the label is too long".into());
        }
        Ok(())
    }

    /// The JSON the board helper reads.
    pub fn helper_json(&self) -> String {
        let lines: serde_json::Map<String, serde_json::Value> = self
            .lines
            .iter()
            .map(|(pos, (chip, line))| (pos.to_string(), serde_json::json!([chip, line])))
            .collect();
        serde_json::json!({ "label": self.label, "lines": lines }).to_string()
    }
}

pub fn pins() -> Vec<HeaderPin> {
    LAYOUT
        .iter()
        .map(|&(physical, bcm, power)| {
            let kind = match (bcm, power) {
                (Some(bcm), _) => PinKind::Gpio { bcm },
                (None, "3v3") => PinKind::Power3v3,
                (None, "5v") => PinKind::Power5v,
                _ => PinKind::Ground,
            };
            HeaderPin {
                physical,
                kind,
                functions: bcm.map(functions).unwrap_or_default(),
            }
        })
        .collect()
}

/// Physical pin of a BCM line.
pub fn physical_of(bcm: u8) -> Option<u8> {
    LAYOUT
        .iter()
        .find(|(_, b, _)| *b == Some(bcm))
        .map(|(p, _, _)| *p)
}

/// BCM line on a physical pin.
pub fn bcm_of(physical: u8) -> Option<u8> {
    LAYOUT
        .iter()
        .find(|(p, _, _)| *p == physical)
        .and_then(|(_, b, _)| *b)
}

/// Lines that can do hardware PWM on the header.
pub const HARDWARE_PWM: [u8; 4] = [12, 13, 18, 19];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_complete() {
        let pins = pins();
        assert_eq!(pins.len(), 40);
        let gpios: Vec<u8> = pins
            .iter()
            .filter_map(|p| match p.kind {
                PinKind::Gpio { bcm } => Some(bcm),
                _ => None,
            })
            .collect();
        assert_eq!(gpios.len(), 28);
        let mut sorted = gpios.clone();
        sorted.sort();
        assert_eq!(sorted, (0..28).collect::<Vec<u8>>());
        assert_eq!(pins.iter().filter(|p| p.kind == PinKind::Ground).count(), 8);
        assert_eq!(
            pins.iter().filter(|p| p.kind == PinKind::Power5v).count(),
            2
        );
    }

    #[test]
    fn pi_compatible_header_names_no_functions() {
        let pins = pins_for(GpioLayout::PiCompatible);
        assert_eq!(pins.len(), 40);
        assert!(pins.iter().all(|p| p.functions.is_empty()));
        assert_eq!(pins[0].kind, PinKind::Power3v3);
        assert_eq!(pins[1].kind, PinKind::Power5v);
        assert!(pins_for(GpioLayout::Esp32).is_empty());
        assert_eq!(pins_for(GpioLayout::PiBcm).len(), 40);
    }

    #[test]
    fn pin_map_is_checked() {
        let mut m = PinMap {
            label: "Orange Pi 5".into(),
            lines: BTreeMap::from([(17, (1, 33)), (27, (1, 34))]),
        };
        assert!(m.validate().is_ok());
        assert_eq!(
            m.helper_json(),
            r#"{"label":"Orange Pi 5","lines":{"17":[1,33],"27":[1,34]}}"#
        );
        m.lines.insert(22, (1, 33));
        assert!(m.validate().unwrap_err().contains("twice"));
        m.lines.remove(&22);
        m.lines.insert(40, (0, 1)); // 40 is a physical number, not a signal position
        assert!(m.validate().is_err());
    }

    #[test]
    fn well_known_pins() {
        assert_eq!(physical_of(17), Some(11));
        assert_eq!(physical_of(2), Some(3));
        assert_eq!(bcm_of(40), Some(21));
        assert_eq!(bcm_of(1), None);
        assert_eq!(physical_of(99), None);
        assert!(functions(14).contains(&"UART0 TX"));
    }
}
