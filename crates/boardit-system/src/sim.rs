//! Pin-logic emulation of a system. Levels travel along the wires (supplies are high,
//! grounds low, a pressed button pulls its wire to ground, controller inputs with a
//! button on them are pulled up), parts react (an LED lights, a relay closes its contacts
//! and runs the pump behind them), and the controllers run their rules: pin edges, timers,
//! sensor thresholds, MQTT through a linked broker, direct messages over links.
//!
//! Time moves in 10 ms steps; actions may wait (`after_ms`). Everything that happens goes
//! to the timeline, and the controller pins to a VCD file for PulseView or GTKWave.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Action, Cond, Edge, End, LinkKind, System, Trigger};
use crate::nets::Nets;
use crate::parts::{PartDef, PinType};

const STEP_MS: u64 = 10;
const TIMELINE_MAX: usize = 2000;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Lvl {
    High,
    Low,
    Float,
}

impl Lvl {
    fn bit(self) -> bool {
        self == Lvl::High
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub t: u64,
    pub node: String,
    /// "rule", "pin", "mqtt", "message", "input", "log", "warn".
    pub kind: &'static str,
    pub en: String,
    pub ru: String,
}

/// What the canvas draws.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub t: u64,
    /// Level of every wire by its id.
    pub wires: BTreeMap<String, Lvl>,
    /// Pin levels of controllers: "node/pin" → level.
    pub pins: BTreeMap<String, Lvl>,
    /// Part states: "on" for an LED, relay, buzzer or pump; "pressed"; "angle"; "text";
    /// sensor quantities.
    pub nodes: BTreeMap<String, BTreeMap<String, Value>>,
}

/// An input for a scripted run (MCP `system_simulate`, tests).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptEvent {
    pub at_ms: u64,
    pub node: String,
    /// "press", "release", "motion", "toggle" (a switch), "card:<uid>" (an RFID card),
    /// or a sensor quantity ("temperature"…).
    pub input: String,
    #[serde(default)]
    pub value: f64,
}

pub struct Sim {
    sys: System,
    lib: Vec<PartDef>,
    nets: Nets,
    defs: HashMap<String, PartDef>,
    t: u64,
    started: bool,
    outputs: HashMap<End, bool>,
    /// PWM duty (0…100) of controller pins driven by `Action::Pwm`.
    pwm: HashMap<End, f64>,
    pressed: BTreeSet<String>,
    /// Switches (reed, float) that are closed.
    closed: BTreeSet<String>,
    /// Colour of each LED strip.
    colors: BTreeMap<String, String>,
    /// Last card held to each RFID reader.
    cards: BTreeMap<String, String>,
    /// Hour of the day the emulation starts at (for `Cond::Hours`).
    start_hour: f64,
    values: BTreeMap<(String, String), f64>,
    shown: BTreeMap<String, Value>,
    levels: Vec<Lvl>,
    prev_pins: HashMap<End, bool>,
    queue: Vec<(u64, String, Action)>,
    every_last: HashMap<String, u64>,
    sensor_on: HashMap<String, bool>,
    timeline: Vec<Event>,
    signals: Vec<(End, String)>,
    changes: Vec<(u64, usize, bool)>,
    initial: Vec<bool>,
}

fn end(node: &str, pin: &str) -> End {
    End {
        node: node.to_owned(),
        pin: pin.to_owned(),
    }
}

impl Sim {
    pub fn new(sys: System, lib: Vec<PartDef>) -> Sim {
        let nets = Nets::build(&sys, &lib);
        let defs: HashMap<String, PartDef> = sys
            .nodes
            .iter()
            .filter_map(|n| crate::parts::find(&lib, &n.part).map(|d| (n.id.clone(), d.clone())))
            .collect();
        let mut values = BTreeMap::new();
        for n in &sys.nodes {
            if let Some(d) = defs.get(&n.id) {
                for q in &d.quantities {
                    let v = n
                        .props
                        .get(&q.id)
                        .and_then(Value::as_f64)
                        .unwrap_or(q.default);
                    values.insert((n.id.clone(), q.id.clone()), v);
                }
            }
        }
        let closed = sys
            .nodes
            .iter()
            .filter(|n| defs.get(&n.id).is_some_and(|d| d.sim == "switch"))
            .filter(|n| {
                n.props
                    .get("closed")
                    .or_else(|| defs[&n.id].props.get("closed"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            })
            .map(|n| n.id.clone())
            .collect();
        let start_hour = sys.sim.start_hour.unwrap_or(12.0).clamp(0.0, 23.99);
        let mut signals = Vec::new();
        for n in &sys.nodes {
            let Some(d) = defs.get(&n.id).filter(|d| d.is_controller()) else {
                continue;
            };
            for p in d.pins.iter().filter(|p| p.kind == PinType::Io) {
                let e = end(&n.id, &p.id);
                if nets.wired(&e) {
                    signals.push((e, format!("{}.{}", n.label, p.id)));
                }
            }
        }
        let mut s = Sim {
            levels: vec![Lvl::Float; nets.nets.len()],
            sys,
            lib,
            nets,
            defs,
            t: 0,
            started: false,
            outputs: HashMap::new(),
            pwm: HashMap::new(),
            pressed: BTreeSet::new(),
            closed,
            colors: BTreeMap::new(),
            cards: BTreeMap::new(),
            start_hour,
            values,
            shown: BTreeMap::new(),
            prev_pins: HashMap::new(),
            queue: Vec::new(),
            every_last: HashMap::new(),
            sensor_on: HashMap::new(),
            timeline: Vec::new(),
            signals,
            changes: Vec::new(),
            initial: Vec::new(),
        };
        // Sensors on a scenario read its first value from the very first frame.
        s.play_scenarios();
        s.settle();
        s.initial = s.signals.iter().map(|(e, _)| s.pin_bit(e)).collect();
        for (e, _) in s.signals.clone() {
            let b = s.pin_bit(&e);
            s.prev_pins.insert(e, b);
        }
        s
    }

    fn label(&self, id: &str) -> String {
        self.sys
            .node(id)
            .map(|n| n.label.clone())
            .unwrap_or_else(|| id.to_owned())
    }

    fn note(&mut self, node: &str, kind: &'static str, en: String, ru: String) {
        if self.timeline.len() >= TIMELINE_MAX {
            self.timeline.remove(0);
        }
        self.timeline.push(Event {
            t: self.t,
            node: node.to_owned(),
            kind,
            en,
            ru,
        });
    }

    fn net_level(&self, e: &End) -> Lvl {
        self.nets
            .net_of(e)
            .map(|n| self.levels[n])
            .unwrap_or(Lvl::Float)
    }

    /// What a controller reads on its pin (floating reads low).
    fn pin_bit(&self, e: &End) -> bool {
        self.net_level(e).bit()
    }

    fn powered(&self, node: &str) -> bool {
        let Some(d) = self.defs.get(node) else {
            return false;
        };
        let power_ok = d
            .pins
            .iter()
            .filter(|p| {
                p.kind == PinType::Power
                    && !p.source
                    && !p
                        .funcs
                        .iter()
                        .any(|f| f == "CONTACT" || f == "AUX" || f == "MOTOR")
            })
            .all(|p| self.net_level(&end(node, &p.id)) == Lvl::High);
        let ground_ok = d
            .pins
            .iter()
            .filter(|p| p.kind == PinType::Ground)
            .all(|p| self.net_level(&end(node, &p.id)) == Lvl::Low);
        power_ok && ground_ok
    }

    fn relay_on(&self, node: &str) -> bool {
        let active_low = self
            .sys
            .node(node)
            .and_then(|n| n.props.get("activeLow"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let input = self.net_level(&end(node, "IN"));
        self.powered(node)
            && if active_low {
                input == Lvl::Low
            } else {
                input == Lvl::High
            }
    }

    /// Recompute every wire's level until nothing changes (relay contacts may chain).
    fn settle(&mut self) {
        for _ in 0..6 {
            let next = self.compute_levels();
            if next == self.levels {
                break;
            }
            self.levels = next;
        }
        self.measure();
    }

    fn compute_levels(&self) -> Vec<Lvl> {
        let mut out = vec![Lvl::Float; self.nets.nets.len()];
        // Supplies and grounds; relay contacts pass a supply on.
        for (i, net) in self.nets.nets.iter().enumerate() {
            for e in net {
                let Some(p) = self.defs.get(&e.node).and_then(|d| d.pin(&e.pin)) else {
                    continue;
                };
                match p.kind {
                    PinType::Ground => out[i] = Lvl::Low,
                    PinType::Power if p.source && out[i] != Lvl::Low => out[i] = Lvl::High,
                    _ => {}
                }
            }
        }
        for n in &self.sys.nodes {
            let pair = match self.defs.get(&n.id).map(|d| d.sim.as_str()) {
                Some("relay") if self.relay_on(&n.id) => ("COM", "NO"),
                Some("shunt") => ("VIN+", "VIN-"),
                _ => continue,
            };
            {
                let (a, b) = (
                    self.nets.net_of(&end(&n.id, pair.0)),
                    self.nets.net_of(&end(&n.id, pair.1)),
                );
                if let (Some(a), Some(b)) = (a, b) {
                    if out[a] == Lvl::High || self.levels[a] == Lvl::High {
                        out[b] = Lvl::High;
                    } else if out[b] == Lvl::High || self.levels[b] == Lvl::High {
                        out[a] = Lvl::High;
                    }
                }
            }
        }
        // Drivers: controller outputs, part outputs, pressed buttons, pull-ups.
        for (i, net) in self.nets.nets.iter().enumerate() {
            if out[i] != Lvl::Float {
                continue;
            }
            let mut driven: Option<Lvl> = None;
            let mut pulled = false;
            for e in net {
                let Some(d) = self.defs.get(&e.node) else {
                    continue;
                };
                if let Some(&lv) = self.outputs.get(e) {
                    driven = Some(if lv { Lvl::High } else { Lvl::Low });
                }
                match d.sim.as_str() {
                    "switch" if e.pin == "SIG" && self.closed.contains(&e.node) => {
                        if self.levels_at(&end(&e.node, "GND")) == Lvl::Low {
                            driven = Some(Lvl::Low);
                        }
                    }
                    "button" if e.pin == "SIG" && self.pressed.contains(&e.node) => {
                        if self.levels_at(&end(&e.node, "GND")) == Lvl::Low {
                            driven = Some(Lvl::Low);
                        }
                    }
                    "button" | "switch" if e.pin == "SIG" => pulled = true,
                    "pir" if e.pin == "OUT" && self.powered(&e.node) => {
                        let q = d.quantities.first().map_or("motion", |q| q.id.as_str());
                        let m = self.value(&e.node, q) > 0.5;
                        driven = Some(if m { Lvl::High } else { Lvl::Low });
                    }
                    // Soil, light and gas modules: DO is high below the trimmer's threshold
                    // (dry, dark, clean air), low above it.
                    "threshold" if e.pin == "DO" && self.powered(&e.node) => {
                        let th = self
                            .sys
                            .node(&e.node)
                            .and_then(|n| n.props.get("threshold"))
                            .or_else(|| d.props.get("threshold"))
                            .and_then(Value::as_f64)
                            .unwrap_or(35.0);
                        let q = d.quantities.first().map_or("moisture", |q| q.id.as_str());
                        let below = self.value(&e.node, q) < th;
                        driven = Some(if below { Lvl::High } else { Lvl::Low });
                    }
                    // A divider passes the level on, at 3.3 V.
                    "divider" if e.pin == "OUT" => {
                        let l = self.levels_at(&end(&e.node, "IN"));
                        if l != Lvl::Float {
                            driven = Some(l);
                        }
                    }
                    _ => {}
                }
            }
            out[i] = match (driven, pulled) {
                (Some(l), _) => l,
                (None, true) => Lvl::High,
                (None, false) => Lvl::Float,
            };
        }
        out
    }

    /// PWM duty on the wire of this pin, if a controller drives it with PWM.
    fn pwm_on(&self, e: &End) -> Option<f64> {
        let net = self.nets.net_of(e)?;
        self.nets.nets[net]
            .iter()
            .find_map(|x| self.pwm.get(x).copied())
    }

    /// Direction (1, -1, 0) and speed (0…100) of a DC motor behind an H-bridge driver.
    fn motor(&self, node: &str) -> (i8, f64) {
        let (Some(a), Some(b)) = (
            self.nets.net_of(&end(node, "M1")),
            self.nets.net_of(&end(node, "M2")),
        ) else {
            return (0, 0.0);
        };
        for (dn, d) in &self.defs {
            if d.sim != "driver" || !self.powered(dn) {
                continue;
            }
            for (o1, o2, en, i1, i2) in [
                ("OUT1", "OUT2", "ENA", "IN1", "IN2"),
                ("OUT3", "OUT4", "ENB", "IN3", "IN4"),
            ] {
                let n1 = self.nets.net_of(&end(dn, o1));
                let n2 = self.nets.net_of(&end(dn, o2));
                let sign: i8 = if (n1, n2) == (Some(a), Some(b)) {
                    1
                } else if (n1, n2) == (Some(b), Some(a)) {
                    -1
                } else {
                    continue;
                };
                // An unwired enable pin keeps its jumper: always on.
                let en_e = end(dn, en);
                let enabled = !self.nets.wired(&en_e) || self.net_level(&en_e) == Lvl::High;
                let (x, y) = (
                    self.net_level(&end(dn, i1)) == Lvl::High,
                    self.net_level(&end(dn, i2)) == Lvl::High,
                );
                if !enabled || x == y {
                    return (0, 0.0);
                }
                let speed = if self.nets.wired(&en_e) {
                    self.pwm_on(&en_e).unwrap_or(100.0)
                } else {
                    100.0
                };
                return (if x { sign } else { -sign }, speed);
            }
        }
        (0, 0.0)
    }

    /// What a current sensor in series measures: the supply's volts and what the powered
    /// loads behind it draw.
    fn measure(&mut self) {
        let shunts: Vec<String> = self
            .defs
            .iter()
            .filter(|(_, d)| d.sim == "shunt")
            .map(|(id, _)| id.clone())
            .collect();
        for s in shunts {
            let Some(out) = self.nets.net_of(&end(&s, "VIN-")) else {
                continue;
            };
            let Some(inn) = self.nets.net_of(&end(&s, "VIN+")) else {
                continue;
            };
            let volts = self.nets.nets[inn]
                .iter()
                .find_map(|x| {
                    let p = self.defs.get(&x.node)?.pin(&x.pin)?;
                    (p.kind == PinType::Power && p.source).then_some(p.v)
                })
                .unwrap_or(0.0);
            let ma: f64 = self.nets.nets[out]
                .iter()
                .filter(|x| x.node != s)
                .map(|x| x.node.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter(|n| {
                    self.powered(n)
                        || self
                            .defs
                            .get(n)
                            .is_some_and(|d| d.sim == "motor" && self.motor(n).0 != 0)
                })
                .map(|n| self.defs.get(&n).map_or(0.0, |d| d.supply_ma))
                .sum();
            let on = self.levels[out] == Lvl::High;
            self.values
                .insert((s.clone(), "voltage".into()), if on { volts } else { 0.0 });
            self.values
                .insert((s, "current".into()), if on { ma } else { 0.0 });
        }
    }

    fn levels_at(&self, e: &End) -> Lvl {
        // Supplies and grounds never depend on the rest, so the previous pass is enough.
        self.nets
            .net_of(e)
            .map(|n| {
                let fixed = self.nets.nets[n].iter().find_map(|x| {
                    let p = self.defs.get(&x.node)?.pin(&x.pin)?;
                    match p.kind {
                        PinType::Ground => Some(Lvl::Low),
                        PinType::Power if p.source => Some(Lvl::High),
                        _ => None,
                    }
                });
                fixed.unwrap_or(self.levels[n])
            })
            .unwrap_or(Lvl::Float)
    }

    fn value(&self, node: &str, q: &str) -> f64 {
        self.values
            .get(&(node.to_owned(), q.to_owned()))
            .copied()
            .unwrap_or_default()
    }

    /// A user action on the canvas: press a button, wave at a PIR, move a sensor's slider.
    pub fn input(&mut self, node: &str, input: &str, value: f64) {
        let l = self.label(node);
        match input {
            "press" => {
                self.pressed.insert(node.to_owned());
                self.note(
                    node,
                    "input",
                    format!("{l} pressed"),
                    format!("{l}: нажата"),
                );
            }
            "release" => {
                self.pressed.remove(node);
                self.note(
                    node,
                    "input",
                    format!("{l} released"),
                    format!("{l}: отпущена"),
                );
            }
            "toggle" if self.defs.get(node).is_some_and(|d| d.sim == "switch") => {
                let now = !self.closed.contains(node);
                if now {
                    self.closed.insert(node.to_owned());
                } else {
                    self.closed.remove(node);
                }
                let (en, ru) = if now {
                    (format!("{l}: closed"), format!("{l}: замкнут"))
                } else {
                    (format!("{l}: open"), format!("{l}: разомкнут"))
                };
                self.note(node, "input", en, ru);
            }
            card if card.starts_with("card:") => {
                let uid = card["card:".len()..].to_owned();
                if !self.powered(node) {
                    self.note(
                        node,
                        "warn",
                        format!("{l}: card {uid} not read, the reader has no power"),
                        format!("{l}: карта {uid} не прочитана, у считывателя нет питания"),
                    );
                    return;
                }
                self.cards.insert(node.to_owned(), uid.clone());
                self.note(
                    node,
                    "input",
                    format!("{l}: card {uid}"),
                    format!("{l}: карта {uid}"),
                );
                let hits: Vec<usize> = self
                    .sys
                    .rules
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| match &r.when {
                        Trigger::Card {
                            sensor,
                            cards,
                            other,
                        } => {
                            sensor == node
                                && if *other {
                                    !cards.contains(&uid)
                                } else {
                                    cards.is_empty() || cards.contains(&uid)
                                }
                        }
                        _ => false,
                    })
                    .map(|(i, _)| i)
                    .collect();
                for i in hits {
                    self.fire(i);
                }
            }
            "motion" => {
                self.values
                    .insert((node.to_owned(), "motion".into()), value);
                let (en, ru) = if value > 0.5 {
                    (format!("{l}: motion"), format!("{l}: движение"))
                } else {
                    (format!("{l}: still"), format!("{l}: движения нет"))
                };
                self.note(node, "input", en, ru);
            }
            q => {
                self.values.insert((node.to_owned(), q.to_owned()), value);
                self.note(
                    node,
                    "input",
                    format!("{l}: {q} = {value}"),
                    format!("{l}: {q} = {value}"),
                );
            }
        }
        self.react();
    }

    /// Move time forward.
    pub fn advance(&mut self, ms: u64) {
        let end_t = self.t + ms;
        if !self.started {
            self.start();
        }
        while self.t < end_t {
            self.t = (self.t + STEP_MS).min(end_t);
            self.play_scenarios();
            let due: Vec<(u64, String, Action)> = {
                let (now, later): (Vec<_>, Vec<_>) =
                    self.queue.drain(..).partition(|(at, _, _)| *at <= self.t);
                self.queue = later;
                now
            };
            for (_, node, a) in due {
                self.act(&node, &a);
            }
            let every: Vec<(usize, u64)> = self
                .sys
                .rules
                .iter()
                .enumerate()
                .filter_map(|(i, r)| match r.when {
                    Trigger::Every { ms } if ms > 0 => Some((i, ms)),
                    _ => None,
                })
                .collect();
            for (i, ms) in every {
                let id = self.sys.rules[i].id.clone();
                let last = *self.every_last.get(&id).unwrap_or(&0);
                if self.t >= last + ms {
                    self.every_last.insert(id, self.t);
                    self.fire(i);
                }
            }
            self.react();
        }
    }

    /// Sensor readings that follow a scenario.
    fn play_scenarios(&mut self) {
        let t = self.t;
        let set: Vec<((String, String), f64)> = self
            .sys
            .sim
            .scenarios
            .iter()
            .flat_map(|(node, qs)| {
                qs.iter()
                    .map(move |(q, sc)| ((node.clone(), q.clone()), sc.at(t)))
            })
            .collect();
        for (k, v) in set {
            self.values.insert(k, (v * 100.0).round() / 100.0);
        }
    }

    fn start(&mut self) {
        self.play_scenarios();
        self.started = true;
        let starts: Vec<usize> = self
            .sys
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r.when, Trigger::Start))
            .map(|(i, _)| i)
            .collect();
        for i in starts {
            self.fire(i);
        }
        self.react();
    }

    /// Settle the wires, then fire rules on pin edges and sensor thresholds.
    fn react(&mut self) {
        for _ in 0..8 {
            self.settle();
            let mut fired = false;
            for (e, _) in self.signals.clone() {
                let now = self.pin_bit(&e);
                let before = self.prev_pins.insert(e.clone(), now).unwrap_or(now);
                if now == before {
                    continue;
                }
                if let Some(idx) = self.signals.iter().position(|(x, _)| *x == e) {
                    self.changes.push((self.t, idx, now));
                }
                let hits: Vec<usize> = self
                    .sys
                    .rules
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.node == e.node)
                    .filter(|(_, r)| match &r.when {
                        Trigger::Pin { pin, edge } => {
                            *pin == e.pin
                                && match edge {
                                    Edge::Rising => now,
                                    Edge::Falling => !now,
                                    Edge::Change => true,
                                }
                        }
                        _ => false,
                    })
                    .map(|(i, _)| i)
                    .collect();
                for i in hits {
                    self.fire(i);
                    fired = true;
                }
            }
            let sensors: Vec<(usize, bool)> = self
                .sys
                .rules
                .iter()
                .enumerate()
                .filter_map(|(i, r)| match &r.when {
                    Trigger::Sensor {
                        sensor,
                        quantity,
                        above,
                        below,
                    } => {
                        let v = self.value(sensor, quantity);
                        let on = above.is_none_or(|a| v > a) && below.is_none_or(|b| v < b);
                        Some((i, on))
                    }
                    _ => None,
                })
                .collect();
            for (i, on) in sensors {
                let id = self.sys.rules[i].id.clone();
                let was = self.sensor_on.insert(id, on).unwrap_or(false);
                if on && !was {
                    self.fire(i);
                    fired = true;
                }
            }
            if !fired {
                break;
            }
        }
    }

    /// The hour of the day now, from the start hour and the emulated time.
    pub fn hour(&self) -> f64 {
        (self.start_hour + self.t as f64 / 3_600_000.0) % 24.0
    }

    fn holds(&self, node: &str, c: &Cond) -> bool {
        match c {
            Cond::Sensor {
                sensor,
                quantity,
                above,
                below,
            } => {
                let v = self.value(sensor, quantity);
                above.is_none_or(|a| v > a) && below.is_none_or(|b| v < b)
            }
            Cond::Pin { pin, level } => self.pin_bit(&end(node, pin)) == *level,
            Cond::Hours { from, to } => Cond::hours_hold(*from, *to, self.hour().floor() as u8),
        }
    }

    fn fire(&mut self, i: usize) {
        let r = self.sys.rules[i].clone();
        let name = if r.name.is_empty() {
            r.id.clone()
        } else {
            r.name.clone()
        };
        let l = self.label(&r.node);
        if !r.only_if.iter().all(|c| self.holds(&r.node, c)) {
            self.note(
                &r.node,
                "rule",
                format!("{l}: rule \"{name}\" skipped, its condition does not hold"),
                format!("{l}: правило «{name}» пропущено, условие не выполнено"),
            );
            return;
        }
        self.note(
            &r.node,
            "rule",
            format!("{l}: rule \"{name}\""),
            format!("{l}: правило «{name}»"),
        );
        for a in &r.then {
            if a.after_ms() > 0 {
                self.queue
                    .push((self.t + a.after_ms(), r.node.clone(), a.clone()));
            } else {
                self.act(&r.node, a);
            }
        }
    }

    fn act(&mut self, node: &str, a: &Action) {
        let l = self.label(node);
        match a {
            Action::Set { pin, level, .. } => {
                self.pwm.remove(&end(node, pin));
                self.outputs.insert(end(node, pin), *level);
                self.settle();
            }
            Action::Toggle { pin, .. } => {
                let e = end(node, pin);
                let now = self
                    .outputs
                    .get(&e)
                    .copied()
                    .unwrap_or_else(|| self.pin_bit(&e));
                self.pwm.remove(&e);
                self.outputs.insert(e, !now);
                self.settle();
            }
            Action::Pwm { pin, duty, .. } => {
                let d = match duty {
                    Value::String(t) => self.fill(node, t).trim().parse::<f64>().unwrap_or(0.0),
                    v => v.as_f64().unwrap_or(0.0),
                }
                .clamp(0.0, 100.0);
                let e = end(node, pin);
                self.outputs.insert(e.clone(), d > 0.0);
                self.pwm.insert(e, d);
                self.settle();
            }
            Action::Pixels { target, color, .. } => {
                let tl = self.label(target);
                self.colors.insert(target.clone(), color.clone());
                self.note(
                    node,
                    "log",
                    format!("{tl} ← {color}"),
                    format!("{tl} ← {color}"),
                );
            }
            Action::Step { target, steps, .. } => {
                let tl = self.label(target);
                if !self.powered(target) {
                    self.note(
                        node,
                        "warn",
                        format!("{tl}: no power, the motor does not turn"),
                        format!("{tl}: нет питания, мотор не вращается"),
                    );
                    return;
                }
                let k = (target.clone(), "angle".to_owned());
                let a = self.values.get(&k).copied().unwrap_or(0.0);
                let next = (a + *steps as f64 * 360.0 / 2048.0).rem_euclid(360.0);
                self.values.insert(k, (next * 10.0).round() / 10.0);
                self.note(
                    node,
                    "log",
                    format!("{tl}: {steps} steps → {next:.0}°"),
                    format!("{tl}: {steps} шагов → {next:.0}°"),
                );
            }
            Action::Publish { topic, payload, .. } => {
                let payload = self.fill(node, payload);
                self.publish(node, topic, &payload)
            }
            Action::Send { to, payload, .. } => {
                let linked = self
                    .sys
                    .links
                    .iter()
                    .any(|k| (k.a == node && &k.b == to) || (&k.a == to && k.b == node))
                    || self.sys.wires.iter().any(|w| {
                        (w.a.node == node && &w.b.node == to)
                            || (&w.a.node == to && w.b.node == node)
                    });
                let tl = self.label(to);
                if !linked {
                    self.note(
                        node,
                        "warn",
                        format!("{l} → {tl}: not delivered, they are not linked"),
                        format!("{l} → {tl}: не доставлено, они не связаны"),
                    );
                    return;
                }
                self.note(
                    node,
                    "message",
                    format!("{l} → {tl}: {payload}"),
                    format!("{l} → {tl}: {payload}"),
                );
                let hits: Vec<usize> = self
                    .sys
                    .rules
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| &r.node == to)
                    .filter(|(_, r)| matches!(&r.when, Trigger::Message { payload: p } if p.is_empty() || p == payload))
                    .map(|(i, _)| i)
                    .collect();
                for i in hits {
                    self.fire(i);
                }
            }
            Action::Value { target, value, .. } => {
                let value = match value {
                    Value::String(t) => Value::String(self.fill(node, t)),
                    v => v.clone(),
                };
                self.shown.insert(target.clone(), value.clone());
                let tl = self.label(target);
                let v = match value {
                    Value::String(s) => s.clone(),
                    v => v.to_string(),
                };
                self.note(node, "log", format!("{tl} ← {v}"), format!("{tl} ← {v}"));
            }
            Action::Log { text } => {
                self.note(node, "log", format!("{l}: {text}"), format!("{l}: {text}"))
            }
        }
    }

    /// `{temperature}` in a payload becomes the reading of a sensor wired to this controller
    /// (or of any sensor that measures it).
    fn fill(&self, node: &str, text: &str) -> String {
        let mut out = text.to_owned();
        for ((sensor, q), v) in &self.values {
            let key = format!("{{{q}}}");
            if !out.contains(&key) {
                continue;
            }
            let wired = self.sys.wires.iter().any(|w| {
                (w.a.node == *sensor && w.b.node == node)
                    || (w.b.node == *sensor && w.a.node == node)
            });
            let any_wired = self.values.keys().any(|(s2, q2)| {
                q2 == q
                    && self.sys.wires.iter().any(|w| {
                        (w.a.node == *s2 && w.b.node == node)
                            || (w.b.node == *s2 && w.a.node == node)
                    })
            });
            if wired || !any_wired {
                out = out.replace(&key, &format!("{}", (v * 10.0).round() / 10.0));
            }
        }
        out
    }

    fn brokers_of(&self, node: &str) -> BTreeSet<String> {
        self.sys
            .links
            .iter()
            .filter(|k| matches!(k.kind, LinkKind::Mqtt | LinkKind::Wifi | LinkKind::Ethernet))
            .filter_map(|k| {
                let other = if k.a == node {
                    &k.b
                } else if k.b == node {
                    &k.a
                } else {
                    return None;
                };
                self.defs
                    .get(other)
                    .filter(|d| d.sim == "broker")
                    .map(|_| other.clone())
            })
            .collect()
    }

    fn publish(&mut self, node: &str, topic: &str, payload: &str) {
        let l = self.label(node);
        let brokers = self.brokers_of(node);
        if brokers.is_empty() {
            self.note(
                node,
                "warn",
                format!("{l}: MQTT {topic} not sent, no broker linked"),
                format!("{l}: MQTT {topic} не отправлено, нет связи с брокером"),
            );
            return;
        }
        self.note(
            node,
            "mqtt",
            format!("{l} → MQTT {topic}: {payload}"),
            format!("{l} → MQTT {topic}: {payload}"),
        );
        let hits: Vec<usize> = self
            .sys
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| match &r.when {
                Trigger::Mqtt {
                    topic: t,
                    payload: p,
                } => topic_matches(t, topic) && (p.is_empty() || p == payload),
                _ => false,
            })
            .filter(|(_, r)| !self.brokers_of(&r.node).is_disjoint(&brokers))
            .map(|(i, _)| i)
            .collect();
        for i in hits {
            self.fire(i);
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut s = Snapshot {
            t: self.t,
            ..Default::default()
        };
        for w in &self.sys.wires {
            s.wires.insert(w.id.clone(), self.net_level(&w.a));
        }
        for (e, _) in &self.signals {
            s.pins
                .insert(format!("{}/{}", e.node, e.pin), self.net_level(e));
        }
        for n in &self.sys.nodes {
            let Some(d) = self.defs.get(&n.id) else {
                continue;
            };
            let mut m = BTreeMap::new();
            let on = match d.sim.as_str() {
                "led" | "buzzer" => Some(
                    self.net_level(&end(&n.id, "SIG")) == Lvl::High
                        && self.net_level(&end(&n.id, "GND")) == Lvl::Low,
                ),
                "relay" => Some(self.relay_on(&n.id)),
                "switch" => Some(self.closed.contains(&n.id)),
                "motor" => Some(self.motor(&n.id).0 != 0),
                "load" => Some(self.powered(&n.id)),
                "button" => Some(self.pressed.contains(&n.id)),
                _ => None,
            };
            if let Some(on) = on {
                m.insert("on".into(), Value::Bool(on));
            }
            if d.sim != "controller" && !d.pins.is_empty() && d.source.is_none() {
                m.insert(
                    "powered".into(),
                    Value::Bool(
                        self.powered(&n.id) || d.pins.iter().all(|p| p.kind == PinType::Io),
                    ),
                );
            }
            for q in &d.quantities {
                m.insert(q.id.clone(), serde_json::json!(self.value(&n.id, &q.id)));
            }
            if let Some(v) = self.shown.get(&n.id) {
                m.insert("shown".into(), v.clone());
            }
            if d.sim == "led"
                && let Some(duty) = self.pwm_on(&end(&n.id, "SIG"))
            {
                m.insert("duty".into(), serde_json::json!(duty));
            }
            if d.sim == "pixels"
                && self.powered(&n.id)
                && let Some(c) = self.colors.get(&n.id)
            {
                m.insert("color".into(), Value::String(c.clone()));
            }
            if d.sim == "motor" {
                let (dir, speed) = self.motor(&n.id);
                m.insert("dir".into(), serde_json::json!(dir));
                m.insert("speed".into(), serde_json::json!(speed));
            }
            if let Some(c) = self.cards.get(&n.id) {
                m.insert("card".into(), Value::String(c.clone()));
            }
            s.nodes.insert(n.id.clone(), m);
        }
        s
    }

    pub fn timeline(&self) -> &[Event] {
        &self.timeline
    }

    pub fn now(&self) -> u64 {
        self.t
    }

    /// The controller pins as a Value Change Dump (1 ms timescale).
    pub fn vcd(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "$version BoardIt System $end");
        let _ = writeln!(out, "$timescale 1ms $end");
        let _ = writeln!(out, "$scope module system $end");
        let ids: Vec<String> = (0..self.signals.len()).map(vcd_id).collect();
        for ((_, name), id) in self.signals.iter().zip(&ids) {
            let clean: String = name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let _ = writeln!(out, "$var wire 1 {id} {clean} $end");
        }
        let _ = writeln!(out, "$upscope $end\n$enddefinitions $end\n#0\n$dumpvars");
        for (b, id) in self.initial.iter().zip(&ids) {
            let _ = writeln!(out, "{}{id}", u8::from(*b));
        }
        let _ = writeln!(out, "$end");
        let mut last = None;
        for &(t, i, b) in &self.changes {
            if last != Some(t) {
                let _ = writeln!(out, "#{t}");
                last = Some(t);
            }
            let _ = writeln!(out, "{}{}", u8::from(b), ids[i]);
        }
        let _ = writeln!(out, "#{}", self.t);
        out
    }

    pub fn library(&self) -> &[PartDef] {
        &self.lib
    }
}

fn vcd_id(i: usize) -> String {
    let mut n = i;
    let mut s = String::new();
    loop {
        s.push((b'!' + (n % 94) as u8) as char);
        n /= 94;
        if n == 0 {
            break;
        }
    }
    s
}

/// MQTT topic filter: `+` is one level, `#` the rest.
pub fn topic_matches(filter: &str, topic: &str) -> bool {
    let mut f = filter.split('/');
    let mut t = topic.split('/');
    loop {
        match (f.next(), t.next()) {
            (Some("#"), _) => return true,
            (Some("+"), Some(_)) => {}
            (Some(a), Some(b)) if a == b => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}

/// Run a script of inputs for `duration_ms` and return what happened.
pub fn run_script(
    sys: System,
    lib: Vec<PartDef>,
    events: &[ScriptEvent],
    duration_ms: u64,
) -> (Vec<Event>, Snapshot) {
    let mut sim = Sim::new(sys, lib);
    let mut ev: Vec<&ScriptEvent> = events.iter().collect();
    ev.sort_by_key(|e| e.at_ms);
    for e in ev {
        if e.at_ms > sim.now() {
            sim.advance(e.at_ms - sim.now());
        } else if sim.now() == 0 {
            sim.advance(0);
        }
        sim.input(&e.node, &e.input, e.value);
    }
    if duration_ms > sim.now() {
        sim.advance(duration_ms - sim.now());
    }
    (sim.timeline().to_vec(), sim.snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::builtin;

    fn on(s: &Snapshot, node: &str) -> bool {
        s.nodes[node]["on"].as_bool().unwrap()
    }

    #[test]
    fn topics() {
        assert!(topic_matches("home/+/relay", "home/garden/relay"));
        assert!(topic_matches("home/#", "home/a/b"));
        assert!(!topic_matches("home/+", "home/a/b"));
        assert!(topic_matches("a/b", "a/b"));
    }

    /// Smart relay: the button on the Pi publishes over MQTT, the ESP switches its relay.
    #[test]
    fn smart_relay_works_end_to_end() {
        let sys = crate::templates::get("smart-relay").unwrap();
        let ev = [
            ScriptEvent {
                at_ms: 100,
                node: "n3".into(),
                input: "press".into(),
                value: 1.0,
            },
            ScriptEvent {
                at_ms: 200,
                node: "n3".into(),
                input: "release".into(),
                value: 0.0,
            },
        ];
        let (tl, snap) = run_script(sys.clone(), builtin(), &ev, 500);
        assert!(on(&snap, "n5"), "relay should be on: {tl:#?}");
        assert!(tl.iter().any(|e| e.kind == "mqtt"));
        // Press again: off.
        let ev2 = [
            ev[0].clone(),
            ev[1].clone(),
            ScriptEvent {
                at_ms: 600,
                node: "n3".into(),
                input: "press".into(),
                value: 1.0,
            },
        ];
        let (_, snap) = run_script(sys, builtin(), &ev2, 900);
        assert!(!on(&snap, "n5"));
    }

    #[test]
    fn watering_runs_the_pump_through_the_relay() {
        let sys = crate::templates::get("watering").unwrap();
        let ev = [ScriptEvent {
            at_ms: 100,
            node: "n2".into(),
            input: "moisture".into(),
            value: 10.0,
        }];
        let (tl, snap) = run_script(sys.clone(), builtin(), &ev, 300);
        assert!(on(&snap, "n4"), "{tl:#?}");
        assert!(on(&snap, "n5"), "pump: {tl:#?}");
        // The rule stops the pump after its time.
        let (_, snap) = run_script(sys, builtin(), &ev, 6000);
        assert!(!on(&snap, "n5"));
    }

    #[test]
    fn alarm_and_weather_station() {
        let sys = crate::templates::get("alarm").unwrap();
        let ev = [ScriptEvent {
            at_ms: 50,
            node: "n2".into(),
            input: "motion".into(),
            value: 1.0,
        }];
        let (tl, snap) = run_script(sys, builtin(), &ev, 300);
        assert!(on(&snap, "n3"), "{tl:#?}");
        assert!(tl.iter().any(|e| e.kind == "mqtt"));

        let sys = crate::templates::get("weather-station").unwrap();
        let ev = [ScriptEvent {
            at_ms: 50,
            node: "n2".into(),
            input: "temperature".into(),
            value: 31.0,
        }];
        let (tl, snap) = run_script(sys, builtin(), &ev, 2500);
        assert!(
            tl.iter().filter(|e| e.kind == "mqtt").count() >= 2,
            "{tl:#?}"
        );
        assert_eq!(snap.nodes["n3"]["shown"], serde_json::json!("31 °C"));
        assert!(
            tl.iter().any(|e| e.en.contains("home/weather: 31")),
            "{tl:#?}"
        );
    }

    #[test]
    fn unpowered_parts_do_nothing_and_vcd_is_written() {
        let mut sys = crate::templates::get("alarm").unwrap();
        // Cut the PIR's supply.
        sys.wires.retain(|w| {
            !(w.a.node == "n2" && w.a.pin == "VCC") && !(w.b.node == "n2" && w.b.pin == "VCC")
        });
        let mut sim = Sim::new(sys, builtin());
        sim.advance(10);
        sim.input("n2", "motion", 1.0);
        sim.advance(100);
        assert!(!on(&sim.snapshot(), "n3"));
        let v = sim.vcd();
        assert!(v.contains("$var wire 1"));
        assert!(v.contains("$enddefinitions"));
    }
}
