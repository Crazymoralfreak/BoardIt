//! The parts library. Boards and microcontrollers are generated from BoardIt's own pin
//! tables (the Raspberry Pi header, the ESP chips); components and services come from
//! `parts/parts.json`; the user's own parts are JSON files of the same shape in a folder.

use std::collections::BTreeMap;
use std::path::Path;

use boardit_core::board::EspChip;
use boardit_gpio::header::{self, PinKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Board,
    Mcu,
    Input,
    Output,
    Sensor,
    Display,
    Power,
    Service,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PinType {
    Power,
    Ground,
    Io,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PinDef {
    pub id: String,
    pub label: String,
    pub kind: PinType,
    /// Power: the voltage it gives or needs. Signal: the logic level it drives or stands.
    #[serde(default)]
    pub v: f64,
    /// A power pin that supplies others.
    #[serde(default)]
    pub source: bool,
    /// Supply range a consumer's power pin accepts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_max: Option<f64>,
    /// A component output (a sensor's OUT): it drives the wire.
    #[serde(default)]
    pub output: bool,
    /// Pulled up to `v` on the module (I2C backpacks).
    #[serde(default)]
    pub pullup: bool,
    /// "SDA", "SCL", "TXD", "PWM0"…
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub funcs: Vec<String>,
    /// Side of the part on the canvas: "l" or "r".
    #[serde(default = "left")]
    pub side: String,
    /// ESP pin role: "flash", "strapping", "inputOnly", "usb", "console".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

fn left() -> String {
    "l".into()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Controller {
    /// Language of the generated program: "python", "micropython", "arduino", "none".
    pub lang: String,
    pub io_v: f64,
    /// Safe current of one pin, mA (0: unknown, not checked).
    #[serde(default)]
    pub pin_max_ma: f64,
    /// Safe current of all pins together, mA.
    #[serde(default)]
    pub total_max_ma: f64,
    /// What its 3.3 V pins can give, mA.
    #[serde(default)]
    pub rail_ma: f64,
    #[serde(default)]
    pub esp_chip: Option<EspChip>,
    /// I2C works on any pin (ESP); otherwise only on pins with SDA/SCL.
    #[serde(default)]
    pub any_pin_i2c: bool,
    /// Has Wi-Fi or Ethernet for MQTT.
    #[serde(default)]
    pub network: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub v: f64,
    pub max_ma: f64,
    #[serde(default)]
    pub capacity_mah: Option<f64>,
    #[serde(default)]
    pub cell_v: Option<f64>,
    #[serde(default)]
    pub efficiency: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Quantity {
    pub id: String,
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartDef {
    pub id: String,
    pub name: String,
    pub name_ru: String,
    pub category: Category,
    /// How the emulator treats it: "led", "button", "relay", "sensor", "source", "broker"…
    #[serde(default)]
    pub sim: String,
    pub pins: Vec<PinDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<Controller>,
    /// I2C addresses it may answer on, the first being the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub i2c: Vec<u8>,
    /// What it draws from its supply, mA (an estimate for boards).
    #[serde(default)]
    pub supply_ma: f64,
    /// What it draws from the GPIO that drives it, mA.
    #[serde(default)]
    pub gpio_load_ma: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quantities: Vec<Quantity>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bom_note: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bom_note_ru: String,
    /// From the user's parts folder.
    #[serde(default)]
    pub custom: bool,
}

impl PartDef {
    pub fn pin(&self, id: &str) -> Option<&PinDef> {
        self.pins.iter().find(|p| p.id == id)
    }
    pub fn is_controller(&self) -> bool {
        self.controller.is_some()
    }
}

fn pin(
    id: impl Into<String>,
    label: impl Into<String>,
    kind: PinType,
    v: f64,
    side: &str,
) -> PinDef {
    PinDef {
        id: id.into(),
        label: label.into(),
        kind,
        v,
        source: false,
        v_min: None,
        v_max: None,
        output: false,
        pullup: false,
        funcs: Vec::new(),
        side: side.into(),
        role: None,
    }
}

fn src(mut p: PinDef) -> PinDef {
    p.source = true;
    p
}

/// The 40-pin header of a Raspberry Pi (or a Pi-compatible board without known functions).
fn pi_header(functions: bool) -> Vec<PinDef> {
    header::pins()
        .into_iter()
        .map(|h| {
            let side = if h.physical % 2 == 1 { "l" } else { "r" };
            match h.kind {
                PinKind::Power3v3 => src(pin(
                    format!("3V3-{}", h.physical),
                    format!("3V3 ({})", h.physical),
                    PinType::Power,
                    3.3,
                    side,
                )),
                PinKind::Power5v => src(pin(
                    format!("5V-{}", h.physical),
                    format!("5V ({})", h.physical),
                    PinType::Power,
                    5.0,
                    side,
                )),
                PinKind::Ground => pin(
                    format!("GND-{}", h.physical),
                    format!("GND ({})", h.physical),
                    PinType::Ground,
                    0.0,
                    side,
                ),
                PinKind::Gpio { bcm } => {
                    if functions {
                        let mut p = pin(
                            format!("GPIO{bcm}"),
                            format!("GPIO{bcm} ({})", h.physical),
                            PinType::Io,
                            3.3,
                            side,
                        );
                        p.funcs = h.functions.iter().map(|f| f.to_string()).collect();
                        // The canvas checks I2C by the plain names.
                        if bcm == 2 {
                            p.funcs.push("SDA".into());
                        }
                        if bcm == 3 {
                            p.funcs.push("SCL".into());
                        }
                        p
                    } else {
                        let mut p = pin(
                            format!("PIN{}", h.physical),
                            format!("pin {}", h.physical),
                            PinType::Io,
                            3.3,
                            side,
                        );
                        // On the Jetson developer kits pins 3 and 5 are an I2C bus, as on a Pi.
                        if h.physical == 3 {
                            p.funcs.push("SDA".into());
                        }
                        if h.physical == 5 {
                            p.funcs.push("SCL".into());
                        }
                        p
                    }
                }
            }
        })
        .collect()
}

fn board(
    id: &str,
    name: &str,
    supply_ma: f64,
    pins: Vec<PinDef>,
    controller: Controller,
    category: Category,
) -> PartDef {
    PartDef {
        id: id.into(),
        name: name.into(),
        name_ru: name.into(),
        category,
        sim: "controller".into(),
        pins,
        controller: Some(controller),
        i2c: Vec::new(),
        supply_ma,
        gpio_load_ma: 0.0,
        source: None,
        quantities: Vec::new(),
        props: BTreeMap::new(),
        bom_note: String::new(),
        bom_note_ru: String::new(),
        custom: false,
    }
}

fn split_sides(mut pins: Vec<PinDef>) -> Vec<PinDef> {
    let half = pins.len().div_ceil(2);
    for (i, p) in pins.iter_mut().enumerate() {
        p.side = if i < half { "l" } else { "r" }.into();
    }
    pins
}

fn esp_board(id: &str, name: &str, chip: EspChip, sda: u8, scl: u8, supply_ma: f64) -> PartDef {
    let mut pins = vec![
        src(pin("3V3", "3V3", PinType::Power, 3.3, "l")),
        src(pin("5V", "5V", PinType::Power, 5.0, "l")),
        pin("GND", "GND", PinType::Ground, 0.0, "l"),
    ];
    for p in boardit_esp::pins::pins(chip) {
        let mut d = pin(
            format!("GPIO{}", p.gpio),
            format!("GPIO{}", p.gpio),
            PinType::Io,
            3.3,
            "l",
        );
        let role = serde_json::to_value(p.role)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned));
        d.role = role.filter(|r| r != "free");
        if p.gpio == sda {
            d.funcs.push("SDA".into());
        }
        if p.gpio == scl {
            d.funcs.push("SCL".into());
        }
        pins.push(d);
    }
    board(
        id,
        name,
        supply_ma,
        split_sides(pins),
        Controller {
            lang: "micropython".into(),
            io_v: 3.3,
            pin_max_ma: 20.0,
            total_max_ma: 0.0,
            rail_ma: 500.0,
            esp_chip: Some(chip),
            any_pin_i2c: true,
            network: true,
        },
        Category::Mcu,
    )
}

fn pico() -> PartDef {
    let mut pins = vec![
        src(pin("3V3", "3V3(OUT)", PinType::Power, 3.3, "l")),
        src(pin("VBUS", "VBUS", PinType::Power, 5.0, "l")),
        pin("VSYS", "VSYS", PinType::Power, 5.0, "l"),
        pin("GND", "GND", PinType::Ground, 0.0, "l"),
    ];
    let sda = [0u8, 4, 8, 12, 16, 20, 2, 6, 10, 14, 18, 26];
    for g in (0u8..=22).chain(26..=28) {
        let mut d = pin(format!("GP{g}"), format!("GP{g}"), PinType::Io, 3.3, "l");
        if sda.contains(&g) {
            d.funcs.push("SDA".into());
        }
        if g > 0 && sda.contains(&(g - 1)) {
            d.funcs.push("SCL".into());
        }
        pins.push(d);
    }
    board(
        "pico",
        "Raspberry Pi Pico",
        40.0,
        split_sides(pins),
        Controller {
            lang: "micropython".into(),
            io_v: 3.3,
            pin_max_ma: 12.0,
            total_max_ma: 50.0,
            rail_ma: 300.0,
            esp_chip: None,
            any_pin_i2c: false,
            network: false,
        },
        Category::Mcu,
    )
}

fn uno() -> PartDef {
    let mut pins = vec![
        src(pin("5V", "5V", PinType::Power, 5.0, "l")),
        src(pin("3V3", "3.3V", PinType::Power, 3.3, "l")),
        pin("GND", "GND", PinType::Ground, 0.0, "l"),
    ];
    for d in 0..=13u8 {
        pins.push(pin(format!("D{d}"), format!("D{d}"), PinType::Io, 5.0, "l"));
    }
    for a in 0..=5u8 {
        let mut p = pin(format!("A{a}"), format!("A{a}"), PinType::Io, 5.0, "l");
        if a == 4 {
            p.funcs.push("SDA".into());
        }
        if a == 5 {
            p.funcs.push("SCL".into());
        }
        pins.push(p);
    }
    board(
        "arduino-uno",
        "Arduino Uno",
        50.0,
        split_sides(pins),
        Controller {
            lang: "arduino".into(),
            io_v: 5.0,
            pin_max_ma: 20.0,
            total_max_ma: 200.0,
            rail_ma: 50.0,
            esp_chip: None,
            any_pin_i2c: false,
            network: false,
        },
        Category::Mcu,
    )
}

fn pi(id: &str, name: &str, supply_ma: f64) -> PartDef {
    board(
        id,
        name,
        supply_ma,
        pi_header(true),
        Controller {
            lang: "python".into(),
            io_v: 3.3,
            pin_max_ma: 16.0,
            total_max_ma: 50.0,
            rail_ma: 500.0,
            esp_chip: None,
            any_pin_i2c: false,
            network: true,
        },
        Category::Board,
    )
}

/// Everything built in: boards, microcontrollers, components and services.
pub fn builtin() -> Vec<PartDef> {
    let mut v = vec![
        pi("rpi5", "Raspberry Pi 5", 1500.0),
        pi("rpi4", "Raspberry Pi 4", 1000.0),
        pi("rpi3", "Raspberry Pi 3", 700.0),
        pi("rpizero2w", "Raspberry Pi Zero 2 W", 300.0),
        board(
            "jetson-orin-nano",
            "NVIDIA Jetson Orin Nano",
            0.0,
            pi_header(false),
            Controller {
                lang: "none".into(),
                io_v: 3.3,
                pin_max_ma: 0.0,
                total_max_ma: 0.0,
                rail_ma: 0.0,
                esp_chip: None,
                any_pin_i2c: false,
                network: true,
            },
            Category::Board,
        ),
        esp_board(
            "esp32-devkitc",
            "ESP32 DevKitC",
            EspChip::Esp32,
            21,
            22,
            250.0,
        ),
        esp_board(
            "esp32s3-devkitc",
            "ESP32-S3 DevKitC",
            EspChip::Esp32S3,
            8,
            9,
            250.0,
        ),
        esp_board(
            "esp32c3-devkitm",
            "ESP32-C3 DevKitM",
            EspChip::Esp32C3,
            8,
            9,
            150.0,
        ),
        pico(),
        uno(),
    ];
    let parts: Vec<PartDef> =
        serde_json::from_str(include_str!("../parts/parts.json")).expect("parts.json");
    v.extend(parts);
    v
}

/// The built-in parts and the user's own (`*.json` in `dir`, one part or a list each).
/// Broken files are skipped and named in the second list.
pub fn library(dir: Option<&Path>) -> (Vec<PartDef>, Vec<String>) {
    let mut lib = builtin();
    let mut bad = Vec::new();
    let Some(dir) = dir else { return (lib, bad) };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (lib, bad);
    };
    let mut files: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let parsed: Result<Vec<PartDef>, _> = serde_json::from_str::<Vec<PartDef>>(&text)
            .or_else(|_| serde_json::from_str::<PartDef>(&text).map(|p| vec![p]));
        match parsed {
            Ok(ps) => {
                for mut p in ps {
                    p.custom = true;
                    lib.retain(|x| x.id != p.id);
                    lib.push(p);
                }
            }
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    (lib, bad)
}

pub fn find<'a>(lib: &'a [PartDef], id: &str) -> Option<&'a PartDef> {
    lib.iter().find(|p| p.id == id)
}

/// Parts that answer on `addr` (to offer them after an I2C scan of a live board).
pub fn by_i2c(lib: &[PartDef], addr: u8) -> Vec<&PartDef> {
    lib.iter().filter(|p| p.i2c.contains(&addr)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_is_sane() {
        let lib = builtin();
        let mut ids: Vec<&str> = lib.iter().map(|p| p.id.as_str()).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate part ids");
        for p in &lib {
            let mut pins: Vec<&str> = p.pins.iter().map(|x| x.id.as_str()).collect();
            pins.sort();
            let m = pins.len();
            pins.dedup();
            assert_eq!(pins.len(), m, "duplicate pins in {}", p.id);
        }
        let pi = find(&lib, "rpi5").unwrap();
        assert_eq!(pi.pins.len(), 40);
        assert!(pi.pin("GPIO2").unwrap().funcs.contains(&"SDA".to_string()));
        let esp = find(&lib, "esp32-devkitc").unwrap();
        assert_eq!(esp.pin("GPIO6").unwrap().role.as_deref(), Some("flash"));
        assert_eq!(esp.pin("GPIO4").unwrap().role, None);
        let pico = find(&lib, "pico").unwrap();
        assert!(pico.pin("GP5").unwrap().funcs.contains(&"SCL".to_string()));
        assert!(pico.pin("GP23").is_none());
        assert_eq!(by_i2c(&lib, 0x76)[0].id, "bme280");
    }

    #[test]
    fn user_parts() {
        let dir = std::env::temp_dir().join(format!("boardit-parts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("mine.json"),
            r#"{"id":"my-led","name":"My LED","nameRu":"Мой LED","category":"output","sim":"led","pins":[{"id":"SIG","label":"+","kind":"io","v":3.3}]}"#,
        )
        .unwrap();
        std::fs::write(dir.join("bad.json"), "{").unwrap();
        let (lib, bad) = library(Some(&dir));
        assert!(find(&lib, "my-led").unwrap().custom);
        assert_eq!(bad.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
