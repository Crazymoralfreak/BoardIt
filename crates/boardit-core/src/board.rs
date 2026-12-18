//! What kind of board a host is and what it can do.
//!
//! The model string alone is not enough: features depend on the SoC, the tools installed and the
//! desktop session. [`detect`] turns a [`Probe`] (collected by the telemetry script in one round
//! trip) into a [`BoardProfile`], and the interface shows, greys out or explains features by its
//! [`Capabilities`] instead of waiting for a command to fail.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Raspberry Pi models that differ in what BoardIt can do with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PiModel {
    Pi5,
    Pi500,
    Cm5,
    Pi4,
    Pi400,
    Cm4,
    Pi3,
    Zero2W,
    Other,
}

impl PiModel {
    /// RP1 southbridge (Pi 5 family): different GPIO chip, PMIC, fan header, RTC, PCIe.
    pub fn has_rp1(self) -> bool {
        matches!(self, PiModel::Pi5 | PiModel::Pi500 | PiModel::Cm5)
    }

    /// Power supply the board needs, in volts and amps, for the hint on the power card.
    pub fn supply(self) -> (f32, f32) {
        match self {
            PiModel::Pi5 | PiModel::Pi500 | PiModel::Cm5 => (5.0, 5.0),
            PiModel::Pi4 | PiModel::Pi400 | PiModel::Cm4 => (5.0, 3.0),
            PiModel::Pi3 => (5.0, 2.5),
            PiModel::Zero2W => (5.0, 2.5),
            PiModel::Other => (5.0, 2.5),
        }
    }
}

/// Espressif chips BoardIt knows the pins of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EspChip {
    Esp32,
    Esp32S2,
    Esp32S3,
    Esp32C3,
    Esp32C6,
    Esp32H2,
    Esp8266,
    Other,
}

impl EspChip {
    /// From the chip name `espflash`/`esptool` print ("ESP32-S3", "esp32c3", …).
    pub fn from_name(name: &str) -> EspChip {
        let n: String = name
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        match n.as_str() {
            s if s.starts_with("esp32s2") => EspChip::Esp32S2,
            s if s.starts_with("esp32s3") => EspChip::Esp32S3,
            s if s.starts_with("esp32c3") => EspChip::Esp32C3,
            s if s.starts_with("esp32c6") => EspChip::Esp32C6,
            s if s.starts_with("esp32h2") => EspChip::Esp32H2,
            s if s.starts_with("esp8266") => EspChip::Esp8266,
            s if s.starts_with("esp32") => EspChip::Esp32,
            _ => EspChip::Other,
        }
    }

    /// From MicroPython's `os.uname().machine`: "Generic ESP32S3 module with ESP32S3".
    pub fn from_machine(machine: &str) -> EspChip {
        let chip = machine.rsplit(" with ").next().unwrap_or(machine);
        match EspChip::from_name(chip.trim()) {
            EspChip::Other => machine
                .split_whitespace()
                .map(EspChip::from_name)
                .find(|c| *c != EspChip::Other)
                .unwrap_or(EspChip::Other),
            c => c,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EspChip::Esp32 => "ESP32",
            EspChip::Esp32S2 => "ESP32-S2",
            EspChip::Esp32S3 => "ESP32-S3",
            EspChip::Esp32C3 => "ESP32-C3",
            EspChip::Esp32C6 => "ESP32-C6",
            EspChip::Esp32H2 => "ESP32-H2",
            EspChip::Esp8266 => "ESP8266",
            EspChip::Other => "ESP",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum BoardFamily {
    RaspberryPi {
        model: PiModel,
    },
    Jetson {
        model: String,
    },
    /// Another single-board computer with a device tree (Orange Pi, Radxa, Banana Pi, …).
    Sbc {
        vendor: String,
        model: String,
    },
    Esp {
        chip: EspChip,
    },
    /// Any Linux machine without a known board: VPS, mini PC, server.
    Linux,
}

/// Which pin map the GPIO view uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GpioLayout {
    /// Pi 5 / 500 / CM5: RP1 chip, BCM numbering on the 40-pin header.
    PiRp1,
    /// Pi 4 / 400 / CM4 / 3 / Zero 2 W: BCM2711/2837 chip, same numbering.
    PiBcm,
    /// A 40-pin header with Raspberry Pi compatible power pins whose signal pins the user maps
    /// to gpiochip lines (Jetson, Orange Pi, Radxa, …): BoardIt does not guess pinouts.
    PiCompatible,
    Esp32,
    Esp32S3,
    Esp32C3,
}

/// What BoardIt can do with a board. Every flag is a fact about this board, not a model guess:
/// a Pi 5 without `rpicam-apps` installed has `rpicam: false`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub ssh: bool,
    pub gpio: Option<GpioLayout>,
    pub raspi_config: bool,
    pub vcgencmd: bool,
    /// Pi 5 power management chip: watts per rail.
    pub pmic_power: bool,
    pub rtc: bool,
    pub pi5_fan: bool,
    pub rpi_eeprom: bool,
    pub pcie: bool,
    pub rpicam: bool,
    pub hat_eeprom: bool,
    pub labwc: bool,
    pub wayland: bool,
    pub x11: bool,
    pub tegrastats: bool,
    pub nvpmodel: bool,
    pub docker: bool,
    pub micropython: bool,
    pub serial: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardProfile {
    pub family: BoardFamily,
    /// Short name for lists: "Raspberry Pi 4", "Jetson Orin Nano", "ESP32-S3", "Linux".
    pub label: String,
    pub capabilities: Capabilities,
}

impl BoardProfile {
    pub fn is_pi(&self) -> bool {
        matches!(self.family, BoardFamily::RaspberryPi { .. })
    }

    pub fn pi_model(&self) -> Option<PiModel> {
        match self.family {
            BoardFamily::RaspberryPi { model } => Some(model),
            _ => None,
        }
    }

    /// Profile of an ESP on a serial port (no SSH).
    pub fn esp(chip: EspChip, micropython: bool) -> BoardProfile {
        let gpio = match chip {
            EspChip::Esp32 => Some(GpioLayout::Esp32),
            EspChip::Esp32S3 => Some(GpioLayout::Esp32S3),
            EspChip::Esp32C3 => Some(GpioLayout::Esp32C3),
            _ => None,
        };
        BoardProfile {
            family: BoardFamily::Esp { chip },
            label: chip.label().to_owned(),
            capabilities: Capabilities {
                gpio: if micropython { gpio } else { None },
                micropython,
                serial: true,
                ..Default::default()
            },
        }
    }
}

/// Raw facts about a host, collected by the telemetry script (`@compatible`, `@cmds`, …).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    /// `/proc/device-tree/model`.
    pub model: Option<String>,
    /// `/proc/device-tree/compatible`, most specific first.
    pub compatible: Vec<String>,
    /// Commands found on the host (`command -v`).
    pub commands: BTreeSet<String>,
    /// Running desktop processes: labwc, wayfire, Xorg, gnome-shell, …
    pub session: BTreeSet<String>,
    /// Hardware found in sysfs: rtc, pi5_fan, hat, pcie, pmic.
    pub features: BTreeSet<String>,
}

impl Probe {
    fn has_cmd(&self, c: &str) -> bool {
        self.commands.contains(c)
    }

    fn compat_starts(&self, prefix: &str) -> Option<&str> {
        self.compatible
            .iter()
            .find(|c| c.starts_with(prefix))
            .map(String::as_str)
    }
}

fn pi_model(p: &Probe) -> Option<PiModel> {
    let model = p.model.as_deref().unwrap_or("");
    let compat = p.compat_starts("raspberrypi,");
    if compat.is_none() && !model.starts_with("Raspberry Pi") {
        return None;
    }
    let c = compat.unwrap_or("");
    let m = model.to_ascii_lowercase();
    let pick = if c.contains("5-compute-module") || m.contains("compute module 5") {
        PiModel::Cm5
    } else if c.contains("4-compute-module") || m.contains("compute module 4") {
        PiModel::Cm4
    } else if c.contains("500") || m.contains("pi 500") {
        PiModel::Pi500
    } else if c.contains("400") || m.contains("pi 400") {
        PiModel::Pi400
    } else if c.contains("5-model") || m.contains("pi 5") {
        PiModel::Pi5
    } else if c.contains("4-model") || m.contains("pi 4") {
        PiModel::Pi4
    } else if c.contains("zero-2") || m.contains("zero 2") {
        PiModel::Zero2W
    } else if c.contains("3-model") || m.contains("pi 3") {
        PiModel::Pi3
    } else {
        PiModel::Other
    };
    Some(pick)
}

fn pi_label(m: PiModel) -> &'static str {
    match m {
        PiModel::Pi5 => "Raspberry Pi 5",
        PiModel::Pi500 => "Raspberry Pi 500",
        PiModel::Cm5 => "Raspberry Pi CM5",
        PiModel::Pi4 => "Raspberry Pi 4",
        PiModel::Pi400 => "Raspberry Pi 400",
        PiModel::Cm4 => "Raspberry Pi CM4",
        PiModel::Pi3 => "Raspberry Pi 3",
        PiModel::Zero2W => "Raspberry Pi Zero 2 W",
        PiModel::Other => "Raspberry Pi",
    }
}

/// Model string without the revision: "Orange Pi 5 Rev 1.2" → "Orange Pi 5".
fn tidy_model(model: &str) -> String {
    let m = model.trim();
    let m = m.split(" Rev ").next().unwrap_or(m);
    m.trim().to_owned()
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Classify a host and list what it can do.
pub fn detect(p: &Probe) -> BoardProfile {
    let x11 = p.session.iter().any(|s| s == "Xorg" || s == "X");
    let labwc = p.session.contains("labwc");
    let wayland = labwc
        || p.session.iter().any(|s| {
            matches!(
                s.as_str(),
                "wayfire" | "sway" | "weston" | "gnome-shell-wayland"
            )
        });
    let mut caps = Capabilities {
        ssh: true,
        labwc,
        wayland,
        x11,
        docker: p.has_cmd("docker"),
        rtc: p.features.contains("rtc"),
        pcie: p.features.contains("pcie"),
        ..Default::default()
    };

    if let Some(model) = pi_model(p) {
        caps.gpio = Some(if model.has_rp1() {
            GpioLayout::PiRp1
        } else {
            GpioLayout::PiBcm
        });
        caps.raspi_config = p.has_cmd("raspi-config");
        caps.vcgencmd = p.has_cmd("vcgencmd");
        caps.pmic_power = model.has_rp1() && caps.vcgencmd;
        caps.pi5_fan = model.has_rp1() && p.features.contains("pi5_fan");
        caps.rpi_eeprom = p.has_cmd("rpi-eeprom-update")
            && matches!(
                model,
                PiModel::Pi4
                    | PiModel::Pi400
                    | PiModel::Cm4
                    | PiModel::Pi5
                    | PiModel::Pi500
                    | PiModel::Cm5
            );
        caps.rpicam = p.has_cmd("rpicam-hello");
        caps.hat_eeprom = p.features.contains("hat");
        // Only the Pi 5 family has a PCIe connector users plug things into (NVMe, Hailo).
        caps.pcie = caps.pcie && model.has_rp1();
        return BoardProfile {
            family: BoardFamily::RaspberryPi { model },
            label: pi_label(model).to_owned(),
            capabilities: caps,
        };
    }

    let model = p.model.as_deref().map(tidy_model).unwrap_or_default();
    if p.compat_starts("nvidia,").is_some() || model.contains("Jetson") {
        caps.gpio = Some(GpioLayout::PiCompatible);
        caps.tegrastats = p.has_cmd("tegrastats");
        caps.nvpmodel = p.has_cmd("nvpmodel");
        let label = if model.is_empty() {
            "NVIDIA Jetson".to_owned()
        } else {
            model
                .replace("NVIDIA ", "")
                .replace(" Developer Kit", "")
                .trim()
                .to_owned()
        };
        let label = if label.starts_with("Jetson") {
            label
        } else {
            format!("Jetson {label}")
        };
        return BoardProfile {
            family: BoardFamily::Jetson {
                model: label.clone(),
            },
            label,
            capabilities: caps,
        };
    }

    if !p.compatible.is_empty() || !model.is_empty() {
        let vendor = p
            .compatible
            .first()
            .and_then(|c| c.split(',').next())
            .map(|v| match v {
                "xunlong" => "Orange Pi".to_owned(),
                "radxa" => "Radxa".to_owned(),
                "sinovoip" | "bananapi" => "Banana Pi".to_owned(),
                "libretech" => "Libre Computer".to_owned(),
                "friendlyarm" => "FriendlyElec".to_owned(),
                "hardkernel" => "Hardkernel".to_owned(),
                "pine64" => "Pine64".to_owned(),
                "beagle" | "ti" => "BeagleBoard".to_owned(),
                other => title_case(other),
            })
            .unwrap_or_default();
        caps.gpio = Some(GpioLayout::PiCompatible);
        let label = if model.is_empty() {
            vendor.clone()
        } else {
            model.clone()
        };
        return BoardProfile {
            family: BoardFamily::Sbc {
                vendor,
                model: model.clone(),
            },
            label,
            capabilities: caps,
        };
    }

    BoardProfile {
        family: BoardFamily::Linux,
        label: "Linux".to_owned(),
        capabilities: caps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(model: &str, compatible: &[&str], cmds: &[&str], features: &[&str]) -> Probe {
        Probe {
            model: (!model.is_empty()).then(|| model.to_owned()),
            compatible: compatible.iter().map(|s| s.to_string()).collect(),
            commands: cmds.iter().map(|s| s.to_string()).collect(),
            session: BTreeSet::new(),
            features: features.iter().map(|s| s.to_string()).collect(),
        }
    }

    const PI_CMDS: &[&str] = &[
        "vcgencmd",
        "raspi-config",
        "rpi-eeprom-update",
        "rpicam-hello",
    ];

    #[test]
    fn pi5_has_everything() {
        let b = detect(&probe(
            "Raspberry Pi 5 Model B Rev 1.1",
            &["raspberrypi,5-model-b", "brcm,bcm2712"],
            PI_CMDS,
            &["rtc", "pi5_fan", "pcie"],
        ));
        assert_eq!(
            b.family,
            BoardFamily::RaspberryPi {
                model: PiModel::Pi5
            }
        );
        assert_eq!(b.label, "Raspberry Pi 5");
        let c = b.capabilities;
        assert_eq!(c.gpio, Some(GpioLayout::PiRp1));
        assert!(c.pmic_power && c.pi5_fan && c.rtc && c.pcie && c.rpi_eeprom && c.rpicam);
    }

    #[test]
    fn pi4_has_no_pi5_parts() {
        let b = detect(&probe(
            "Raspberry Pi 4 Model B Rev 1.5",
            &["raspberrypi,4-model-b", "brcm,bcm2711"],
            PI_CMDS,
            &["pcie"],
        ));
        assert_eq!(b.pi_model(), Some(PiModel::Pi4));
        let c = b.capabilities;
        assert_eq!(c.gpio, Some(GpioLayout::PiBcm));
        assert!(!c.pmic_power && !c.pi5_fan && !c.rtc && !c.pcie);
        assert!(c.rpi_eeprom);
    }

    #[test]
    fn older_pis() {
        let cases = [
            (
                "Raspberry Pi 3 Model B Plus Rev 1.3",
                "raspberrypi,3-model-b-plus",
                PiModel::Pi3,
            ),
            (
                "Raspberry Pi Zero 2 W Rev 1.0",
                "raspberrypi,model-zero-2-w",
                PiModel::Zero2W,
            ),
            (
                "Raspberry Pi 400 Rev 1.1",
                "raspberrypi,400",
                PiModel::Pi400,
            ),
            (
                "Raspberry Pi Compute Module 4 Rev 1.1",
                "raspberrypi,4-compute-module",
                PiModel::Cm4,
            ),
            (
                "Raspberry Pi Compute Module 5 Rev 1.0",
                "raspberrypi,5-compute-module",
                PiModel::Cm5,
            ),
            (
                "Raspberry Pi 500 Rev 1.0",
                "raspberrypi,500",
                PiModel::Pi500,
            ),
        ];
        for (model, compat, want) in cases {
            let b = detect(&probe(model, &[compat], PI_CMDS, &[]));
            assert_eq!(b.pi_model(), Some(want), "{model}");
        }
        let zero = detect(&probe(
            "Raspberry Pi Zero 2 W Rev 1.0",
            &["raspberrypi,model-zero-2-w"],
            PI_CMDS,
            &[],
        ));
        assert!(!zero.capabilities.rpi_eeprom);
    }

    #[test]
    fn jetson_orin_nano() {
        let b = detect(&probe(
            "NVIDIA Jetson Orin Nano Developer Kit",
            &[
                "nvidia,p3768-0000+p3767-0005",
                "nvidia,p3767-0005",
                "nvidia,tegra234",
            ],
            &["tegrastats", "nvpmodel", "docker"],
            &[],
        ));
        assert_eq!(b.label, "Jetson Orin Nano");
        assert!(matches!(b.family, BoardFamily::Jetson { .. }));
        let c = b.capabilities;
        assert!(c.tegrastats && c.nvpmodel && c.docker);
        assert_eq!(c.gpio, Some(GpioLayout::PiCompatible));
        assert!(!c.raspi_config && !c.vcgencmd);
    }

    #[test]
    fn other_sbcs() {
        let b = detect(&probe(
            "Orange Pi 5",
            &["xunlong,orangepi-5", "rockchip,rk3588s"],
            &[],
            &[],
        ));
        assert_eq!(
            b.family,
            BoardFamily::Sbc {
                vendor: "Orange Pi".into(),
                model: "Orange Pi 5".into()
            }
        );
        let b = detect(&probe(
            "Radxa ROCK 5B",
            &["radxa,rock-5b", "rockchip,rk3588"],
            &[],
            &[],
        ));
        assert_eq!(b.label, "Radxa ROCK 5B");
        assert_eq!(b.capabilities.gpio, Some(GpioLayout::PiCompatible));
    }

    #[test]
    fn plain_linux() {
        let mut p = probe("", &[], &["docker"], &[]);
        p.session.insert("Xorg".into());
        let b = detect(&p);
        assert_eq!(b.family, BoardFamily::Linux);
        assert!(b.capabilities.x11 && b.capabilities.docker);
        assert_eq!(b.capabilities.gpio, None);
    }

    #[test]
    fn esp_chips() {
        assert_eq!(EspChip::from_name("ESP32-S3"), EspChip::Esp32S3);
        assert_eq!(EspChip::from_name("esp32c3"), EspChip::Esp32C3);
        assert_eq!(EspChip::from_name("ESP32-D0WD-V3"), EspChip::Esp32);
        assert_eq!(
            EspChip::from_machine("Generic ESP32S3 module with ESP32S3"),
            EspChip::Esp32S3
        );
        assert_eq!(EspChip::from_machine("ESP32C3 module"), EspChip::Esp32C3);
        assert_eq!(EspChip::from_machine("pyboard"), EspChip::Other);
        let b = BoardProfile::esp(EspChip::Esp32S3, true);
        assert_eq!(b.capabilities.gpio, Some(GpioLayout::Esp32S3));
        assert!(!b.capabilities.ssh);
    }
}
