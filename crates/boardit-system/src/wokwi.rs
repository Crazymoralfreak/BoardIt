//! Wokwi projects (`diagram.json`): open one as a system, and save a controller with its parts
//! as one, to run the real firmware in Wokwi's simulator.
//!
//! The format is the one on docs.wokwi.com/diagram-format: `parts` (`type`, `id`, `left`, `top`,
//! `rotate`, `attrs`) and `connections` (`["part:pin", "part:pin", colour, hints]`). Pin names
//! were taken from the `@wokwi/elements` package the canvas draws with; parts and boards whose
//! pins could not be checked there are not mapped and are reported as left out.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::codegen;
use crate::model::{CodeEdit, End, FORMAT, Node, System, Wire};
use crate::parts::{self, PartDef};

/// One of our parts and the Wokwi part it is: our pin → Wokwi pin.
struct Map {
    part: &'static str,
    kind: &'static str,
    attrs: &'static [(&'static str, &'static str)],
    pins: &'static [(&'static str, &'static str)],
}

const PARTS: &[Map] = &[
    Map {
        part: "led",
        kind: "wokwi-led",
        attrs: &[],
        pins: &[("SIG", "A"), ("GND", "C")],
    },
    Map {
        part: "button",
        kind: "wokwi-pushbutton",
        attrs: &[],
        pins: &[("SIG", "1.l"), ("GND", "2.l")],
    },
    Map {
        part: "buzzer",
        kind: "wokwi-buzzer",
        attrs: &[],
        pins: &[("SIG", "2"), ("GND", "1")],
    },
    Map {
        part: "servo",
        kind: "wokwi-servo",
        attrs: &[],
        pins: &[("VCC", "V+"), ("GND", "GND"), ("SIG", "PWM")],
    },
    Map {
        part: "pir",
        kind: "wokwi-pir-motion-sensor",
        attrs: &[],
        pins: &[("VCC", "VCC"), ("OUT", "OUT"), ("GND", "GND")],
    },
    Map {
        part: "dht22",
        kind: "wokwi-dht22",
        attrs: &[],
        pins: &[("VCC", "VCC"), ("DATA", "SDA"), ("GND", "GND")],
    },
    Map {
        part: "hcsr04",
        kind: "wokwi-hc-sr04",
        attrs: &[],
        pins: &[
            ("VCC", "VCC"),
            ("TRIG", "TRIG"),
            ("ECHO", "ECHO"),
            ("GND", "GND"),
        ],
    },
    Map {
        part: "lcd1602",
        kind: "wokwi-lcd1602",
        attrs: &[("pins", "i2c")],
        pins: &[
            ("VCC", "VCC"),
            ("GND", "GND"),
            ("SDA", "SDA"),
            ("SCL", "SCL"),
        ],
    },
    Map {
        part: "lcd2004",
        kind: "wokwi-lcd2004",
        attrs: &[("pins", "i2c")],
        pins: &[
            ("VCC", "VCC"),
            ("GND", "GND"),
            ("SDA", "SDA"),
            ("SCL", "SCL"),
        ],
    },
    Map {
        part: "potentiometer",
        kind: "wokwi-potentiometer",
        attrs: &[],
        pins: &[("VCC", "VCC"), ("SIG", "SIG"), ("GND", "GND")],
    },
    Map {
        part: "ldr",
        kind: "wokwi-photoresistor-sensor",
        attrs: &[],
        pins: &[("VCC", "VCC"), ("GND", "GND"), ("DO", "DO"), ("AO", "AO")],
    },
    Map {
        part: "mq2",
        kind: "wokwi-gas-sensor",
        attrs: &[],
        pins: &[
            ("AO", "AOUT"),
            ("DO", "DOUT"),
            ("GND", "GND"),
            ("VCC", "VCC"),
        ],
    },
    Map {
        part: "hx711",
        kind: "wokwi-hx711",
        attrs: &[],
        pins: &[("VCC", "VCC"), ("DT", "DT"), ("SCK", "SCK"), ("GND", "GND")],
    },
    // Second matches: exported as the same Wokwi part, opened as the first one above.
    Map {
        part: "rcwl1601",
        kind: "wokwi-hc-sr04",
        attrs: &[],
        pins: &[
            ("VCC", "VCC"),
            ("TRIG", "TRIG"),
            ("ECHO", "ECHO"),
            ("GND", "GND"),
        ],
    },
    Map {
        part: "mq135",
        kind: "wokwi-gas-sensor",
        attrs: &[],
        pins: &[
            ("AO", "AOUT"),
            ("DO", "DOUT"),
            ("GND", "GND"),
            ("VCC", "VCC"),
        ],
    },
];

/// Controllers Wokwi can run: our part, its Wokwi board and the file the program goes in.
const BOARDS: &[(&str, &str, &str)] = &[
    ("esp32-devkitc", "wokwi-esp32-devkit-v1", "main.py"),
    ("arduino-uno", "wokwi-arduino-uno", "sketch.ino"),
];

/// ESP32 GPIOs that the DevKit V1 brings out as `D<n>`.
const ESP_D: &[u8] = &[
    2, 4, 5, 12, 13, 14, 15, 18, 19, 21, 22, 23, 25, 26, 27, 32, 33, 34, 35,
];

/// Our board pin → Wokwi board pin.
fn board_pin(part: &str, pin: &str) -> Option<String> {
    match part {
        "esp32-devkitc" => {
            let fixed = match pin {
                "GPIO36" => Some("VP"),
                "GPIO39" => Some("VN"),
                "GPIO1" => Some("TX0"),
                "GPIO3" => Some("RX0"),
                "GPIO16" => Some("RX2"),
                "GPIO17" => Some("TX2"),
                "3V3" => Some("3V3"),
                "5V" => Some("VIN"),
                "GND" | "GND-3" => Some("GND.1"),
                "GND-2" => Some("GND.2"),
                _ => None,
            };
            if let Some(p) = fixed {
                return Some(p.to_owned());
            }
            let n: u8 = pin.strip_prefix("GPIO")?.parse().ok()?;
            ESP_D.contains(&n).then(|| format!("D{n}"))
        }
        "arduino-uno" => match pin {
            "3V3" => Some("3.3V".into()),
            "5V" => Some("5V".into()),
            "GND" => Some("GND.1".into()),
            "GND-2" => Some("GND.2".into()),
            "GND-3" => Some("GND.3".into()),
            _ if pin.starts_with('A') => Some(pin.to_owned()),
            _ => pin.strip_prefix('D').map(str::to_owned),
        },
        _ => None,
    }
}

/// Wokwi board pin → our board pin.
fn board_pin_back(part: &str, pin: &str) -> Option<String> {
    match part {
        "esp32-devkitc" => {
            let fixed = match pin {
                "VP" => Some("GPIO36"),
                "VN" => Some("GPIO39"),
                "TX0" | "TX" => Some("GPIO1"),
                "RX0" | "RX" => Some("GPIO3"),
                "RX2" => Some("GPIO16"),
                "TX2" => Some("GPIO17"),
                "3V3" => Some("3V3"),
                "VIN" | "5V" => Some("5V"),
                "GND.1" | "GND.3" => Some("GND"),
                "GND.2" => Some("GND-2"),
                _ => None,
            };
            if let Some(p) = fixed {
                return Some(p.to_owned());
            }
            // "D13" on the DevKit V1, "13" on the official DevKitC.
            let n: u8 = pin.strip_prefix('D').unwrap_or(pin).parse().ok()?;
            Some(format!("GPIO{n}"))
        }
        "arduino-uno" => match pin {
            "3.3V" => Some("3V3".into()),
            "5V" => Some("5V".into()),
            "GND.1" => Some("GND".into()),
            "GND.2" => Some("GND-2".into()),
            "GND.3" => Some("GND-3".into()),
            "A4.2" => Some("A4".into()),
            "A5.2" => Some("A5".into()),
            _ if pin.starts_with('A') => Some(pin.to_owned()),
            _ => pin.parse::<u8>().ok().map(|n| format!("D{n}")),
        },
        _ => None,
    }
}

fn wokwi_pin(part: &str, pin: &str) -> Option<String> {
    if let Some(m) = PARTS.iter().find(|m| m.part == part) {
        return m
            .pins
            .iter()
            .find(|(a, _)| *a == pin)
            .map(|(_, b)| (*b).to_owned());
    }
    board_pin(part, pin)
}

/// What a save to Wokwi wrote, and what it had to leave out.
#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    /// File name → contents: `diagram.json` and the program.
    pub files: BTreeMap<String, String>,
    /// Labels of parts Wokwi has no match for (power supplies, relays, other boards…).
    pub skipped: Vec<String>,
    /// Wires left out because one end is on a left-out part or pin.
    pub skipped_wires: usize,
}

/// Controllers of a system that can go to Wokwi.
pub fn controllers(sys: &System) -> Vec<&Node> {
    sys.nodes
        .iter()
        .filter(|n| BOARDS.iter().any(|b| b.0 == n.part))
        .collect()
}

/// A Wokwi project of one controller and every part Wokwi can draw.
pub fn export(sys: &System, lib: &[PartDef], node: &str) -> Result<Export, String> {
    let ctl = sys
        .nodes
        .iter()
        .find(|n| n.id == node)
        .ok_or("no such node")?;
    let (_, board, file) = BOARDS.iter().find(|b| b.0 == ctl.part).ok_or_else(|| {
        format!(
            "{}: Wokwi runs only an ESP32 DevKit or an Arduino Uno",
            ctl.label
        )
    })?;
    let mut out = Export::default();
    let mut parts = vec![json!({
        "type": board, "id": ctl.id, "top": ctl.y, "left": ctl.x, "attrs": {}
    })];
    let mut kept = BTreeSet::from([ctl.id.as_str()]);
    for n in &sys.nodes {
        if n.id == ctl.id {
            continue;
        }
        let Some(m) = PARTS.iter().find(|m| m.part == n.part) else {
            out.skipped.push(n.label.clone());
            continue;
        };
        let attrs: serde_json::Map<String, Value> = m
            .attrs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Value::from(*v)))
            .collect();
        let mut p = json!({ "type": m.kind, "id": n.id, "top": n.y, "left": n.x, "attrs": attrs });
        if n.rot != 0 {
            p["rotate"] = n.rot.into();
        }
        parts.push(p);
        kept.insert(n.id.as_str());
    }
    let part_of = |id: &str| {
        sys.nodes
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.part.as_str())
    };
    let mut connections = Vec::new();
    for w in &sys.wires {
        let end = |e: &End| -> Option<String> {
            if !kept.contains(e.node.as_str()) {
                return None;
            }
            Some(format!(
                "{}:{}",
                e.node,
                wokwi_pin(part_of(&e.node)?, &e.pin)?
            ))
        };
        match (end(&w.a), end(&w.b)) {
            (Some(a), Some(b)) => {
                let color = w.color.clone().unwrap_or_else(|| "green".into());
                connections.push(json!([a, b, color, []]));
            }
            _ => out.skipped_wires += 1,
        }
    }
    let diagram = json!({
        "version": 1,
        "author": "BoardIt",
        "editor": "wokwi",
        "parts": parts,
        "connections": connections,
    });
    out.files.insert(
        "diagram.json".into(),
        serde_json::to_string_pretty(&diagram).map_err(|e| e.to_string())?,
    );
    let program = codegen::generate(sys, lib, &ctl.id)?;
    out.files.insert((*file).into(), program.code);
    Ok(out)
}

/// A Wokwi project opened as a system, with what could not be brought over.
#[derive(Clone, Debug, Default)]
pub struct Import {
    pub system: System,
    /// Wokwi part types with no match here, once each.
    pub unknown: Vec<String>,
    /// Connections left out: to an unknown part, an unknown pin or the serial monitor.
    pub skipped_wires: usize,
}

/// Open a Wokwi `diagram.json`. `program` is the sketch or `main.py` next to it, kept as the
/// controller's own code.
pub fn import(
    name: &str,
    diagram: &str,
    program: Option<&str>,
    lib: &[PartDef],
) -> Result<Import, String> {
    let v: Value = serde_json::from_str(diagram).map_err(|e| format!("diagram.json: {e}"))?;
    let list = v["parts"].as_array().ok_or("diagram.json: no \"parts\"")?;
    let mut out = Import {
        system: System {
            format: FORMAT,
            name: name.to_owned(),
            ..System::default()
        },
        ..Import::default()
    };
    // Wokwi id → (our node id, our part).
    let mut ids: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
    for p in list {
        let kind = p["type"].as_str().unwrap_or_default();
        let wid = p["id"].as_str().unwrap_or_default();
        let ours = PARTS
            .iter()
            .find(|m| m.kind == kind)
            .map(|m| m.part)
            .or_else(|| board_for(kind));
        let Some(part) = ours.filter(|id| parts::find(lib, id).is_some()) else {
            if !out.unknown.iter().any(|k| k == kind) {
                out.unknown.push(kind.to_owned());
            }
            continue;
        };
        let id = format!("n{}", ids.len() + 1);
        let rot = p["rotate"].as_f64().unwrap_or(0.0).rem_euclid(360.0);
        out.system.nodes.push(Node {
            id: id.clone(),
            part: part.to_owned(),
            label: wid.to_owned(),
            x: p["left"].as_f64().unwrap_or(0.0),
            y: p["top"].as_f64().unwrap_or(0.0),
            rot: ((rot / 90.0).round() as u16 % 4) * 90,
            props: BTreeMap::new(),
            binding: None,
        });
        ids.insert(wid.to_owned(), (id, part));
    }
    let end = |s: &str| -> Option<End> {
        let (wid, pin) = s.split_once(':')?;
        let (id, part) = ids.get(wid)?;
        let pin = match PARTS.iter().find(|m| m.part == *part) {
            Some(m) => m
                .pins
                .iter()
                .find(|(_, w)| *w == pin)
                .map(|(o, _)| (*o).to_owned())?,
            None => board_pin_back(part, pin)?,
        };
        Some(End {
            node: id.clone(),
            pin,
        })
    };
    for c in v["connections"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let a = c[0].as_str().and_then(end);
        let b = c[1].as_str().and_then(end);
        let (Some(a), Some(b)) = (a, b) else {
            out.skipped_wires += 1;
            continue;
        };
        let color = c[2].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        out.system.wires.push(Wire {
            id: format!("w{}", out.system.wires.len() + 1),
            a,
            b,
            points: Vec::new(),
            color,
            plug: false,
        });
    }
    if let (Some(text), Some(ctl)) = (
        program,
        controllers(&out.system).first().map(|n| n.id.clone()),
    ) {
        let base = codegen::generate(&out.system, lib, &ctl)
            .map(|p| p.generated)
            .unwrap_or_default();
        out.system.code.insert(
            ctl,
            CodeEdit {
                text: text.to_owned(),
                base,
            },
        );
    }
    Ok(out)
}

fn board_for(kind: &str) -> Option<&'static str> {
    match kind {
        "wokwi-esp32-devkit-v1" | "board-esp32-devkit-c-v4" => Some("esp32-devkitc"),
        "wokwi-arduino-uno" => Some("arduino-uno"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_round_trip() {
        for m in PARTS {
            for (ours, _) in m.pins {
                assert!(wokwi_pin(m.part, ours).is_some(), "{} {ours}", m.part);
            }
        }
        for p in ["GPIO13", "GPIO36", "GPIO1", "GND-2", "5V", "3V3"] {
            let w = board_pin("esp32-devkitc", p).unwrap();
            assert_eq!(board_pin_back("esp32-devkitc", &w).as_deref(), Some(p));
        }
        for p in ["D13", "D0", "A4", "3V3", "GND-3"] {
            let w = board_pin("arduino-uno", p).unwrap();
            assert_eq!(board_pin_back("arduino-uno", &w).as_deref(), Some(p));
        }
        assert_eq!(board_pin("esp32-devkitc", "GPIO6"), None);
    }

    #[test]
    fn mapped_pins_exist_in_the_library() {
        let lib = parts::builtin();
        for m in PARTS {
            let def = parts::find(&lib, m.part).unwrap_or_else(|| panic!("{}", m.part));
            for (ours, _) in m.pins {
                assert!(def.pin(ours).is_some(), "{} {ours}", m.part);
            }
            assert_eq!(m.pins.len(), def.pins.len(), "{}: every pin mapped", m.part);
        }
        for (part, _, _) in BOARDS {
            let def = parts::find(&lib, part).unwrap();
            let lost: Vec<_> = def
                .pins
                .iter()
                .filter(|p| board_pin(part, &p.id).is_none())
                .map(|p| &p.id)
                .collect();
            assert!(lost.len() <= 7, "{part}: {lost:?}");
        }
    }
}
