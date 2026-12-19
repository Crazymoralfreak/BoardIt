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

/// One position of a pin header, in physical order: what is printed there, and the part pin
/// it connects to (none for EN, RST and the like, which the canvas shows but cannot wire).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HeaderPos {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
}

/// A row of pins as it is on the real board (J2, J3, the 40-pin J8…), so the canvas can draw
/// the board as it is and put every wire where it really goes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub name: String,
    pub pins: Vec<HeaderPos>,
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
    /// The board's pin headers in physical order (boards and microcontrollers).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
    /// Groups of pins joined inside the part (a breadboard's rows and rails).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bus: Vec<Vec<String>>,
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

/// The 40-pin header (J8) in physical order: pin 1 first, odd pins on one row, even on the other.
fn j8(pins: &[PinDef]) -> Vec<Header> {
    vec![Header {
        name: "J8".into(),
        pins: pins
            .iter()
            .map(|p| HeaderPos {
                label: p.label.clone(),
                pin: Some(p.id.clone()),
            })
            .collect(),
    }]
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
        headers: Vec::new(),
        bus: Vec::new(),
        custom: false,
    }
}

/// A half-size breadboard: 30 columns of a–e and f–j, joined in fives down each column,
/// and a + and a − rail along the top and the bottom, 25 holes each.
fn breadboard() -> PartDef {
    let hole = |id: String, label: String| PinDef {
        id,
        label,
        kind: PinType::Io,
        v: 0.0,
        source: false,
        v_min: None,
        v_max: None,
        output: false,
        pullup: false,
        funcs: vec!["HOLE".into()],
        side: "l".into(),
        role: None,
    };
    let mut pins = Vec::new();
    let mut bus = Vec::new();
    for c in 1..=30 {
        for half in ["abcde", "fghij"] {
            let group: Vec<String> = half.chars().map(|r| format!("{r}{c}")).collect();
            for id in &group {
                pins.push(hole(id.clone(), id.clone()));
            }
            bus.push(group);
        }
    }
    for (rail, sign) in [("tp", "+"), ("tn", "−"), ("bp", "+"), ("bn", "−")] {
        let group: Vec<String> = (1..=25).map(|k| format!("{rail}{k}")).collect();
        for (k, id) in group.iter().enumerate() {
            pins.push(hole(id.clone(), format!("{sign}{}", k + 1)));
        }
        bus.push(group);
    }
    PartDef {
        id: "breadboard".into(),
        name: "Breadboard (400 holes)".into(),
        name_ru: "Макетная плата (400 точек)".into(),
        category: Category::Power,
        sim: "breadboard".into(),
        pins,
        controller: None,
        i2c: Vec::new(),
        supply_ma: 0.0,
        gpio_load_ma: 0.0,
        source: None,
        quantities: Vec::new(),
        props: BTreeMap::new(),
        bom_note: "Half size, 400 tie points".into(),
        bom_note_ru: "Половинная, 400 точек".into(),
        headers: Vec::new(),
        bus,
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

/// The headers of the Espressif development kits, pin 1 first, as the "Header Block"
/// tables of their user guides give them: ESP32-DevKitC V4 (J2, J3),
/// ESP32-S3-DevKitC-1 v1.1 (J1, J3) and ESP32-C3-DevKitM-1 (J1, J3). A number is a GPIO,
/// "TX:1" a GPIO printed under another name, anything else a power pin or EN/RST.
const DEVKITC_V4: [(&str, &[&str]); 2] = [
    (
        "J2",
        &[
            "3V3", "EN", "VP:36", "VN:39", "34", "35", "32", "33", "25", "26", "27", "14", "12",
            "GND", "13", "D2:9", "D3:10", "CMD:11", "5V",
        ],
    ),
    (
        "J3",
        &[
            "GND", "23", "22", "TX:1", "RX:3", "21", "GND", "19", "18", "5", "17", "16", "4", "0",
            "2", "15", "D1:8", "D0:7", "CLK:6",
        ],
    ),
];
const S3_DEVKITC_1: [(&str, &[&str]); 2] = [
    (
        "J1",
        &[
            "3V3", "3V3", "RST", "4", "5", "6", "7", "15", "16", "17", "18", "8", "3", "46", "9",
            "10", "11", "12", "13", "14", "5V", "GND",
        ],
    ),
    (
        "J3",
        &[
            "GND", "TX:43", "RX:44", "1", "2", "42", "41", "40", "39", "38", "37", "36", "35", "0",
            "45", "48", "47", "21", "20", "19", "GND", "GND",
        ],
    ),
];
const C3_DEVKITM_1: [(&str, &[&str]); 2] = [
    (
        "J1",
        &[
            "GND", "3V3", "3V3", "2", "3", "GND", "RST", "GND", "0", "1", "10", "GND", "5V", "5V",
            "GND",
        ],
    ),
    (
        "J3",
        &[
            "GND", "TX:21", "RX:20", "GND", "9", "8", "GND", "7", "6", "5", "4", "GND", "18", "19",
            "GND",
        ],
    ),
];

/// Turns header tables into the part's pins and headers. Repeated power and ground pins get
/// their own ids (the first keeps the plain name, as saved systems use it); the model joins
/// them inside the board anyway.
fn header_pins(
    tables: &[(&str, &[&str])],
    gpio: &dyn Fn(u8, &str) -> PinDef,
) -> (Vec<PinDef>, Vec<Header>) {
    let mut pins: Vec<PinDef> = Vec::new();
    let mut headers = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (hi, (name, cells)) in tables.iter().enumerate() {
        let side = if hi == 0 { "l" } else { "r" };
        let mut row = Vec::new();
        for cell in cells.iter() {
            let (label, num) = match cell.split_once(':') {
                Some((l, n)) => (l, n.parse::<u8>().ok()),
                None => (*cell, cell.parse::<u8>().ok()),
            };
            let made = match (label, num) {
                (_, Some(g)) => {
                    let shown = if label.parse::<u8>().is_ok() {
                        format!("GPIO{g}")
                    } else {
                        format!("GPIO{g} ({label})")
                    };
                    Some(gpio(g, &shown))
                }
                ("3V3", None) => Some(src(pin("3V3", "3V3", PinType::Power, 3.3, side))),
                ("5V", None) => Some(src(pin("5V", "5V", PinType::Power, 5.0, side))),
                ("GND", None) => Some(pin("GND", "GND", PinType::Ground, 0.0, side)),
                _ => None,
            };
            let id = made.map(|mut p| {
                let n = seen.entry(p.id.clone()).or_insert(0);
                *n += 1;
                if *n > 1 {
                    p.id = format!("{}-{}", p.id, n);
                }
                p.side = side.into();
                let id = p.id.clone();
                pins.push(p);
                id
            });
            let shown = match (label, num) {
                (l, Some(g)) if l.parse::<u8>().is_ok() => format!("{g}"),
                (l, _) => l.to_owned(),
            };
            row.push(HeaderPos {
                label: shown,
                pin: id,
            });
        }
        headers.push(Header {
            name: (*name).into(),
            pins: row,
        });
    }
    (pins, headers)
}

fn esp_board(id: &str, name: &str, chip: EspChip, sda: u8, scl: u8, supply_ma: f64) -> PartDef {
    let tables: &[(&str, &[&str])] = match chip {
        EspChip::Esp32S3 => &S3_DEVKITC_1,
        EspChip::Esp32C3 => &C3_DEVKITM_1,
        _ => &DEVKITC_V4,
    };
    let gpio = |g: u8, label: &str| {
        let mut d = pin(format!("GPIO{g}"), label, PinType::Io, 3.3, "l");
        d.role = boardit_esp::pins::find(chip, g)
            .and_then(|p| serde_json::to_value(p.role).ok())
            .and_then(|v| v.as_str().map(str::to_owned))
            .filter(|r| r != "free");
        if g == sda {
            d.funcs.push("SDA".into());
        }
        if g == scl {
            d.funcs.push("SCL".into());
        }
        d
    };
    let (pins, headers) = header_pins(tables, &gpio);
    let mut part = board(
        id,
        name,
        supply_ma,
        pins,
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
    );
    part.headers = headers;
    part
}

/// Raspberry Pi Pico: pins 1–20 down the left side, 21–40 up the right side (pin 40 at the
/// top right, next to pin 1), as in its datasheet.
const PICO: [(&str, &[&str]); 2] = [
    (
        "1-20",
        &[
            "GP0", "GP1", "GND", "GP2", "GP3", "GP4", "GP5", "GND", "GP6", "GP7", "GP8", "GP9",
            "GND", "GP10", "GP11", "GP12", "GP13", "GND", "GP14", "GP15",
        ],
    ),
    (
        "40-21",
        &[
            "VBUS", "VSYS", "GND", "3V3_EN", "3V3", "ADC_VREF", "GP28", "AGND", "GP27", "GP26",
            "RUN", "GP22", "GND", "GP21", "GP20", "GP19", "GP18", "GND", "GP17", "GP16",
        ],
    ),
];

fn pico() -> PartDef {
    let sda = [0u8, 4, 8, 12, 16, 20, 2, 6, 10, 14, 18, 26];
    let mut pins: Vec<PinDef> = Vec::new();
    let mut headers = Vec::new();
    let mut gnd = 0;
    for (hi, (name, cells)) in PICO.iter().enumerate() {
        let side = if hi == 0 { "l" } else { "r" };
        let mut row = Vec::new();
        for &cell in cells.iter() {
            let made = if let Some(g) = cell.strip_prefix("GP").and_then(|n| n.parse::<u8>().ok()) {
                let mut d = pin(format!("GP{g}"), format!("GP{g}"), PinType::Io, 3.3, side);
                if sda.contains(&g) {
                    d.funcs.push("SDA".into());
                }
                if g > 0 && sda.contains(&(g - 1)) {
                    d.funcs.push("SCL".into());
                }
                Some(d)
            } else {
                match cell {
                    "3V3" => Some(src(pin("3V3", "3V3(OUT)", PinType::Power, 3.3, side))),
                    "VBUS" => Some(src(pin("VBUS", "VBUS", PinType::Power, 5.0, side))),
                    "VSYS" => Some(pin("VSYS", "VSYS", PinType::Power, 5.0, side)),
                    "GND" => {
                        gnd += 1;
                        let id = if gnd == 1 {
                            "GND".to_owned()
                        } else {
                            format!("GND-{gnd}")
                        };
                        Some(pin(id, "GND", PinType::Ground, 0.0, side))
                    }
                    _ => None,
                }
            };
            let id = made.map(|p| {
                let id = p.id.clone();
                pins.push(p);
                id
            });
            row.push(HeaderPos {
                label: cell.into(),
                pin: id,
            });
        }
        headers.push(Header {
            name: (*name).into(),
            pins: row,
        });
    }
    let mut part = board(
        "pico",
        "Raspberry Pi Pico",
        40.0,
        pins,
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
    );
    part.headers = headers;
    part
}

fn uno() -> PartDef {
    let mut pins = vec![
        src(pin("5V", "5V", PinType::Power, 5.0, "l")),
        src(pin("3V3", "3.3V", PinType::Power, 3.3, "l")),
        pin("GND", "GND", PinType::Ground, 0.0, "l"),
        pin("GND-2", "GND", PinType::Ground, 0.0, "l"),
        pin("GND-3", "GND", PinType::Ground, 0.0, "l"),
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
    let pins = pi_header(true);
    let headers = j8(&pins);
    let mut part = board(
        id,
        name,
        supply_ma,
        pins,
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
    );
    part.headers = headers;
    part
}

fn jetson() -> PartDef {
    let pins = pi_header(false);
    let headers = j8(&pins);
    let mut part = board(
        "jetson-orin-nano",
        "NVIDIA Jetson Orin Nano",
        0.0,
        pins,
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
    );
    part.headers = headers;
    part
}

/// Everything built in: boards, microcontrollers, components and services.
pub fn builtin() -> Vec<PartDef> {
    let mut v = vec![
        pi("rpi5", "Raspberry Pi 5", 1500.0),
        pi("rpi4", "Raspberry Pi 4", 1000.0),
        pi("rpi3", "Raspberry Pi 3", 700.0),
        pi("rpizero2w", "Raspberry Pi Zero 2 W", 300.0),
        jetson(),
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
        breadboard(),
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

    /// Every pin of a board sits on its header, once, and the header names only real pins.
    #[test]
    fn boards_match_their_headers() {
        for p in builtin().iter().filter(|p| !p.headers.is_empty()) {
            let on_header: Vec<&str> = p
                .headers
                .iter()
                .flat_map(|h| h.pins.iter().filter_map(|x| x.pin.as_deref()))
                .collect();
            let mut sorted = on_header.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(
                sorted.len(),
                on_header.len(),
                "{}: a pin twice on the header",
                p.id
            );
            for pin in &p.pins {
                assert!(
                    on_header.contains(&pin.id.as_str()),
                    "{}: {} not on a header",
                    p.id,
                    pin.id
                );
            }
            for id in &on_header {
                assert!(
                    p.pin(id).is_some(),
                    "{}: header names unknown pin {id}",
                    p.id
                );
            }
        }
    }

    #[test]
    fn esp_boards_have_only_their_header_pins() {
        let lib = builtin();
        let esp = find(&lib, "esp32-devkitc").unwrap();
        // GPIO37 and GPIO38 are on the chip but not on the DevKitC headers.
        assert!(esp.pin("GPIO37").is_none() && esp.pin("GPIO38").is_none());
        assert_eq!(esp.headers.iter().map(|h| h.pins.len()).sum::<usize>(), 38);
        assert_eq!(esp.headers[0].pins[2].label, "VP");
        assert_eq!(esp.pin("GPIO36").unwrap().label, "GPIO36 (VP)");
        assert_eq!(esp.pin("GND-3").unwrap().kind, PinType::Ground);
        assert!(
            esp.pin("GPIO21")
                .unwrap()
                .funcs
                .contains(&"SDA".to_string())
        );
        let s3 = find(&lib, "esp32s3-devkitc").unwrap();
        assert_eq!(s3.headers.iter().map(|h| h.pins.len()).sum::<usize>(), 44);
        assert!(s3.pin("GPIO26").is_none());
        let c3 = find(&lib, "esp32c3-devkitm").unwrap();
        assert_eq!(c3.headers.iter().map(|h| h.pins.len()).sum::<usize>(), 30);
        assert!(c3.pin("GPIO11").is_none() && c3.pin("GPIO21").is_some());
        let pico = find(&lib, "pico").unwrap();
        assert_eq!(pico.headers[1].pins[0].label, "VBUS");
        assert_eq!(pico.headers.iter().map(|h| h.pins.len()).sum::<usize>(), 40);
        let pi = find(&lib, "rpi5").unwrap();
        assert_eq!(pi.headers[0].pins.len(), 40);
        assert_eq!(pi.headers[0].pins[0].pin.as_deref(), Some("3V3-1"));
    }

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
