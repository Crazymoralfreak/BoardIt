//! GPIO of ESP boards: which pins exist on the chip and which must never be driven.
//! From the ESP32, ESP32-S3 and ESP32-C3 datasheets (strapping pins, SPI flash and PSRAM
//! pins, input-only pins, native USB and UART0).

use boardit_core::board::EspChip;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// A free GPIO.
    Free,
    /// Read at reset to pick the boot mode: driving it at boot can stop the board booting.
    Strapping,
    /// Wired to the SPI flash or PSRAM inside the module: touching it crashes the chip.
    Flash,
    /// Can only be an input (ESP32 34–39).
    InputOnly,
    /// The chip's own USB (D− / D+): driving it drops the USB connection.
    Usb,
    /// UART0 TX / RX, the serial console and the REPL on USB-serial boards.
    Console,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EspPin {
    pub gpio: u8,
    pub role: Role,
    /// What the pin also does, for the tooltip: "ADC1_CH0", "TOUCH0"…
    pub note: &'static str,
}

impl EspPin {
    /// May become an output (after the usual confirmation)?
    pub fn can_drive(&self) -> bool {
        matches!(self.role, Role::Free | Role::Strapping | Role::Console)
    }
    /// May be read at all?
    pub fn can_read(&self) -> bool {
        self.role != Role::Flash
    }
}

fn pin(gpio: u8, role: Role) -> EspPin {
    EspPin {
        gpio,
        role,
        note: "",
    }
}

/// The GPIO of a chip; empty for chips BoardIt has no table for.
pub fn pins(chip: EspChip) -> Vec<EspPin> {
    match chip {
        EspChip::Esp32 => (0u8..=39)
            .filter(|g| !matches!(g, 20 | 24 | 28..=31))
            .map(|g| {
                pin(
                    g,
                    match g {
                        6..=11 => Role::Flash,
                        0 | 2 | 5 | 12 | 15 => Role::Strapping,
                        34..=39 => Role::InputOnly,
                        1 | 3 => Role::Console,
                        _ => Role::Free,
                    },
                )
            })
            .collect(),
        EspChip::Esp32S3 => (0u8..=48)
            .filter(|g| !matches!(g, 22..=25))
            .map(|g| {
                pin(
                    g,
                    match g {
                        26..=32 => Role::Flash,
                        // Octal PSRAM on the -R8 modules.
                        33..=37 => Role::Flash,
                        0 | 3 | 45 | 46 => Role::Strapping,
                        19 | 20 => Role::Usb,
                        43 | 44 => Role::Console,
                        _ => Role::Free,
                    },
                )
            })
            .collect(),
        EspChip::Esp32C3 => (0u8..=21)
            .map(|g| {
                pin(
                    g,
                    match g {
                        12..=17 => Role::Flash,
                        2 | 8 | 9 => Role::Strapping,
                        18 | 19 => Role::Usb,
                        20 | 21 => Role::Console,
                        _ => Role::Free,
                    },
                )
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn find(chip: EspChip, gpio: u8) -> Option<EspPin> {
    pins(chip).into_iter().find(|p| p.gpio == gpio)
}

/// MicroPython code reading the levels of `gpios`, printed as `gpio=level` lines.
pub fn read_code(gpios: &[u8]) -> String {
    let list = gpios
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("from machine import Pin\nfor g in ({list},):\n print('%d=%d' % (g, Pin(g).value()))\n")
}

/// MicroPython code making `gpio` an output at `level`; refuses pins that must not be driven.
pub fn write_code(chip: EspChip, gpio: u8, level: bool) -> Result<String, &'static str> {
    let p = find(chip, gpio).ok_or("no_pin")?;
    if !p.can_drive() {
        return Err(match p.role {
            Role::Flash => "flash_pin",
            Role::InputOnly => "input_only",
            Role::Usb => "usb_pin",
            _ => "locked",
        });
    }
    Ok(format!(
        "from machine import Pin\nPin({gpio}, Pin.OUT, value={})\n",
        u8::from(level)
    ))
}

/// MicroPython code putting `gpio` back to an input without pulls.
pub fn release_code(gpio: u8) -> String {
    format!("from machine import Pin\nPin({gpio}, Pin.IN)\n")
}

pub fn parse_levels(stdout: &str) -> Vec<(u8, u8)> {
    stdout
        .lines()
        .filter_map(|l| {
            let (g, v) = l.trim().split_once('=')?;
            Some((g.parse().ok()?, v.parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esp32_table() {
        let p = pins(EspChip::Esp32);
        assert_eq!(p.len(), 34);
        assert_eq!(find(EspChip::Esp32, 6).unwrap().role, Role::Flash);
        assert_eq!(find(EspChip::Esp32, 12).unwrap().role, Role::Strapping);
        assert_eq!(find(EspChip::Esp32, 36).unwrap().role, Role::InputOnly);
        assert!(find(EspChip::Esp32, 20).is_none());
        assert!(find(EspChip::Esp32, 4).unwrap().can_drive());
    }

    #[test]
    fn s3_and_c3_tables() {
        assert_eq!(find(EspChip::Esp32S3, 19).unwrap().role, Role::Usb);
        assert_eq!(find(EspChip::Esp32S3, 46).unwrap().role, Role::Strapping);
        assert!(find(EspChip::Esp32S3, 23).is_none());
        assert_eq!(find(EspChip::Esp32C3, 14).unwrap().role, Role::Flash);
        assert_eq!(pins(EspChip::Esp32C3).len(), 22);
        assert!(pins(EspChip::Esp8266).is_empty());
    }

    #[test]
    fn driving_is_checked() {
        assert!(
            write_code(EspChip::Esp32, 2, true)
                .unwrap()
                .contains("Pin(2, Pin.OUT, value=1)")
        );
        assert_eq!(write_code(EspChip::Esp32, 7, true), Err("flash_pin"));
        assert_eq!(write_code(EspChip::Esp32, 35, true), Err("input_only"));
        assert_eq!(write_code(EspChip::Esp32S3, 20, false), Err("usb_pin"));
        assert_eq!(write_code(EspChip::Esp32, 99, false), Err("no_pin"));
        assert_eq!(parse_levels("2=1\r\n4=0\r\njunk\r\n"), vec![(2, 1), (4, 0)]);
        assert!(read_code(&[2, 4]).contains("for g in (2,4,):"));
    }
}
