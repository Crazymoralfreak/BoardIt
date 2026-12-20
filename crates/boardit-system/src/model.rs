//! A system as saved: nodes (parts placed on the canvas), wires between pins, links
//! between nodes, and the rules the controllers run.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 2: parts are drawn at their real size; a layout saved as format 1 is rearranged when opened.
pub const FORMAT: u32 = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct System {
    #[serde(default = "format")]
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub links: Vec<Link>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Code the user changed by hand, by controller node id. Format 3.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code: BTreeMap<String, CodeEdit>,
    /// How the emulation starts: the hour of the day and the sensor scenarios. Format 3.
    #[serde(default, skip_serializing_if = "SimSetup::is_empty")]
    pub sim: SimSetup,
    /// Wires the user ticked off in the step-by-step assembly. Format 3.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub built: BTreeSet<String>,
    /// How each board node's program was last started on deploy: copy, run or service.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub deploy: BTreeMap<String, String>,
    /// Pre-power checklist items the user ticked off.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub checked: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SimSetup {
    /// Hour of the day at the start, for rules that only run at some hours (12 when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_hour: Option<f64>,
    /// Sensor readings over time: node id → quantity → scenario.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scenarios: BTreeMap<String, BTreeMap<String, Scenario>>,
}

impl SimSetup {
    pub fn is_empty(&self) -> bool {
        self.start_hour.is_none() && self.scenarios.is_empty()
    }
}

/// How a sensor reading changes in the emulation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Scenario {
    /// From `from` to `to` in a straight line over `ms`, then stays.
    Line { from: f64, to: f64, ms: u64 },
    /// A day: lowest (`from`) at the start, highest (`to`) half a period later.
    Day {
        from: f64,
        to: f64,
        #[serde(default = "day_ms")]
        ms: u64,
    },
    /// Square steps: `from` for `ms`, then `to` for `ms`, and so on.
    Steps { from: f64, to: f64, ms: u64 },
    /// Wanders around `from` by up to `to`, a new value every `ms`.
    Noise { from: f64, to: f64, ms: u64 },
    /// Straight lines between points: [time in ms, value].
    Points { points: Vec<(u64, f64)> },
}

fn day_ms() -> u64 {
    86_400_000
}

impl Scenario {
    /// The reading at `t` ms after the start.
    pub fn at(&self, t: u64) -> f64 {
        match *self {
            Scenario::Line { from, to, ms } => {
                if ms == 0 || t >= ms {
                    to
                } else {
                    from + (to - from) * t as f64 / ms as f64
                }
            }
            Scenario::Day { from, to, ms } => {
                let ph = (t % ms.max(1)) as f64 / ms.max(1) as f64;
                let mid = (from + to) / 2.0;
                mid - (to - from) / 2.0 * (ph * std::f64::consts::TAU).cos()
            }
            Scenario::Steps { from, to, ms } => {
                if (t / ms.max(1)).is_multiple_of(2) {
                    from
                } else {
                    to
                }
            }
            Scenario::Noise { from, to, ms } => {
                // The same wander every run: a hash of the step number.
                let k = t / ms.max(1);
                let mut x = k.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
                x ^= x >> 29;
                x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
                x ^= x >> 32;
                let u = (x % 10_000) as f64 / 10_000.0 * 2.0 - 1.0;
                from + to * u
            }
            Scenario::Points { ref points } => {
                let Some(first) = points.first() else {
                    return 0.0;
                };
                if t <= first.0 {
                    return first.1;
                }
                for w in points.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if t <= b.0 {
                        let span = (b.0 - a.0).max(1) as f64;
                        return a.1 + (b.1 - a.1) * (t - a.0) as f64 / span;
                    }
                }
                points.last().map_or(0.0, |p| p.1)
            }
        }
    }
}

/// A controller's program as the user edited it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodeEdit {
    pub text: String,
    /// The generated program the edit started from: when the canvas makes a different one,
    /// the user is told that the wiring or the rules changed since.
    #[serde(default)]
    pub base: String,
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

fn format() -> u32 {
    FORMAT
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    /// Part id from the library: "rpi5", "esp32-devkitc", "led"…
    pub part: String,
    pub label: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    /// Turned clockwise on the layout view: 0, 90, 180 or 270 degrees.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rot: u16,
    /// Part settings: `activeLow` of a relay, a sensor's start values…
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Value>,
    /// A real board this node stands for: a saved BoardIt profile or an ESP serial port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<Binding>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Binding {
    Profile {
        id: String,
    },
    /// A microcontroller on a serial port of this computer (ESP32, Pico, Arduino Uno).
    EspPort {
        port: String,
        /// A saved ESP (its MAC): the port is the one that board is on now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        board: Option<String>,
    },
    /// An ESP in the local network: OTA for sketches, WebREPL for MicroPython.
    EspNet {
        host: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct End {
    pub node: String,
    pub pin: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Wire {
    pub id: String,
    pub a: End,
    pub b: End,
    /// Bends in canvas coordinates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<(f64, f64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A part's leg pushed into a breadboard hole: a connection with no wire to draw.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plug: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LinkKind {
    Usb,
    Wifi,
    Bluetooth,
    Mqtt,
    Ethernet,
    Uart,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub kind: LinkKind,
    pub a: String,
    pub b: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    /// The controller that runs it.
    pub node: String,
    #[serde(default)]
    pub name: String,
    pub when: Trigger,
    /// Only when all of these hold (checked when the trigger fires). Format 3.
    #[serde(default, rename = "if", skip_serializing_if = "Vec::is_empty")]
    pub only_if: Vec<Cond>,
    pub then: Vec<Action>,
}

/// A condition a rule checks before it acts.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Cond {
    /// A sensor's reading is above and/or below a value.
    Sensor {
        sensor: String,
        quantity: String,
        #[serde(default)]
        above: Option<f64>,
        #[serde(default)]
        below: Option<f64>,
    },
    /// A pin of the controller reads this level.
    Pin { pin: String, level: bool },
    /// The time of day is from `from` (inclusive) to `to` (exclusive) hours; over midnight
    /// when `from` > `to`.
    Hours { from: u8, to: u8 },
}

impl Cond {
    pub fn hours_hold(from: u8, to: u8, hour: u8) -> bool {
        if from <= to {
            hour >= from && hour < to
        } else {
            hour >= from || hour < to
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Rising,
    Falling,
    Change,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Trigger {
    /// Once, when the program starts.
    Start,
    /// A pin of the controller changes.
    Pin { pin: String, edge: Edge },
    /// Every `ms` milliseconds.
    Every { ms: u64 },
    /// A message on an MQTT topic (any payload when `payload` is empty).
    Mqtt {
        topic: String,
        #[serde(default)]
        payload: String,
    },
    /// A sensor wired to the controller crosses a value.
    Sensor {
        sensor: String,
        quantity: String,
        #[serde(default)]
        above: Option<f64>,
        #[serde(default)]
        below: Option<f64>,
    },
    /// A message sent straight to this node (`Action::Send` over a UART wire or a link).
    Message {
        #[serde(default)]
        payload: String,
    },
    /// A card is held to an RFID reader: one of `cards` (any card when empty), or with
    /// `other` any card that is not one of them.
    Card {
        sensor: String,
        #[serde(default)]
        cards: Vec<String>,
        #[serde(default)]
        other: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Action {
    Set {
        pin: String,
        level: bool,
        #[serde(default)]
        after_ms: u64,
    },
    Toggle {
        pin: String,
        #[serde(default)]
        after_ms: u64,
    },
    Publish {
        topic: String,
        payload: String,
        #[serde(default)]
        after_ms: u64,
    },
    Send {
        to: String,
        payload: String,
        #[serde(default)]
        after_ms: u64,
    },
    /// Servo angle, display text…
    Value {
        target: String,
        value: Value,
        #[serde(default)]
        after_ms: u64,
    },
    Log {
        text: String,
    },
    /// PWM on a pin: LED brightness, motor speed. `duty` is 0…100, or text with a sensor
    /// reading such as "{position}". Format 3.
    Pwm {
        pin: String,
        duty: Value,
        #[serde(default)]
        after_ms: u64,
    },
    /// The colour of an addressable LED strip, "#rrggbb" ("#000000" is off).
    Pixels {
        target: String,
        color: String,
        #[serde(default)]
        after_ms: u64,
    },
    /// Turn a stepper motor by this many steps (2048 a turn; negative turns back).
    Step {
        target: String,
        steps: i64,
        #[serde(default)]
        after_ms: u64,
    },
}

impl Action {
    pub fn after_ms(&self) -> u64 {
        match self {
            Action::Set { after_ms, .. }
            | Action::Toggle { after_ms, .. }
            | Action::Publish { after_ms, .. }
            | Action::Send { after_ms, .. }
            | Action::Value { after_ms, .. }
            | Action::Pwm { after_ms, .. }
            | Action::Pixels { after_ms, .. }
            | Action::Step { after_ms, .. } => *after_ms,
            Action::Log { .. } => 0,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("this is not a BoardIt system: {0}")]
    Parse(String),
    #[error("the system was saved by a newer BoardIt (format {0})")]
    Newer(u32),
}

impl System {
    pub fn new(name: &str) -> Self {
        Self {
            format: FORMAT,
            name: name.to_owned(),
            ..Default::default()
        }
    }

    pub fn from_json(text: &str) -> Result<Self, ModelError> {
        let v: Value = serde_json::from_str(text).map_err(|e| ModelError::Parse(e.to_string()))?;
        let format = v.get("format").and_then(Value::as_u64).unwrap_or(1) as u32;
        if format > FORMAT {
            return Err(ModelError::Newer(format));
        }
        serde_json::from_value(v).map_err(|e| ModelError::Parse(e.to_string()))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// A fresh id with this prefix: "n7", "w12".
    pub fn next_id(&self, prefix: &str) -> String {
        let used: BTreeSet<&str> = self
            .nodes
            .iter()
            .map(|n| n.id.as_str())
            .chain(self.wires.iter().map(|w| w.id.as_str()))
            .chain(self.links.iter().map(|l| l.id.as_str()))
            .chain(self.rules.iter().map(|r| r.id.as_str()))
            .collect();
        (1..)
            .map(|i| format!("{prefix}{i}"))
            .find(|id| !used.contains(id.as_str()))
            .expect("ids")
    }

    /// Remove a node with its wires, links and rules.
    pub fn remove_node(&mut self, id: &str) {
        self.nodes.retain(|n| n.id != id);
        self.wires.retain(|w| w.a.node != id && w.b.node != id);
        self.links.retain(|l| l.a != id && l.b != id);
        self.rules.retain(|r| r.node != id);
    }
}

/// What changed from `old` to `new`, for the version comparison.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub added_nodes: Vec<String>,
    pub removed_nodes: Vec<String>,
    pub changed_nodes: Vec<String>,
    pub added_wires: usize,
    pub removed_wires: usize,
    pub added_links: usize,
    pub removed_links: usize,
    pub changed_rules: usize,
}

pub fn diff(old: &System, new: &System) -> Diff {
    let label = |s: &System, id: &str| {
        s.node(id)
            .map(|n| format!("{} ({})", n.label, n.part))
            .unwrap_or_else(|| id.to_owned())
    };
    let mut d = Diff::default();
    for n in &new.nodes {
        match old.node(&n.id) {
            None => d.added_nodes.push(label(new, &n.id)),
            Some(o) if o.part != n.part || o.props != n.props || o.label != n.label => {
                d.changed_nodes.push(label(new, &n.id));
            }
            _ => {}
        }
    }
    for n in &old.nodes {
        if new.node(&n.id).is_none() {
            d.removed_nodes.push(label(old, &n.id));
        }
    }
    let key = |w: &Wire| {
        let mut e = [w.a.clone(), w.b.clone()];
        e.sort();
        e
    };
    let ow: BTreeSet<_> = old.wires.iter().map(key).collect();
    let nw: BTreeSet<_> = new.wires.iter().map(key).collect();
    d.added_wires = nw.difference(&ow).count();
    d.removed_wires = ow.difference(&nw).count();
    let lk = |l: &Link| {
        (
            format!("{:?}", l.kind),
            l.a.clone().min(l.b.clone()),
            l.a.clone().max(l.b.clone()),
        )
    };
    let ol: BTreeSet<_> = old.links.iter().map(lk).collect();
    let nl: BTreeSet<_> = new.links.iter().map(lk).collect();
    d.added_links = nl.difference(&ol).count();
    d.removed_links = ol.difference(&nl).count();
    d.changed_rules = new.rules.iter().filter(|r| !old.rules.contains(r)).count()
        + old
            .rules
            .iter()
            .filter(|r| !new.rules.iter().any(|n| n.id == r.id))
            .count();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_newer_formats() {
        let mut s = System::new("Test");
        s.nodes.push(Node {
            id: "n1".into(),
            part: "led".into(),
            label: "LED".into(),
            x: 1.0,
            y: 2.0,
            rot: 0,
            props: BTreeMap::new(),
            binding: None,
        });
        let back = System::from_json(&s.to_json()).unwrap();
        assert_eq!(back, s);
        assert_eq!(s.next_id("n"), "n2");
        assert!(matches!(
            System::from_json(r#"{"format": 99, "name": "x"}"#),
            Err(ModelError::Newer(99))
        ));
        // An old file without a format number still opens.
        assert!(System::from_json(r#"{"name": "old"}"#).is_ok());
    }

    #[test]
    fn diffs() {
        let old = crate::templates::get("smart-relay").unwrap();
        let mut new = old.clone();
        new.remove_node("n3");
        let d = diff(&old, &new);
        assert_eq!(d.removed_nodes.len(), 1);
        assert!(d.removed_wires > 0);
        assert!(d.added_nodes.is_empty());
    }
}
