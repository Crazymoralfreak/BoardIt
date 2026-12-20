//! A program for every controller of a system, from its wiring and its rules: Python with
//! gpiozero for a Raspberry Pi, MicroPython for an ESP or a Pico, an Arduino sketch for an
//! Arduino. Pins, MQTT topics and the broker's address come from the canvas; what BoardIt
//! cannot know (Wi-Fi password, a display driver) is left as a marked TODO.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Serialize;
use serde_json::Value;

use crate::model::{Action, Cond, Edge, End, System, Trigger};
use crate::nets::Nets;
use crate::parts::{PartDef, PinType};

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    pub node: String,
    pub lang: String,
    /// Where it goes: "main.py" on an ESP or a Pico, a path in the home folder on a Pi.
    pub file: String,
    /// What runs: the user's edit if there is one, otherwise the generated program.
    pub code: String,
    /// The program made from the canvas.
    pub generated: String,
    /// `code` is the user's own edit.
    pub edited: bool,
    /// The canvas makes a different program than the one the edit started from.
    pub stale: bool,
    /// The Arduino board to build the sketch for (`arduino-cli --fqbn`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fqbn: Option<String>,
    /// What `code` needs on the board or on this computer to run.
    pub needs: Vec<Need>,
}

/// One thing a program needs: a package, a library, a core.
#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct Need {
    /// "pip" or "apt" (a Pi), "mip" (MicroPython), "lib" or "core" (arduino-cli),
    /// "unknown" (a module BoardIt does not know how to get).
    pub kind: &'static str,
    /// What to install: a package, a library, a core.
    pub name: String,
    /// The module or header that asked for it.
    pub module: String,
}

/// Board part → arduino-cli FQBN.
pub fn fqbn(part: &str) -> Option<&'static str> {
    match part {
        "arduino-uno" => Some("arduino:avr:uno"),
        _ => None,
    }
}

/// Modules that come with the language itself.
const PY_BUILTIN: &[&str] = &[
    "time",
    "glob",
    "json",
    "os",
    "sys",
    "math",
    "random",
    "threading",
    "datetime",
    "signal",
    "subprocess",
    "re",
    "socket",
    "struct",
    "collections",
    "statistics",
    "pathlib",
    "logging",
];
const MICRO_BUILTIN: &[&str] = &[
    "machine",
    "time",
    "network",
    "neopixel",
    "dht",
    "onewire",
    "ds18x20",
    "json",
    "gc",
    "os",
    "sys",
    "math",
    "random",
    "struct",
    "binascii",
    "esp",
    "esp32",
    "rp2",
    "select",
    "socket",
    "urequests",
    "requests",
    "mip",
];
/// Python module on a Pi → (how, package).
const PY_PACKAGES: &[(&str, &str, &str)] = &[
    ("gpiozero", "apt", "python3-gpiozero"),
    ("lgpio", "apt", "python3-lgpio"),
    ("smbus2", "pip", "smbus2"),
    ("bme280", "pip", "RPi.bme280"),
    ("paho", "pip", "paho-mqtt"),
    ("mfrc522", "pip", "mfrc522"),
    ("luma", "pip", "luma.oled"),
    ("serial", "pip", "pyserial"),
];
/// MicroPython module → mip package.
const MIP_PACKAGES: &[(&str, &str)] = &[("umqtt", "umqtt.simple"), ("ssd1306", "ssd1306")];
/// Arduino header → arduino-cli library.
const ARDUINO_LIBS: &[(&str, &str)] = &[("Servo.h", "Servo")];
/// Headers that come with every Arduino core.
const ARDUINO_BUILTIN: &[&str] = &[
    "Arduino.h",
    "Wire.h",
    "SPI.h",
    "EEPROM.h",
    "SoftwareSerial.h",
];

/// What a program needs, read from its own imports and includes, so a hand-edited program
/// is covered too.
pub fn needs(lang: &str, code: &str, fqbn: Option<&str>) -> Vec<Need> {
    let mut out = BTreeSet::new();
    let mut add = |kind: &'static str, name: &str, module: &str| {
        out.insert(Need {
            kind,
            name: name.to_owned(),
            module: module.to_owned(),
        });
    };
    for line in code.lines() {
        let l = line.trim_start();
        if l.starts_with('#') && lang != "arduino" {
            continue;
        }
        if lang == "arduino" {
            if let Some(h) = l
                .strip_prefix("#include <")
                .and_then(|r| r.split('>').next())
            {
                if ARDUINO_BUILTIN.contains(&h) {
                    continue;
                }
                match ARDUINO_LIBS.iter().find(|(m, _)| *m == h) {
                    Some((_, lib)) => add("lib", lib, h),
                    None => add("unknown", h, h),
                }
            }
            continue;
        }
        let module = if let Some(r) = l.strip_prefix("from ") {
            r.split_whitespace().next()
        } else if let Some(r) = l.strip_prefix("import ") {
            Some(r.split('#').next().unwrap_or(r))
        } else {
            None
        };
        let Some(module) = module else { continue };
        for m in module.split(',') {
            let m = m.split_whitespace().next().unwrap_or("");
            let top = m.split('.').next().unwrap_or("");
            if top.is_empty() || !top.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            if lang == "micropython" {
                if MICRO_BUILTIN.contains(&top) {
                    continue;
                }
                match MIP_PACKAGES.iter().find(|(k, _)| *k == top) {
                    Some((_, pkg)) => add("mip", pkg, top),
                    None => add("unknown", top, top),
                }
            } else {
                if PY_BUILTIN.contains(&top) {
                    continue;
                }
                match PY_PACKAGES.iter().find(|(k, _, _)| *k == top) {
                    Some((_, how, pkg)) => add(how, pkg, top),
                    None => add("unknown", top, top),
                }
            }
        }
    }
    if let Some(core) = fqbn.and_then(|f| f.rsplit_once(':')).map(|(c, _)| c) {
        add("core", core, core);
    }
    out.into_iter().collect()
}

struct Plan {
    name: String,
    label: String,
    lang: String,
    fqbn: Option<&'static str>,
    /// Pin id → (number in code, comment).
    inputs: BTreeMap<String, (String, String, bool)>,
    outputs: BTreeMap<String, (String, String)>,
    /// Pins driven with PWM: pin id → (number, comment).
    pwms: BTreeMap<String, (String, String)>,
    servos: BTreeMap<String, String>,
    displays: BTreeMap<String, Display>,
    /// LED strips: node → (data pin number, LEDs).
    pixels: BTreeMap<String, (String, u64)>,
    /// Stepper boards: node → IN1…IN4 pin numbers.
    steppers: BTreeMap<String, Vec<String>>,
    /// The RFID reader the rules listen to.
    rfid: Option<String>,
    /// quantity → the sensor that measures it.
    sensors: BTreeMap<String, Sensor>,
    subscribe: BTreeSet<String>,
    mqtt: bool,
    broker: String,
}

#[derive(Clone, Debug)]
struct Display {
    part: String,
    label: String,
    /// SDA and SCL pin numbers on the controller.
    sda: String,
    scl: String,
    addr: u8,
}

#[derive(Clone, Debug)]
struct Sensor {
    part: String,
    label: String,
    /// The sensor's pin id → the controller pin number it is wired to.
    pins: BTreeMap<String, String>,
    /// The first of them (the data pin).
    pin: String,
    addr: u8,
    /// Read through an ADS1115: (channel, its address).
    via: Option<(u8, u8)>,
    /// The quantity's range, for analog readings.
    range: (f64, f64),
}

fn number(pin: &str) -> String {
    pin.trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .to_owned()
}

fn plan(sys: &System, lib: &[PartDef], node: &str) -> Result<Plan, String> {
    let n = sys.node(node).ok_or("no such node")?;
    let def = crate::parts::find(lib, &n.part).ok_or("unknown part")?;
    let ctl = def.controller.as_ref().ok_or("this part runs no program")?;
    let nets = Nets::build(sys, lib);
    let label_of = |id: &str| sys.node(id).map(|x| x.label.clone()).unwrap_or_default();
    let def_of = |id: &str| sys.node(id).and_then(|x| crate::parts::find(lib, &x.part));
    let peer_parts = |pin: &str| -> Vec<(String, PartDef)> {
        nets.peers(&End {
            node: node.into(),
            pin: pin.into(),
        })
        .filter(|e| e.node != node)
        .filter_map(|e| def_of(&e.node).map(|d| (e.node.clone(), d.clone())))
        .collect()
    };
    let mut p = Plan {
        name: sys.name.clone(),
        label: n.label.clone(),
        lang: ctl.lang.clone(),
        fqbn: fqbn(&def.id),
        inputs: BTreeMap::new(),
        outputs: BTreeMap::new(),
        pwms: BTreeMap::new(),
        servos: BTreeMap::new(),
        displays: BTreeMap::new(),
        pixels: BTreeMap::new(),
        steppers: BTreeMap::new(),
        rfid: None,
        sensors: BTreeMap::new(),
        subscribe: BTreeSet::new(),
        mqtt: false,
        broker: "mqtt.local".into(),
    };
    let rules: Vec<_> = sys.rules.iter().filter(|r| r.node == node).collect();
    for r in &rules {
        if let Trigger::Pin { pin, .. } = &r.when {
            let peers = peer_parts(pin);
            let pull_up = peers
                .iter()
                .any(|(_, d)| d.sim == "button" || d.sim == "switch");
            let what = peers
                .iter()
                .map(|(id, _)| label_of(id))
                .collect::<Vec<_>>()
                .join(", ");
            p.inputs.insert(pin.clone(), (number(pin), what, pull_up));
        }
        if let Trigger::Mqtt { topic, .. } = &r.when {
            p.subscribe.insert(topic.clone());
            p.mqtt = true;
        }
        if let Trigger::Card { sensor, .. } = &r.when {
            p.rfid = Some(sensor.clone());
        }
        for c in &r.only_if {
            if let Cond::Pin { pin, .. } = c
                && !p.inputs.contains_key(pin)
            {
                let what = peer_parts(pin)
                    .iter()
                    .map(|(id, _)| label_of(id))
                    .collect::<Vec<_>>()
                    .join(", ");
                let pull_up = peer_parts(pin)
                    .iter()
                    .any(|(_, d)| d.sim == "button" || d.sim == "switch");
                p.inputs.insert(pin.clone(), (number(pin), what, pull_up));
            }
        }
        for a in &r.then {
            match a {
                Action::Set { pin, .. } | Action::Toggle { pin, .. } => {
                    let what = peer_parts(pin)
                        .iter()
                        .map(|(id, _)| label_of(id))
                        .collect::<Vec<_>>()
                        .join(", ");
                    p.outputs.insert(pin.clone(), (number(pin), what));
                }
                Action::Pwm { pin, .. } => {
                    let what = peer_parts(pin)
                        .iter()
                        .map(|(id, _)| label_of(id))
                        .collect::<Vec<_>>()
                        .join(", ");
                    p.pwms.insert(pin.clone(), (number(pin), what));
                }
                Action::Pixels { target, .. } => {
                    let din = nets
                        .peers(&End {
                            node: target.clone(),
                            pin: "DIN".into(),
                        })
                        .find(|e| e.node == node)
                        .map(|e| number(&e.pin));
                    if let Some(din) = din {
                        let count = sys
                            .node(target)
                            .and_then(|n| n.props.get("count"))
                            .or_else(|| def_of(target).and_then(|d| d.props.get("count")))
                            .and_then(Value::as_u64)
                            .unwrap_or(8);
                        p.pixels.insert(target.clone(), (din, count));
                    }
                }
                Action::Step { target, .. } => {
                    let ins: Vec<String> = ["IN1", "IN2", "IN3", "IN4"]
                        .iter()
                        .filter_map(|i| {
                            nets.peers(&End {
                                node: target.clone(),
                                pin: (*i).into(),
                            })
                            .find(|e| e.node == node)
                            .map(|e| number(&e.pin))
                        })
                        .collect();
                    if ins.len() == 4 {
                        p.steppers.insert(target.clone(), ins);
                    }
                }
                Action::Publish { .. } => p.mqtt = true,
                Action::Value { target, .. } => {
                    if let Some(d) = def_of(target) {
                        if d.sim == "servo" {
                            let sig = nets
                                .peers(&End {
                                    node: target.clone(),
                                    pin: "SIG".into(),
                                })
                                .find(|e| e.node == node)
                                .map(|e| number(&e.pin));
                            if let Some(s) = sig {
                                p.servos.insert(target.clone(), s);
                            }
                        } else {
                            let bus = |pin: &str| {
                                nets.peers(&End {
                                    node: target.clone(),
                                    pin: pin.into(),
                                })
                                .find(|e| e.node == node)
                                .map(|e| number(&e.pin))
                                .unwrap_or_default()
                            };
                            let addr = sys
                                .node(target)
                                .and_then(|x| x.props.get("address"))
                                .and_then(Value::as_u64)
                                .map(|a| a as u8)
                                .or(d.i2c.first().copied())
                                .unwrap_or(0);
                            p.displays.insert(
                                target.clone(),
                                Display {
                                    part: d.id.clone(),
                                    label: label_of(target),
                                    sda: bus("SDA"),
                                    scl: bus("SCL"),
                                    addr,
                                },
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // The controller pin a part's pin reaches: straight, or through a voltage divider.
    let ctl_pin = |n: &str, pin: &str| -> Option<String> {
        let e = End {
            node: n.into(),
            pin: pin.into(),
        };
        if let Some(x) = nets.peers(&e).find(|x| x.node == node) {
            return Some(number(&x.pin));
        }
        nets.peers(&e)
            .filter(|x| x.pin == "IN" && def_of(&x.node).is_some_and(|d| d.sim == "divider"))
            .find_map(|x| {
                nets.peers(&End {
                    node: x.node.clone(),
                    pin: "OUT".into(),
                })
                .find(|y| y.node == node)
                .map(|y| number(&y.pin))
            })
    };
    // Sensors wired to this controller.
    for other in &sys.nodes {
        let Some(d) = crate::parts::find(lib, &other.part) else {
            continue;
        };
        if d.quantities.is_empty() || d.sim == "pir" || d.sim == "stepper" {
            continue;
        }
        let analog = |q: &&crate::parts::PinDef| q.funcs.iter().any(|f| f == "AOUT");
        let pins: BTreeMap<String, String> = d
            .pins
            .iter()
            .filter(|q| q.kind == PinType::Io)
            .filter(|q| d.sim != "threshold" || analog(q))
            .filter_map(|q| ctl_pin(&other.id, &q.id).map(|n| (q.id.clone(), n)))
            .collect();
        // An analog output read through an ADS1115 on the controller's I2C bus.
        let via = if pins.is_empty() {
            d.pins.iter().filter(analog).find_map(|q| {
                nets.peers(&End {
                    node: other.id.clone(),
                    pin: q.id.clone(),
                })
                .find_map(|x| {
                    let adc = def_of(&x.node).filter(|a| a.sim == "adc")?;
                    let ch: u8 = x.pin.strip_prefix('A')?.parse().ok()?;
                    let on_bus = ["SDA", "SCL"].iter().all(|b| {
                        nets.peers(&End {
                            node: x.node.clone(),
                            pin: (*b).into(),
                        })
                        .any(|y| y.node == node)
                    });
                    let addr = sys
                        .node(&x.node)
                        .and_then(|n| n.props.get("address"))
                        .and_then(Value::as_u64)
                        .map(|a| a as u8)
                        .or(adc.i2c.first().copied())?;
                    on_bus.then_some((ch, addr))
                })
            })
        } else {
            None
        };
        if pins.is_empty() && via.is_none() {
            continue;
        }
        let addr = other
            .props
            .get("address")
            .and_then(Value::as_u64)
            .map(|a| a as u8)
            .or(d.i2c.first().copied())
            .unwrap_or(0);
        for q in &d.quantities {
            p.sensors.entry(q.id.clone()).or_insert(Sensor {
                part: d.id.clone(),
                label: other.label.clone(),
                pin: pins.values().next().cloned().unwrap_or_default(),
                pins: pins.clone(),
                addr,
                via,
                range: (q.min, q.max),
            });
        }
    }
    if let Some(b) = sys.links.iter().find_map(|l| {
        let other = if l.a == node {
            &l.b
        } else if l.b == node {
            &l.a
        } else {
            return None;
        };
        let o = sys.node(other)?;
        let d = crate::parts::find(lib, &o.part)?;
        (d.sim == "broker").then(|| {
            o.props
                .get("host")
                .and_then(Value::as_str)
                .unwrap_or("mqtt.local")
                .to_owned()
        })
    }) {
        p.broker = b;
    }
    Ok(p)
}

fn fn_name(id: &str) -> String {
    format!(
        "rule_{}",
        id.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
    )
}

fn py_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// `{temperature}` in a payload becomes the reading, other text stays.
fn py_fill(text: &str, plan: &Plan) -> String {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else { break };
        let key = &rest[i + 1..i + j];
        if plan.sensors.contains_key(key) {
            if i > 0 {
                parts.push(py_str(&rest[..i]));
            }
            parts.push(format!("str(read_{key}())"));
            rest = &rest[i + j + 1..];
        } else {
            break;
        }
    }
    if !rest.is_empty() || parts.is_empty() {
        parts.push(py_str(rest));
    }
    parts.join(" + ")
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// One program per controller that has rules or wired parts, with the user's edits.
pub fn generate_all(sys: &System, lib: &[PartDef]) -> Vec<Program> {
    sys.nodes
        .iter()
        .filter(|n| crate::parts::find(lib, &n.part).is_some_and(PartDef::is_controller))
        .filter_map(|n| generate(sys, lib, &n.id).ok())
        .map(|mut p| {
            if let Some(e) = sys.code.get(&p.node) {
                p.edited = true;
                p.stale = !e.base.is_empty() && e.base != p.generated;
                p.code = e.text.clone();
                p.needs = needs(&p.lang, &p.code, p.fqbn.as_deref());
            }
            p
        })
        .collect()
}

pub fn generate(sys: &System, lib: &[PartDef], node: &str) -> Result<Program, String> {
    let p = plan(sys, lib, node)?;
    let rules: Vec<_> = sys
        .rules
        .iter()
        .filter(|r| r.node == node)
        .cloned()
        .collect();
    let (code, file) = match p.lang.as_str() {
        "python" => (
            python(&p, &rules, false),
            format!("boardit/{}/main.py", crate::store::slug(&sys.name)),
        ),
        "micropython" => (python(&p, &rules, true), "main.py".to_owned()),
        "arduino" => (
            arduino(&p, &rules),
            format!("{}.ino", crate::store::slug(&p.label)),
        ),
        _ => return Err("BoardIt cannot write a program for this board yet".into()),
    };
    Ok(Program {
        node: node.to_owned(),
        lang: p.lang.clone(),
        file,
        generated: code.clone(),
        needs: needs(&p.lang, &code, p.fqbn),
        fqbn: p.fqbn.map(str::to_owned),
        code,
        edited: false,
        stale: false,
    })
}

fn python(p: &Plan, rules: &[crate::model::Rule], micro: bool) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "# {} — {}", p.name, p.label);
    let _ = writeln!(
        o,
        "# Generated by BoardIt from the System canvas: pins and topics come from the wiring."
    );
    let _ = writeln!(o, "import time");
    let analog = p
        .sensors
        .values()
        .any(|x| x.via.is_none() && is_analog(&x.part));
    let i2c_bus = p
        .sensors
        .values()
        .any(|x| x.via.is_some() || x.part == "ina219")
        || p.displays.values().any(|d| d.addr != 0);
    if micro {
        let mut m = vec!["Pin", "PWM"];
        if analog {
            m.push("ADC");
        }
        if i2c_bus {
            m.push("I2C");
        }
        let _ = writeln!(o, "from machine import {}", m.join(", "));
        if !p.pixels.is_empty() {
            let _ = writeln!(o, "import neopixel");
        }
        if p.mqtt {
            let _ = writeln!(o, "import network\nfrom umqtt.simple import MQTTClient");
        }
    } else {
        let _ = writeln!(
            o,
            "from gpiozero import DigitalInputDevice, DigitalOutputDevice, AngularServo{}",
            if p.pwms.is_empty() {
                ""
            } else {
                ", PWMOutputDevice"
            }
        );
        if p.rfid.is_some() {
            let _ = writeln!(
                o,
                "from mfrc522 import SimpleMFRC522  # pip install mfrc522; enable SPI in raspi-config"
            );
        }
        if p.mqtt {
            let _ = writeln!(o, "import paho.mqtt.client as mqtt");
        }
    }
    let _ = writeln!(o);
    if p.mqtt {
        let _ = writeln!(o, "BROKER = {}  # the MQTT broker", py_str(&p.broker));
        if micro {
            let _ = writeln!(o, "WIFI_SSID = \"\"      # TODO: your Wi-Fi network");
            let _ = writeln!(o, "WIFI_PASSWORD = \"\"  # TODO: its password");
        }
        let _ = writeln!(o);
    }
    let _ = writeln!(o, "# Pins");
    for (pin, (num, what, pull)) in &p.inputs {
        let var = format!("pin_{}", pin.to_lowercase());
        if micro {
            let pull = if *pull { ", Pin.PULL_UP" } else { "" };
            let _ = writeln!(o, "{var} = Pin({num}, Pin.IN{pull})  # {what}");
        } else {
            let pull = if *pull { "True" } else { "False" };
            let _ = writeln!(
                o,
                "{var} = DigitalInputDevice({num}, pull_up={pull})  # {what}"
            );
        }
    }
    for (pin, (num, what)) in &p.outputs {
        let var = format!("pin_{}", pin.to_lowercase());
        if p.inputs.contains_key(pin) {
            continue;
        }
        if micro {
            let _ = writeln!(o, "{var} = Pin({num}, Pin.OUT, value=0)  # {what}");
        } else {
            let _ = writeln!(
                o,
                "{var} = DigitalOutputDevice({num}, initial_value=False)  # {what}"
            );
        }
    }
    for (node, num) in &p.servos {
        if micro {
            let _ = writeln!(o, "servo_{node} = PWM(Pin({num}), freq=50)");
        } else {
            let _ = writeln!(
                o,
                "servo_{node} = AngularServo({num}, min_angle=0, max_angle=180)"
            );
        }
    }
    for (pin, (num, what)) in &p.pwms {
        let var = format!("pwm_{}", pin.to_lowercase());
        if micro {
            let _ = writeln!(o, "{var} = PWM(Pin({num}), freq=1000)  # {what}");
        } else {
            let _ = writeln!(
                o,
                "{var} = PWMOutputDevice({num}, frequency=1000)  # {what}"
            );
        }
    }
    for (node, ins) in &p.steppers {
        if micro {
            let _ = writeln!(
                o,
                "stepper_{node} = [Pin(n, Pin.OUT, value=0) for n in ({})]",
                ins.join(", ")
            );
        } else {
            let _ = writeln!(
                o,
                "stepper_{node} = [DigitalOutputDevice(n) for n in ({})]",
                ins.join(", ")
            );
        }
    }
    for (node, (din, count)) in &p.pixels {
        if micro {
            let _ = writeln!(o, "strip_{node} = neopixel.NeoPixel(Pin({din}), {count})");
        }
    }
    if let Some(r) = &p.rfid
        && !micro
    {
        let _ = writeln!(o, "reader = SimpleMFRC522()  # {r}");
    }
    let _ = writeln!(o);
    let _ = writeln!(o, "def level(p):");
    if micro {
        let _ = writeln!(o, "    return p.value()");
    } else {
        let _ = writeln!(o, "    return 1 if p.pin.state else 0");
    }
    let _ = writeln!(o, "\ndef write(p, v):");
    if micro {
        let _ = writeln!(o, "    p.value(1 if v else 0)");
    } else {
        let _ = writeln!(o, "    p.on() if v else p.off()");
    }
    if !p.pwms.is_empty() {
        let _ = writeln!(o, "\ndef duty(p, d):\n    d = max(0, min(100, float(d)))");
        if micro {
            let _ = writeln!(o, "    p.duty_u16(int(d * 655.35))");
        } else {
            let _ = writeln!(o, "    p.value = d / 100");
        }
    }
    for (node, d) in &p.displays {
        display_py(&mut o, node, d, micro);
    }
    for node in p.pixels.keys() {
        let _ = writeln!(o, "\ndef color_{node}(c):");
        if micro {
            let _ = writeln!(
                o,
                "    c = int(c.lstrip(\"#\"), 16)\n    strip_{node}.fill(((c >> 16) & 255, (c >> 8) & 255, c & 255))\n    strip_{node}.write()"
            );
        } else {
            let _ = writeln!(
                o,
                "    # TODO: drive the WS2812 strip with the library for your Pi model.\n    print(\"strip\", c)"
            );
        }
    }
    for node in p.steppers.keys() {
        let sleep = if micro {
            "time.sleep_ms(2)"
        } else {
            "time.sleep(0.002)"
        };
        let on = if micro { "c.value(b)" } else { "c.value = b" };
        let _ = writeln!(
            o,
            "\n_SEQ = ((1, 1, 0, 0), (0, 1, 1, 0), (0, 0, 1, 1), (1, 0, 0, 1))\n_phase = {{}}\n\ndef step_{node}(n):\n    # 2048 full steps a turn; negative turns back\n    ph = _phase.get({k}, 0)\n    for _ in range(abs(n)):\n        ph = (ph + (1 if n > 0 else -1)) % 4\n        for c, b in zip(stepper_{node}, _SEQ[ph]):\n            {on}\n        {sleep}\n    _phase[{k}] = ph\n    for c in stepper_{node}:\n        {off}",
            k = py_str(node),
            off = if micro { "c.value(0)" } else { "c.off()" }
        );
    }
    if p.rfid.is_some() {
        let _ = writeln!(o, "\ndef read_card():");
        if micro {
            let _ = writeln!(
                o,
                "    # TODO: an MFRC522 driver for MicroPython; return the card's UID as text.\n    return None"
            );
        } else {
            let _ = writeln!(
                o,
                "    uid = reader.read_id_no_block()\n    return None if uid is None else str(uid)"
            );
        }
    }
    for node in p.servos.keys() {
        if micro {
            let _ = writeln!(
                o,
                "\ndef angle_{node}(a):\n    # 0.5 ms .. 2.5 ms pulse every 20 ms\n    servo_{node}.duty_u16(int((0.5 + float(a) / 180 * 2) / 20 * 65535))"
            );
        } else {
            let _ = writeln!(
                o,
                "\ndef angle_{node}(a):\n    servo_{node}.angle = float(a)"
            );
        }
    }
    sensors_py(&mut o, p, micro);

    let _ = writeln!(o, "\n_timers = []\n\ndef later(ms, fn):");
    if micro {
        let _ = writeln!(
            o,
            "    _timers.append((time.ticks_add(time.ticks_ms(), ms), fn))"
        );
    } else {
        let _ = writeln!(o, "    _timers.append((time.monotonic() + ms / 1000, fn))");
    }
    if p.mqtt {
        let _ = writeln!(
            o,
            "\nclient = None\n\ndef publish(topic, payload):\n    client.publish(topic, payload)"
        );
    }

    for r in rules {
        let _ = writeln!(o, "\ndef {}():", fn_name(&r.id));
        let _ = writeln!(
            o,
            "    # {}",
            if r.name.is_empty() { &r.id } else { &r.name }
        );
        let mut body = Vec::new();
        for c in &r.only_if {
            match c {
                Cond::Sensor {
                    quantity,
                    above,
                    below,
                    ..
                } if p.sensors.contains_key(quantity) => {
                    body.push(format!("x = read_{quantity}()"));
                    let mut ok = vec!["x is not None".to_owned()];
                    if let Some(a) = above {
                        ok.push(format!("x > {a}"));
                    }
                    if let Some(b) = below {
                        ok.push(format!("x < {b}"));
                    }
                    body.push(format!("if not ({}):\n        return", ok.join(" and ")));
                }
                Cond::Sensor { quantity, .. } => body.push(format!(
                    "# only if {quantity}: its sensor is not wired to this board"
                )),
                Cond::Pin { pin, level } => body.push(format!(
                    "if level(pin_{}) != {}:\n        return",
                    pin.to_lowercase(),
                    u8::from(*level)
                )),
                Cond::Hours { from, to } => {
                    let join = if from <= to { "and" } else { "or" };
                    body.push(format!(
                        "h = time.localtime()[3]\n    if not (h >= {from} {join} h < {to}):\n        return"
                    ));
                }
            }
        }
        for a in &r.then {
            let line = match a {
                Action::Set { pin, level, .. } => {
                    format!("write(pin_{}, {})", pin.to_lowercase(), u8::from(*level))
                }
                Action::Toggle { pin, .. } => {
                    let v = format!("pin_{}", pin.to_lowercase());
                    format!("write({v}, not level({v}))")
                }
                Action::Publish { topic, payload, .. } => {
                    format!("publish({}, {})", py_str(topic), py_fill(payload, p))
                }
                Action::Send { to, payload, .. } => format!(
                    "print(\"to {to}:\", {})  # TODO: send over its link",
                    py_str(payload)
                ),
                Action::Value { target, value, .. } => {
                    if p.servos.contains_key(target) {
                        format!("angle_{target}({})", value_text(value))
                    } else {
                        format!("show_{target}({})", py_fill(&value_text(value), p))
                    }
                }
                Action::Log { text } => format!("print({})", py_str(text)),
                Action::Pwm { pin, duty, .. } => {
                    format!("duty(pwm_{}, {})", pin.to_lowercase(), py_number(duty, p))
                }
                Action::Pixels { target, color, .. } => {
                    if p.pixels.contains_key(target) {
                        format!("color_{target}({})", py_str(color))
                    } else {
                        format!(
                            "print({}, {})  # its DIN is not wired to this board",
                            py_str(target),
                            py_str(color)
                        )
                    }
                }
                Action::Step { target, steps, .. } => {
                    if p.steppers.contains_key(target) {
                        format!("step_{target}({steps})")
                    } else {
                        format!(
                            "print({}, {steps})  # IN1…IN4 are not wired to this board",
                            py_str(target)
                        )
                    }
                }
            };
            if a.after_ms() > 0 {
                body.push(format!("later({}, lambda: {line})", a.after_ms()));
            } else {
                body.push(line);
            }
        }
        if body.is_empty() {
            body.push("pass".into());
        }
        for l in body {
            let _ = writeln!(o, "    {l}");
        }
    }

    if p.mqtt {
        let _ = writeln!(o, "\ndef on_message(*args):");
        if micro {
            let _ = writeln!(o, "    topic, msg = args[0].decode(), args[1].decode()");
        } else {
            let _ = writeln!(
                o,
                "    topic, msg = args[-1].topic, args[-1].payload.decode()"
            );
        }
        for r in rules {
            if let Trigger::Mqtt { topic, payload } = &r.when {
                let cond = if payload.is_empty() {
                    format!("topic == {}", py_str(topic))
                } else {
                    format!("topic == {} and msg == {}", py_str(topic), py_str(payload))
                };
                let _ = writeln!(o, "    if {cond}:\n        {}()", fn_name(&r.id));
            }
        }
        let _ = writeln!(o, "    return");
        let _ = writeln!(o, "\ndef connect():\n    global client");
        if micro {
            let _ = writeln!(
                o,
                "    wlan = network.WLAN(network.STA_IF)\n    wlan.active(True)\n    if not wlan.isconnected():\n        wlan.connect(WIFI_SSID, WIFI_PASSWORD)\n        while not wlan.isconnected():\n            time.sleep_ms(200)"
            );
            let _ = writeln!(
                o,
                "    client = MQTTClient(\"boardit-{}\", BROKER)\n    client.set_callback(on_message)\n    client.connect()",
                crate::store::slug(&p.label)
            );
            for t in &p.subscribe {
                let _ = writeln!(o, "    client.subscribe({})", py_str(t));
            }
        } else {
            let _ = writeln!(
                o,
                "    try:\n        client = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2)\n    except AttributeError:\n        client = mqtt.Client()\n    client.on_message = on_message\n    client.connect(BROKER)"
            );
            for t in &p.subscribe {
                let _ = writeln!(o, "    client.subscribe({})", py_str(t));
            }
        }
    }

    // Main loop.
    let _ = writeln!(o, "\n\ndef main():");
    if p.mqtt {
        let _ = writeln!(o, "    connect()");
    }
    let _ = writeln!(o, "    last = {{}}");
    for pin in p.inputs.keys() {
        let _ = writeln!(
            o,
            "    last[{}] = level(pin_{})",
            py_str(pin),
            pin.to_lowercase()
        );
    }
    let now = if micro {
        "time.ticks_ms()"
    } else {
        "time.monotonic() * 1000"
    };
    let _ = writeln!(o, "    every = {{}}\n    sensed = {{}}");
    for r in rules.iter().filter(|r| matches!(r.when, Trigger::Start)) {
        let _ = writeln!(o, "    {}()", fn_name(&r.id));
    }
    let _ = writeln!(o, "    while True:");
    let _ = writeln!(o, "        now = {now}");
    if p.rfid.is_some() {
        let _ = writeln!(
            o,
            "        uid = read_card()\n        fresh = uid is not None and (uid != last.get(\"card\") or now - last.get(\"card_t\", 0) > 2000)\n        if fresh:\n            last[\"card\"], last[\"card_t\"] = uid, now"
        );
    }
    for r in rules {
        match &r.when {
            Trigger::Pin { pin, edge } => {
                let v = format!("pin_{}", pin.to_lowercase());
                let cond = match edge {
                    Edge::Rising => "v == 1",
                    Edge::Falling => "v == 0",
                    Edge::Change => "True",
                };
                let _ = writeln!(
                    o,
                    "        v = level({v})\n        if v != last[{k}]:\n            last[{k}] = v\n            if {cond}:\n                {f}()",
                    k = py_str(pin),
                    f = fn_name(&r.id)
                );
            }
            Trigger::Card { cards, other, .. } if p.rfid.is_some() => {
                let list = cards
                    .iter()
                    .map(|c| py_str(c))
                    .collect::<Vec<_>>()
                    .join(", ");
                let cond = if *other {
                    format!("uid not in [{list}]")
                } else if cards.is_empty() {
                    "True".to_owned()
                } else {
                    format!("uid in [{list}]")
                };
                let _ = writeln!(
                    o,
                    "        if fresh and {cond}:\n            {f}()",
                    f = fn_name(&r.id)
                );
            }
            Trigger::Every { ms } => {
                let since = if micro {
                    format!("time.ticks_diff(now, every.get({}, 0))", py_str(&r.id))
                } else {
                    format!("now - every.get({}, 0)", py_str(&r.id))
                };
                let _ = writeln!(
                    o,
                    "        if {since} >= {ms}:\n            every[{k}] = now\n            {f}()",
                    k = py_str(&r.id),
                    f = fn_name(&r.id)
                );
            }
            Trigger::Sensor {
                quantity,
                above,
                below,
                ..
            } if p.sensors.contains_key(quantity) => {
                let mut c = vec!["x is not None".to_owned()];
                if let Some(a) = above {
                    c.push(format!("x > {a}"));
                }
                if let Some(b) = below {
                    c.push(format!("x < {b}"));
                }
                let _ = writeln!(
                    o,
                    "        x = read_{quantity}()\n        on = {}\n        if on and not sensed.get({k}):\n            {f}()\n        sensed[{k}] = on",
                    c.join(" and "),
                    k = py_str(&r.id),
                    f = fn_name(&r.id)
                );
            }
            _ => {}
        }
    }
    let due = if micro {
        "time.ticks_diff(now, t[0]) >= 0"
    } else {
        "now >= t[0] * 1000"
    };
    let _ = writeln!(
        o,
        "        for t in [t for t in _timers if {due}]:\n            _timers.remove(t)\n            t[1]()"
    );
    if p.mqtt {
        if micro {
            let _ = writeln!(o, "        client.check_msg()");
        } else {
            let _ = writeln!(o, "        client.loop(timeout=0.01)");
        }
    }
    if micro {
        let _ = writeln!(o, "        time.sleep_ms(10)");
    } else {
        let _ = writeln!(o, "        time.sleep(0.01)");
    }
    let _ = writeln!(o, "\n\nmain()");
    o
}

/// Parts read as an analog voltage (ADC).
fn is_analog(part: &str) -> bool {
    matches!(part, "potentiometer" | "ldr" | "mq2" | "mq135")
}

/// A PWM duty or a number in a rule: a number, or a reading such as "{position}".
fn py_number(v: &Value, p: &Plan) -> String {
    match v {
        Value::String(t) => {
            let key = t.trim().trim_start_matches('{').trim_end_matches('}');
            if t.trim().starts_with('{') && p.sensors.contains_key(key) {
                format!("read_{key}() or 0")
            } else {
                format!("float({})", py_fill(t, p))
            }
        }
        v => v.to_string(),
    }
}

fn display_py(o: &mut String, node: &str, d: &Display, micro: bool) {
    let _ = writeln!(o, "\n_screens = {{}}\n\ndef show_{node}(text):");
    let _ = writeln!(o, "    # {}", d.label);
    let body = match (d.part.as_str(), micro) {
        ("oled", false) => format!(
            "    from luma.core.interface.serial import i2c  # pip install luma.oled\n    from luma.core.render import canvas\n    from luma.oled.device import ssd1306\n    if {k} not in _screens:\n        _screens[{k}] = ssd1306(i2c(port=1, address=0x{a:02x}))\n    with canvas(_screens[{k}]) as draw:\n        for i, line in enumerate(str(text).split(\"\\n\")[:5]):\n            draw.text((0, i * 12), line, fill=\"white\")",
            k = py_str(node),
            a = d.addr
        ),
        ("oled", true) => format!(
            "    from ssd1306 import SSD1306_I2C  # once: import mip; mip.install(\"ssd1306\")\n    if {k} not in _screens:\n        _screens[{k}] = SSD1306_I2C(128, 64, I2C(0, scl=Pin({scl}), sda=Pin({sda})), addr=0x{a:02x})\n    s = _screens[{k}]\n    s.fill(0)\n    for i, line in enumerate(str(text).split(\"\\n\")[:6]):\n        s.text(line, 0, i * 10)\n    s.show()",
            k = py_str(node),
            a = d.addr,
            scl = d.scl,
            sda = d.sda
        ),
        _ => format!(
            "    # TODO: draw on {} with its driver (address 0x{:02x}).\n    print({}, text)",
            d.label,
            d.addr,
            py_str(&d.label)
        ),
    };
    let _ = writeln!(o, "{body}");
}

fn sensors_py(o: &mut String, p: &Plan, micro: bool) {
    let i2c = |x: &Sensor| -> String {
        if micro {
            format!(
                "I2C(0, scl=Pin({}), sda=Pin({}))",
                x.pins.get("SCL").cloned().unwrap_or_default(),
                x.pins.get("SDA").cloned().unwrap_or_default()
            )
        } else {
            String::new()
        }
    };
    if p.sensors.values().any(|x| x.via.is_some()) {
        // ADS1115 single shot, ±4.096 V, 128 samples a second.
        let _ = writeln!(o, "\ndef ads_read(addr, ch):");
        if micro {
            let bus = p
                .sensors
                .values()
                .find(|x| x.via.is_some())
                .map(&i2c)
                .unwrap_or_default();
            let _ = writeln!(
                o,
                "    bus = {bus}\n    cfg = 0x8000 | ((4 + ch) << 12) | 0x0200 | 0x0100 | 0x0080 | 0x0003\n    bus.writeto_mem(addr, 1, bytes([cfg >> 8, cfg & 255]))\n    time.sleep_ms(9)\n    b = bus.readfrom_mem(addr, 0, 2)\n    raw = (b[0] << 8) | b[1]"
            );
        } else {
            let _ = writeln!(
                o,
                "    import smbus2  # pip install smbus2\n    bus = smbus2.SMBus(1)\n    cfg = 0x8000 | ((4 + ch) << 12) | 0x0200 | 0x0100 | 0x0080 | 0x0003\n    bus.write_i2c_block_data(addr, 1, [cfg >> 8, cfg & 255])\n    time.sleep(0.009)\n    b = bus.read_i2c_block_data(addr, 0, 2)\n    raw = (b[0] << 8) | b[1]"
            );
        }
        let _ = writeln!(
            o,
            "    if raw & 0x8000:\n        raw -= 0x10000\n    return raw * 4.096 / 32768  # volts"
        );
    }
    for (q, x) in &p.sensors {
        let _ = writeln!(o, "\ndef read_{q}():");
        let _ = writeln!(o, "    # {}", x.label);
        let (lo, hi) = x.range;
        let pin = |id: &str| x.pins.get(id).cloned().unwrap_or_else(|| x.pin.clone());
        let body = if let Some((ch, addr)) = x.via {
            format!(
                "    v = ads_read(0x{addr:02x}, {ch})\n    # rough: 0…3.3 V maps to {lo}…{hi}; calibrate for your module\n    return round({lo} + ({hi} - {lo}) * max(0, min(1, v / 3.3)), 1)"
            )
        } else {
            match (x.part.as_str(), micro) {
                ("bme280", false) => format!(
                    "    import smbus2, bme280  # pip install RPi.bme280\n    bus = smbus2.SMBus(1)\n    cal = bme280.load_calibration_params(bus, 0x{a:02x})\n    d = bme280.sample(bus, 0x{a:02x}, cal)\n    return round(d.{}, 1)",
                    match q.as_str() {
                        "humidity" => "humidity",
                        "pressure" => "pressure",
                        _ => "temperature",
                    },
                    a = x.addr
                ),
                ("ds18b20", false) => "    import glob\n    for f in glob.glob('/sys/bus/w1/devices/28-*/w1_slave'):\n        t = open(f).read().split('t=')[-1]\n        return round(int(t) / 1000, 1)\n    return None".into(),
                ("dht22", true) => format!(
                    "    import dht\n    d = dht.DHT22(Pin({}))\n    d.measure()\n    return d.{}()",
                    x.pin,
                    if q == "humidity" { "humidity" } else { "temperature" }
                ),
                ("ds18b20", true) => format!(
                    "    import onewire, ds18x20\n    ds = ds18x20.DS18X20(onewire.OneWire(Pin({})))\n    roms = ds.scan()\n    if not roms:\n        return None\n    ds.convert_temp()\n    time.sleep_ms(750)\n    return ds.read_temp(roms[0])",
                    x.pin
                ),
                (a, true) if is_analog(a) => format!(
                    "    adc = ADC(Pin({}))\n    if hasattr(adc, \"atten\"):\n        adc.atten(ADC.ATTN_11DB)  # ESP32: the whole 0…3.3 V range\n    # rough: maps the reading to {lo}…{hi}; calibrate for your module\n    return round({lo} + ({hi} - {lo}) * adc.read_u16() / 65535, 1)",
                    x.pin
                ),
                ("hcsr04" | "rcwl1601", true) => format!(
                    "    import machine\n    trig, echo = Pin({}, Pin.OUT), Pin({}, Pin.IN)\n    trig.value(0)\n    time.sleep_us(2)\n    trig.value(1)\n    time.sleep_us(10)\n    trig.value(0)\n    t = machine.time_pulse_us(echo, 1, 30000)\n    return None if t < 0 else round(t / 58, 1)  # cm",
                    pin("TRIG"),
                    pin("ECHO")
                ),
                ("hcsr04" | "rcwl1601", false) => format!(
                    "    from gpiozero import DistanceSensor\n    global _distance\n    try:\n        _distance\n    except NameError:\n        _distance = DistanceSensor(echo={}, trigger={}, max_distance=4)\n    return round(_distance.distance * 100, 1)  # cm",
                    pin("ECHO"),
                    pin("TRIG")
                ),
                ("hx711", _) => {
                    let (setup, sleep_tick) = if micro {
                        (
                            format!("dt, sck = Pin({}, Pin.IN), Pin({}, Pin.OUT, value=0)", pin("DT"), pin("SCK")),
                            "time.sleep_ms(10)",
                        )
                    } else {
                        (
                            format!("from gpiozero import DigitalInputDevice, DigitalOutputDevice\n    dt, sck = DigitalInputDevice({}), DigitalOutputDevice({})", pin("DT"), pin("SCK")),
                            "time.sleep(0.01)",
                        )
                    };
                    let (hi_, lo_, rd) = if micro {
                        ("sck.value(1)", "sck.value(0)", "dt.value()")
                    } else {
                        ("sck.on()", "sck.off()", "dt.value")
                    };
                    format!(
                        "    OFFSET = 0       # TODO: the reading with nothing on the scale\n    SCALE = 420.0    # TODO: (reading with a known weight - OFFSET) / grams\n    {setup}\n    for _ in range(50):\n        if not {rd}:\n            break\n        {sleep_tick}\n    else:\n        return None\n    v = 0\n    for _ in range(24):\n        {hi_}\n        {lo_}\n        v = (v << 1) | {rd}\n    {hi_}\n    {lo_}  # 25th pulse: channel A, gain 128\n    if v & 0x800000:\n        v -= 0x1000000\n    return round((v - OFFSET) / SCALE, 1)  # grams"
                    )
                }
                ("ina219", _) => {
                    let (open, read) = if micro {
                        (
                            format!("    bus = {}", i2c(x)),
                            format!("b = bus.readfrom_mem(0x{:02x}, reg, 2)\n        return (b[0] << 8) | b[1]", x.addr),
                        )
                    } else {
                        (
                            "    import smbus2  # pip install smbus2\n    bus = smbus2.SMBus(1)".to_owned(),
                            format!("b = bus.read_i2c_block_data(0x{:02x}, reg, 2)\n        return (b[0] << 8) | b[1]", x.addr),
                        )
                    };
                    let tail = if q == "voltage" {
                        "    return round((reg16(0x02) >> 3) * 0.004, 2)  # bus volts, 4 mV a step".to_owned()
                    } else {
                        "    v = reg16(0x01)  # shunt, 10 µV a step\n    if v & 0x8000:\n        v -= 0x10000\n    return round(v * 0.01e-3 / 0.1 * 1000, 1)  # mA through the 0.1 Ω shunt".to_owned()
                    };
                    format!("{open}\n    def reg16(reg):\n        {read}\n{tail}")
                }
                (a, false) if is_analog(a) => {
                    "    # A Raspberry Pi has no analog inputs: wire this through an ADS1115.\n    return None"
                        .to_owned()
                }
                _ => format!(
                    "    # TODO: read {q} from {} with its driver.\n    return None",
                    x.label
                ),
            }
        };
        let _ = writeln!(o, "{body}");
    }
}

fn arduino(p: &Plan, rules: &[crate::model::Rule]) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "// {} — {}", p.name, p.label);
    let _ = writeln!(
        o,
        "// Generated by BoardIt from the System canvas: pins come from the wiring."
    );
    if !p.servos.is_empty() {
        let _ = writeln!(o, "#include <Servo.h>");
    }
    if p.mqtt {
        let _ = writeln!(
            o,
            "// TODO: this board has no network; MQTT parts of the rules are left as comments."
        );
    }
    let _ = writeln!(o);
    for (pin, (_, what, _)) in &p.inputs {
        let _ = writeln!(o, "const int PIN_{pin} = {pin};  // {what}");
    }
    for (pin, (_, what)) in &p.outputs {
        if !p.inputs.contains_key(pin) {
            let _ = writeln!(o, "const int PIN_{pin} = {pin};  // {what}");
        }
    }
    for (pin, (_, what)) in &p.pwms {
        if !p.inputs.contains_key(pin) && !p.outputs.contains_key(pin) {
            let _ = writeln!(o, "const int PIN_{pin} = {pin};  // {what} (PWM)");
        }
    }
    for node in p.servos.keys() {
        let _ = writeln!(o, "Servo servo_{node};");
    }
    let _ = writeln!(
        o,
        "\nstruct Timer {{ unsigned long at; void (*fn)(); }};\nTimer timers[16];\nint ntimers = 0;\nvoid later(unsigned long ms, void (*fn)()) {{ if (ntimers < 16) timers[ntimers++] = {{ millis() + ms, fn }}; }}"
    );
    let mut lambdas = String::new();
    for r in rules {
        let mut body = String::new();
        for (i, a) in r.then.iter().enumerate() {
            let line = match a {
                Action::Set { pin, level, .. } => format!(
                    "digitalWrite(PIN_{pin}, {});",
                    if *level { "HIGH" } else { "LOW" }
                ),
                Action::Toggle { pin, .. } => {
                    format!("digitalWrite(PIN_{pin}, !digitalRead(PIN_{pin}));")
                }
                Action::Publish { topic, payload, .. } => format!("// MQTT {topic}: {payload}"),
                Action::Send { to, payload, .. } => {
                    format!("Serial.println(\"to {to}: {payload}\");")
                }
                Action::Value { target, value, .. } => {
                    if p.servos.contains_key(target) {
                        format!("servo_{target}.write({});", value_text(value))
                    } else {
                        format!(
                            "Serial.println(\"{}\");  // TODO: show on {target}",
                            value_text(value).replace('"', "'")
                        )
                    }
                }
                Action::Log { text } => format!("Serial.println(\"{}\");", text.replace('"', "'")),
                Action::Pwm { pin, duty, .. } => {
                    format!("analogWrite(PIN_{pin}, {} * 255 / 100);", value_text(duty))
                }
                Action::Pixels { target, color, .. } => {
                    format!("// TODO: {target} colour {color} (Adafruit_NeoPixel)")
                }
                Action::Step { target, steps, .. } => {
                    format!("// TODO: {target} {steps} steps (Stepper library)")
                }
            };
            if a.after_ms() > 0 {
                let f = format!("{}_later{i}", fn_name(&r.id));
                let _ = writeln!(lambdas, "void {f}() {{ {line} }}");
                let _ = writeln!(body, "  later({}, {f});", a.after_ms());
            } else {
                let _ = writeln!(body, "  {line}");
            }
        }
        let _ = writeln!(
            o,
            "\n{lambdas}void {}() {{  // {}\n{body}}}",
            fn_name(&r.id),
            r.name
        );
        lambdas.clear();
    }
    let _ = writeln!(
        o,
        "\nint last[32];\nunsigned long every[16];\n\nvoid setup() {{\n  Serial.begin(115200);"
    );
    for (pin, (_, _, pull)) in &p.inputs {
        let _ = writeln!(
            o,
            "  pinMode(PIN_{pin}, {});",
            if *pull { "INPUT_PULLUP" } else { "INPUT" }
        );
    }
    for pin in p.outputs.keys() {
        if !p.inputs.contains_key(pin) {
            let _ = writeln!(o, "  pinMode(PIN_{pin}, OUTPUT);");
        }
    }
    for pin in p.pwms.keys() {
        if !p.inputs.contains_key(pin) && !p.outputs.contains_key(pin) {
            let _ = writeln!(o, "  pinMode(PIN_{pin}, OUTPUT);");
        }
    }
    for (node, num) in &p.servos {
        let _ = writeln!(o, "  servo_{node}.attach({num});");
    }
    for (i, pin) in p.inputs.keys().enumerate() {
        let _ = writeln!(o, "  last[{i}] = digitalRead(PIN_{pin});");
    }
    for r in rules.iter().filter(|r| matches!(r.when, Trigger::Start)) {
        let _ = writeln!(o, "  {}();", fn_name(&r.id));
    }
    let _ = writeln!(
        o,
        "}}\n\nvoid loop() {{\n  unsigned long now = millis();\n  int v;"
    );
    let input_index: BTreeMap<&String, usize> =
        p.inputs.keys().enumerate().map(|(i, k)| (k, i)).collect();
    for (ri, r) in rules.iter().enumerate() {
        match &r.when {
            Trigger::Pin { pin, edge } => {
                let i = input_index.get(pin).copied().unwrap_or(0);
                let cond = match edge {
                    Edge::Rising => "v == HIGH",
                    Edge::Falling => "v == LOW",
                    Edge::Change => "true",
                };
                let _ = writeln!(
                    o,
                    "  v = digitalRead(PIN_{pin});\n  if (v != last[{i}]) {{ last[{i}] = v; if ({cond}) {}(); }}",
                    fn_name(&r.id)
                );
            }
            Trigger::Every { ms } => {
                let _ = writeln!(
                    o,
                    "  if (now - every[{ri}] >= {ms}UL) {{ every[{ri}] = now; {}(); }}",
                    fn_name(&r.id)
                );
            }
            Trigger::Mqtt { topic, .. } => {
                let _ = writeln!(
                    o,
                    "  // MQTT {topic} → {}(): this board has no network",
                    fn_name(&r.id)
                );
            }
            Trigger::Sensor { quantity, .. } => {
                let _ = writeln!(
                    o,
                    "  // TODO: read {quantity} and call {}() when it crosses the limit",
                    fn_name(&r.id)
                );
            }
            _ => {}
        }
    }
    let _ = writeln!(
        o,
        "  for (int i = 0; i < ntimers; i++) {{\n    if ((long)(now - timers[i].at) >= 0) {{ void (*f)() = timers[i].fn; timers[i] = timers[--ntimers]; i--; f(); }}\n  }}\n  delay(10);\n}}"
    );
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::builtin;

    #[test]
    fn smart_relay_programs() {
        let s = crate::templates::get("smart-relay").unwrap();
        let all = generate_all(&s, &builtin());
        assert_eq!(all.len(), 2);
        let pi = all.iter().find(|p| p.node == "n1").unwrap();
        assert_eq!(pi.lang, "python");
        assert!(
            pi.code.contains("DigitalInputDevice(17, pull_up=True)"),
            "{}",
            pi.code
        );
        assert!(pi.code.contains("publish(\"home/relay\", \"toggle\")"));
        assert!(pi.code.contains("BROKER = \"mqtt.local\""));
        let esp = all.iter().find(|p| p.node == "n2").unwrap();
        assert_eq!(esp.file, "main.py");
        assert!(
            esp.code.contains("Pin(26, Pin.OUT, value=0)"),
            "{}",
            esp.code
        );
        assert!(esp.code.contains("client.subscribe(\"home/relay\")"));
        assert!(esp.code.contains("WIFI_PASSWORD = \"\""));
    }

    #[test]
    fn weather_reads_the_bme280_and_delays_work() {
        let s = crate::templates::get("weather-station").unwrap();
        let pi = generate(&s, &builtin(), "n1").unwrap();
        assert!(
            pi.code.contains("bme280.sample(bus, 0x76, cal)"),
            "{}",
            pi.code
        );
        assert!(pi.code.contains("str(read_temperature())"));
        let w = crate::templates::get("watering").unwrap();
        let esp = generate(&w, &builtin(), "n1").unwrap();
        assert!(
            esp.code
                .contains("later(5000, lambda: write(pin_gpio25, 0))"),
            "{}",
            esp.code
        );
        assert!(generate(&w, &builtin(), "n2").is_err());
    }

    #[test]
    fn arduino_sketch() {
        let mut s = crate::templates::get("alarm").unwrap();
        s.nodes[0].part = "arduino-uno".into();
        for w in &mut s.wires {
            for e in [&mut w.a, &mut w.b] {
                if e.node == "n1" {
                    e.pin = match e.pin.as_str() {
                        "GPIO4" => "D2".into(),
                        "GPIO27" => "D7".into(),
                        p if p.starts_with("GND") => "GND".into(),
                        _ => "5V".into(),
                    };
                }
            }
        }
        for r in &mut s.rules {
            if let Trigger::Pin { pin, .. } = &mut r.when {
                *pin = "D2".into();
            }
            for a in &mut r.then {
                if let Action::Set { pin, .. } = a {
                    *pin = "D7".into();
                }
            }
        }
        let code = generate(&s, &builtin(), "n1").unwrap().code;
        assert!(code.contains("pinMode(PIN_D2, INPUT);"), "{code}");
        assert!(code.contains("later(10000,"));
    }

    #[test]
    fn a_hand_edit_wins_and_says_when_the_canvas_moved_on() {
        let mut s = crate::templates::get("smart-relay").unwrap();
        let first = generate_all(&s, &builtin());
        let node = first[0].node.clone();
        s.code.insert(
            node.clone(),
            crate::model::CodeEdit {
                text: "print('mine')\n".into(),
                base: first[0].generated.clone(),
            },
        );
        let p = generate_all(&s, &builtin()).remove(0);
        assert!(p.edited && !p.stale);
        assert_eq!(p.code, "print('mine')\n");
        assert_eq!(p.generated, first[0].generated);
        // A rule changes: the generated program is no longer the one the edit started from.
        s.rules.clear();
        let p = generate_all(&s, &builtin()).remove(0);
        assert!(p.edited && p.stale, "{}", p.generated);
        // The file keeps the edit.
        let back = System::from_json(&s.to_json()).unwrap();
        assert_eq!(back.code[&node].text, "print('mine')\n");
    }
}
