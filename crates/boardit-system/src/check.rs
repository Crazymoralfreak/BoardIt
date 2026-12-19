//! Checks of a system before anything is wired for real: voltages, shorts, drivers fighting
//! on one wire, grounds, I2C buses, currents and supplies, ESP pins, and the rules.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;

use crate::model::{Action, Cond, End, LinkKind, Node, System, Trigger};
use crate::nets::Nets;
use crate::parts::{PartDef, PinDef, PinType};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub level: Level,
    pub code: &'static str,
    pub nodes: Vec<String>,
    pub pins: Vec<End>,
    pub en: String,
    pub ru: String,
}

struct Ctx<'a> {
    sys: &'a System,
    defs: HashMap<&'a str, &'a PartDef>,
    nets: Nets,
    out: Vec<Finding>,
}

impl<'a> Ctx<'a> {
    fn node(&self, id: &str) -> Option<&'a Node> {
        self.sys.node(id)
    }
    fn label(&self, id: &str) -> String {
        self.node(id)
            .map(|n| n.label.clone())
            .unwrap_or_else(|| id.to_owned())
    }
    fn def(&self, node: &str) -> Option<&'a PartDef> {
        self.defs.get(node).copied()
    }
    fn pin(&self, e: &End) -> Option<&'a PinDef> {
        self.def(&e.node)?.pin(&e.pin)
    }
    fn pin_label(&self, e: &End) -> String {
        format!(
            "{}.{}",
            self.label(&e.node),
            self.pin(e)
                .map(|p| p.label.clone())
                .unwrap_or_else(|| e.pin.clone())
        )
    }
    fn is_controller(&self, node: &str) -> bool {
        self.def(node).is_some_and(PartDef::is_controller)
    }
    fn push(&mut self, f: F) {
        self.out.push(Finding {
            level: f.0,
            code: f.1,
            nodes: f.2,
            pins: f.3,
            en: f.4,
            ru: f.5,
        });
    }
    fn net_pins(&self, n: usize) -> Vec<(End, &'a PinDef)> {
        self.nets.nets[n]
            .iter()
            .filter_map(|e| self.pin(e).map(|p| (e.clone(), p)))
            .collect()
    }
}

/// level, code, nodes, pins, English, Russian.
type F = (Level, &'static str, Vec<String>, Vec<End>, String, String);

fn end(node: &str, pin: &str) -> End {
    End {
        node: node.to_owned(),
        pin: pin.to_owned(),
    }
}

/// Pins the rules drive as outputs.
pub fn rule_outputs(sys: &System) -> BTreeSet<End> {
    let mut v = BTreeSet::new();
    for r in &sys.rules {
        for a in &r.then {
            if let Action::Set { pin, .. } | Action::Toggle { pin, .. } | Action::Pwm { pin, .. } =
                a
            {
                v.insert(end(&r.node, pin));
            }
        }
    }
    v
}

pub fn run(sys: &System, lib: &[PartDef]) -> Vec<Finding> {
    let mut defs = HashMap::new();
    let mut unknown = Vec::new();
    for n in &sys.nodes {
        match crate::parts::find(lib, &n.part) {
            Some(d) => {
                defs.insert(n.id.as_str(), d);
            }
            None => unknown.push(n),
        }
    }
    let mut c = Ctx {
        sys,
        defs,
        nets: Nets::build(sys, lib),
        out: Vec::new(),
    };
    for n in unknown {
        c.push((
            Level::Error,
            "unknown_part",
            vec![n.id.clone()],
            vec![],
            format!(
                "{}: there is no part \"{}\" in the library",
                n.label, n.part
            ),
            format!("{}: в библиотеке нет детали «{}»", n.label, n.part),
        ));
    }
    wires(&mut c);
    let outputs = rule_outputs(sys);
    for i in 0..c.nets.nets.len() {
        net_checks(&mut c, i, &outputs);
    }
    power(&mut c);
    i2c(&mut c);
    currents(&mut c);
    supplies(&mut c);
    esp_pins(&mut c, &outputs);
    drives(&mut c);
    rules(&mut c);
    let mut out = c.out;
    out.sort_by_key(|a| a.level);
    out
}

fn wires(c: &mut Ctx) {
    let bad: Vec<End> = c
        .sys
        .wires
        .iter()
        .flat_map(|w| [&w.a, &w.b])
        .filter(|e| c.pin(e).is_none())
        .cloned()
        .collect();
    for e in bad {
        let l = c.label(&e.node);
        c.push((
            Level::Error,
            "bad_wire",
            vec![e.node.clone()],
            vec![e.clone()],
            format!("A wire goes to {l}.{}, which does not exist", e.pin),
            format!("Провод идёт к {l}.{}, а такого вывода нет", e.pin),
        ));
    }
}

fn net_checks(c: &mut Ctx, n: usize, outputs: &BTreeSet<End>) {
    let pins = c.net_pins(n);
    if pins.len() < 2 {
        return;
    }
    let sources: Vec<(End, f64)> = pins
        .iter()
        .filter(|(_, p)| p.kind == PinType::Power && p.source)
        .map(|(e, p)| (e.clone(), p.v))
        .collect();
    let grounds: Vec<End> = pins
        .iter()
        .filter(|(_, p)| p.kind == PinType::Ground)
        .map(|(e, _)| e.clone())
        .collect();
    let all: Vec<End> = pins.iter().map(|(e, _)| e.clone()).collect();
    let nodes: Vec<String> = all
        .iter()
        .map(|e| e.node.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    if !sources.is_empty() && !grounds.is_empty() {
        let (s, g) = (c.pin_label(&sources[0].0), c.pin_label(&grounds[0]));
        c.push((
            Level::Error,
            "short",
            nodes,
            all,
            format!("Short circuit: {s} is wired to {g}"),
            format!("Короткое замыкание: {s} соединён с {g}"),
        ));
        return;
    }
    let volts: BTreeSet<i64> = sources
        .iter()
        .map(|(_, v)| (v * 10.0).round() as i64)
        .collect();
    if volts.len() > 1 {
        let list = sources
            .iter()
            .map(|(e, v)| format!("{} ({v} V)", c.pin_label(e)))
            .collect::<Vec<_>>()
            .join(", ");
        c.push((
            Level::Error,
            "mixed_sources",
            nodes.clone(),
            all.clone(),
            format!("Different supplies joined: {list}"),
            format!("Соединены разные напряжения питания: {list}"),
        ));
    }

    let ctrl_pins: Vec<(End, f64)> = pins
        .iter()
        .filter(|(e, p)| p.kind == PinType::Io && c.is_controller(&e.node))
        .map(|(e, _)| {
            let io_v = c
                .def(&e.node)
                .and_then(|d| d.controller.as_ref())
                .map(|x| x.io_v)
                .unwrap_or(3.3);
            (e.clone(), io_v)
        })
        .collect();
    for (cp, io_v) in &ctrl_pins {
        let over: Option<(String, f64, bool)> = sources
            .iter()
            .find(|(_, v)| *v > io_v + 0.3)
            .map(|(e, v)| (c.pin_label(e), *v, true))
            .or_else(|| {
                pins.iter()
                    .find(|(e, p)| {
                        p.kind == PinType::Io
                            && p.output
                            && !c.is_controller(&e.node)
                            && p.v > io_v + 0.3
                    })
                    .map(|(e, p)| (c.pin_label(e), p.v, true))
            })
            .or_else(|| {
                pins.iter()
                    .find(|(_, p)| p.pullup && p.v > io_v + 0.3)
                    .map(|(e, p)| (c.pin_label(e), p.v, false))
            });
        if let Some((from, v, hard)) = over {
            let target = c.pin_label(cp);
            if hard {
                c.push((
                    Level::Error,
                    "overvoltage_pin",
                    nodes.clone(),
                    vec![cp.clone()],
                    format!("{v} V from {from} reaches {target}, a {io_v} V pin: it will be damaged. Use a level shifter or a divider."),
                    format!("{v} В с {from} попадает на {target} — вывод на {io_v} В, он сгорит. Нужен преобразователь уровней или делитель."),
                ));
            } else {
                c.push((
                    Level::Warning,
                    "pullup_5v",
                    nodes.clone(),
                    vec![cp.clone()],
                    format!("{from} is pulled up to {v} V, but {target} is a {io_v} V pin: remove the module's pull-ups or use a level shifter."),
                    format!("{from} подтянут к {v} В, а {target} — вывод на {io_v} В: уберите подтяжки модуля или поставьте преобразователь уровней."),
                ));
            }
        }
    }

    let drivers: Vec<End> = pins
        .iter()
        .filter(|(e, p)| {
            (p.kind == PinType::Io && p.output && !c.is_controller(&e.node)) || outputs.contains(e)
        })
        .map(|(e, _)| e.clone())
        .collect();
    if drivers.len() > 1 {
        let list = drivers
            .iter()
            .map(|e| c.pin_label(e))
            .collect::<Vec<_>>()
            .join(", ");
        c.push((
            Level::Error,
            "two_outputs",
            nodes.clone(),
            drivers.clone(),
            format!("Several outputs drive one wire: {list}. When they disagree, a pin burns out."),
            format!("Несколько выходов на одном проводе: {list}. Если они выставят разные уровни, вывод сгорит."),
        ));
    }
    if !sources.is_empty() || !grounds.is_empty() {
        for d in drivers.iter().filter(|e| outputs.contains(e)) {
            let l = c.pin_label(d);
            c.push((
                Level::Error,
                "output_to_rail",
                nodes.clone(),
                vec![d.clone()],
                format!("{l} is an output wired straight to power or ground"),
                format!("{l} — выход, соединённый прямо с питанием или землёй"),
            ));
        }
    }
}

fn is_contact(p: &PinDef) -> bool {
    p.funcs.iter().any(|f| f == "CONTACT")
}

/// Power pins that are not a supply input: switch contacts, a driver's motor outputs, a
/// 5 V regulator output.
fn is_passive(p: &PinDef) -> bool {
    p.funcs
        .iter()
        .any(|f| f == "CONTACT" || f == "MOTOR" || f == "AUX")
}

/// Does a part's signal reach this controller: straight, through a voltage divider, or
/// through an ADC on the controller's I2C bus?
fn reaches(c: &Ctx, node: &str, ctrl: &str) -> bool {
    let Some(d) = c.def(node) else { return false };
    d.pins.iter().filter(|p| p.kind == PinType::Io).any(|p| {
        c.nets.peers(&end(node, &p.id)).any(|x| {
            x.node == ctrl
                || match c.def(&x.node).map(|d| d.sim.as_str()) {
                    Some("divider") if x.pin == "IN" => {
                        c.nets.peers(&end(&x.node, "OUT")).any(|y| y.node == ctrl)
                    }
                    Some("adc") => c.nets.peers(&end(&x.node, "SDA")).any(|y| y.node == ctrl),
                    _ => false,
                }
        })
    })
}

/// Loads on GPIO pins, analog sensors on boards without an ADC, LED strips at 5 V.
fn drives(c: &mut Ctx) {
    let ids: Vec<String> = c.sys.nodes.iter().map(|n| n.id.clone()).collect();
    for id in ids {
        let Some(def) = c.def(&id) else { continue };
        let l = c.label(&id);
        // A motor, a pump, a lock straight on a GPIO pin.
        if matches!(def.sim.as_str(), "load" | "motor") {
            for p in def.pins.iter().filter(|p| p.kind == PinType::Power) {
                let e = end(&id, &p.id);
                let gpio = c.nets.peers(&e).find(|x| {
                    c.is_controller(&x.node) && c.pin(x).is_some_and(|q| q.kind == PinType::Io)
                });
                if let Some(g) = gpio.cloned() {
                    let gl = c.pin_label(&g);
                    c.push((
                        Level::Error,
                        "load_on_gpio",
                        vec![id.clone(), g.node.clone()],
                        vec![e, g],
                        format!("{l} is powered from {gl}: a GPIO pin gives a few milliamps and burns out. Switch it with a relay, a MOSFET or a motor driver."),
                        format!("{l} питается от {gl}: вывод GPIO даёт единицы миллиампер и сгорит. Включайте через реле, MOSFET или драйвер мотора."),
                    ));
                }
            }
        }
        // An analog output on a board that has no ADC.
        for p in def
            .pins
            .iter()
            .filter(|p| p.funcs.iter().any(|f| f == "AOUT"))
        {
            let e = end(&id, &p.id);
            let hit = c.nets.peers(&e).find(|x| {
                c.def(&x.node)
                    .and_then(|d| d.controller.as_ref())
                    .is_some_and(|k| k.lang == "python" || k.lang == "none")
            });
            if let Some(x) = hit.cloned() {
                let xl = c.pin_label(&x);
                c.push((
                    Level::Warning,
                    "analog_no_adc",
                    vec![id.clone(), x.node.clone()],
                    vec![e, x],
                    format!("{l} gives an analog voltage, but {xl} only reads 0 or 1: a Raspberry Pi has no ADC. Read it through an ADS1115."),
                    format!("{l} выдаёт аналоговое напряжение, а {xl} читает только 0 или 1: у Raspberry Pi нет АЦП. Подключите через ADS1115."),
                ));
            }
        }
        // WS2812 data at 3.3 V while the strip runs at 5 V.
        if def.sim == "pixels" {
            let supply = def
                .pins
                .iter()
                .filter(|p| p.kind == PinType::Power)
                .find_map(|p| {
                    let n = c.nets.net_of(&end(&id, &p.id))?;
                    c.nets.nets[n].iter().find_map(|x| {
                        c.pin(x)
                            .filter(|q| q.kind == PinType::Power && q.source)
                            .map(|q| q.v)
                    })
                });
            let din = end(&id, "DIN");
            let ctl = c.nets.peers(&din).find_map(|x| {
                let k = c.def(&x.node)?.controller.as_ref()?;
                Some((x.clone(), k.io_v))
            });
            if let (Some(v), Some((x, io))) = (supply, ctl)
                && v >= 4.5
                && io < 3.5
            {
                let xl = c.pin_label(&x);
                c.push((
                    Level::Info,
                    "pixels_level",
                    vec![id.clone()],
                    vec![din],
                    format!("{l} runs at {v} V and gets its data at {io} V from {xl}: most strips take it, a level shifter (74AHCT125) makes it sure."),
                    format!("{l} питается от {v} В, а данные получает уровнем {io} В от {xl}: большинству лент хватает, преобразователь уровней (74AHCT125) — надёжнее."),
                ));
            }
        }
    }
}

/// Nets a relay's contacts can join to this one (COM ↔ NO), one hop.
fn through_contacts(c: &Ctx, net: usize) -> Vec<usize> {
    c.nets.nets[net]
        .iter()
        .filter(|e| c.pin(e).is_some_and(is_contact))
        .flat_map(|e| {
            c.def(&e.node)
                .into_iter()
                .flat_map(|d| d.pins.iter())
                .filter(|q| is_contact(q) && q.id != e.pin)
                .filter_map(|q| c.nets.net_of(&end(&e.node, &q.id)))
                .collect::<Vec<_>>()
        })
        .filter(|x| *x != net)
        .collect()
}

/// Is this net tied to a ground the system has (a controller's or a supply's)?
fn grounded(c: &Ctx, net: usize) -> bool {
    c.nets.nets[net].iter().any(|e| {
        c.pin(e).is_some_and(|p| p.kind == PinType::Ground)
            && (c.is_controller(&e.node) || c.def(&e.node).is_some_and(|d| d.source.is_some()))
    })
}

fn rail_net(c: &Ctx, node: &str, volts: f64) -> Option<usize> {
    c.def(node)?
        .pins
        .iter()
        .find(|p| p.kind == PinType::Power && p.source && (p.v - volts).abs() < 0.05)
        .and_then(|p| c.nets.net_of(&end(node, &p.id)))
}

fn power(c: &mut Ctx) {
    let ids: Vec<String> = c.sys.nodes.iter().map(|n| n.id.clone()).collect();
    for id in ids {
        let Some(def) = c.def(&id) else { continue };
        // A breadboard's holes are only joins: an empty hole is not a missing wire.
        if def.is_controller() || def.source.is_some() || def.sim == "breadboard" {
            continue;
        }
        for p in &def.pins {
            let e = end(&id, &p.id);
            let Some(net) = c.nets.net_of(&e) else {
                continue;
            };
            let l = c.pin_label(&e);
            match p.kind {
                PinType::Power if !p.source && !is_passive(p) => {
                    let find_src = |net: usize| {
                        c.nets.nets[net].iter().find_map(|x| {
                            c.pin(x)
                                .filter(|q| q.kind == PinType::Power && q.source)
                                .map(|q| q.v)
                        })
                    };
                    let src: Option<f64> = find_src(net)
                        .or_else(|| through_contacts(c, net).into_iter().find_map(find_src));
                    match src {
                        None => c.push((
                            Level::Warning,
                            "no_power",
                            vec![id.clone()],
                            vec![e.clone()],
                            format!("{l} has no supply wired"),
                            format!("{l}: не подключено питание"),
                        )),
                        Some(v) => {
                            if let Some(max) = p.v_max.filter(|m| v > *m) {
                                c.push((
                                    Level::Error,
                                    "overvoltage_supply",
                                    vec![id.clone()],
                                    vec![e.clone()],
                                    format!("{l} gets {v} V, its maximum is {max} V"),
                                    format!("На {l} подано {v} В, а допустимо не больше {max} В"),
                                ));
                            } else if let Some(min) = p.v_min.filter(|m| v < *m) {
                                c.push((
                                    Level::Warning,
                                    "undervoltage_supply",
                                    vec![id.clone()],
                                    vec![e.clone()],
                                    format!("{l} gets {v} V and needs at least {min} V: it may not work"),
                                    format!("На {l} подано {v} В, а нужно от {min} В: может не заработать"),
                                ));
                            }
                        }
                    }
                }
                PinType::Ground => {
                    if !grounded(c, net) {
                        c.push((
                            Level::Warning,
                            "no_ground",
                            vec![id.clone()],
                            vec![e.clone()],
                            format!("{l} is not wired to the ground of a board or a supply"),
                            format!("{l} не соединён с землёй платы или блока питания"),
                        ));
                        continue;
                    }
                    // The controllers it talks to must share this ground.
                    let ctrls: BTreeSet<String> = def
                        .pins
                        .iter()
                        .filter(|q| q.kind == PinType::Io)
                        .flat_map(|q| {
                            c.nets
                                .peers(&end(&id, &q.id))
                                .map(|x| x.node.clone())
                                .collect::<Vec<_>>()
                        })
                        .filter(|x| c.is_controller(x))
                        .collect();
                    for ctrl in ctrls {
                        let shares = c.def(&ctrl).is_some_and(|d| {
                            d.pins
                                .iter()
                                .filter(|q| q.kind == PinType::Ground)
                                .any(|q| c.nets.net_of(&end(&ctrl, &q.id)) == Some(net))
                        });
                        if !shares {
                            let (a, b) = (c.label(&id), c.label(&ctrl));
                            c.push((
                                Level::Warning,
                                "no_common_ground",
                                vec![id.clone(), ctrl.clone()],
                                vec![e.clone()],
                                format!("{a} and {b} have no common ground: signals between them are not defined"),
                                format!("У {a} и {b} нет общей земли: сигналы между ними не определены"),
                            ));
                        }
                    }
                }
                PinType::Io if !c.nets.wired(&e) => {
                    c.push((
                        Level::Info,
                        "unwired",
                        vec![id.clone()],
                        vec![e.clone()],
                        format!("{l} is not wired"),
                        format!("{l} никуда не подключён"),
                    ));
                }
                _ => {}
            }
        }
    }
}

fn i2c(c: &mut Ctx) {
    let mut buses: BTreeMap<usize, Vec<(String, u8)>> = BTreeMap::new();
    let ids: Vec<String> = c.sys.nodes.iter().map(|n| n.id.clone()).collect();
    for id in ids {
        let Some(def) = c.def(&id) else { continue };
        if def.i2c.is_empty() {
            continue;
        }
        let addr = c
            .node(&id)
            .and_then(|n| n.props.get("address"))
            .and_then(|v| v.as_u64())
            .map(|a| a as u8)
            .unwrap_or(def.i2c[0]);
        for func in ["SDA", "SCL"] {
            let e = end(&id, func);
            if def.pin(func).is_none() || !c.nets.wired(&e) {
                continue;
            }
            let ctrl_pins: Vec<End> = c
                .nets
                .peers(&e)
                .filter(|x| c.is_controller(&x.node))
                .cloned()
                .collect();
            let l = c.pin_label(&e);
            if ctrl_pins.is_empty() {
                c.push((
                    Level::Error,
                    "i2c_no_controller",
                    vec![id.clone()],
                    vec![e.clone()],
                    format!("{l} does not reach a controller"),
                    format!("{l} не доходит до контроллера"),
                ));
            }
            for cp in ctrl_pins {
                let any = c
                    .def(&cp.node)
                    .and_then(|d| d.controller.as_ref())
                    .is_some_and(|x| x.any_pin_i2c);
                let has = c
                    .pin(&cp)
                    .is_some_and(|p| p.funcs.iter().any(|f| f == func));
                if !any && !has {
                    let t = c.pin_label(&cp);
                    c.push((
                        Level::Error,
                        "i2c_wrong_pin",
                        vec![id.clone(), cp.node.clone()],
                        vec![e.clone(), cp.clone()],
                        format!("{l} is wired to {t}, which is not an {func} pin of this board"),
                        format!("{l} подключён к {t}, а это не вывод {func} этой платы"),
                    ));
                }
            }
        }
        let sda = end(&id, "SDA");
        if c.nets.wired(&sda)
            && let Some(net) = c.nets.net_of(&sda)
        {
            buses.entry(net).or_default().push((id.clone(), addr));
        }
    }
    for devices in buses.values() {
        let mut seen: BTreeMap<u8, &String> = BTreeMap::new();
        for (id, addr) in devices {
            if let Some(first) = seen.get(addr) {
                let (a, b) = (c.label(first), c.label(id));
                let other = c
                    .def(id)
                    .and_then(|d| d.i2c.iter().find(|x| *x != addr))
                    .map(|x| format!(" (0x{x:02x})"))
                    .unwrap_or_default();
                let nodes = vec![(*first).clone(), id.clone()];
                c.push((
                    Level::Error,
                    "i2c_conflict",
                    nodes,
                    vec![],
                    format!("{a} and {b} both answer on 0x{addr:02x} on one I2C bus: change one address{other}"),
                    format!("{a} и {b} отвечают на одном адресе 0x{addr:02x} одной шины I2C: смените адрес одного из них{other}"),
                ));
            } else {
                seen.insert(*addr, id);
            }
        }
    }
}

/// What the parts powered from this net draw (controllers not counted).
fn consumers(c: &Ctx, net: usize) -> f64 {
    let mut seen = BTreeSet::new();
    c.nets.nets[net]
        .iter()
        .filter(|e| {
            c.pin(e)
                .is_some_and(|p| p.kind == PinType::Power && !p.source && !is_contact(p))
                && !c.is_controller(&e.node)
        })
        .filter(|e| seen.insert(e.node.clone()))
        .filter_map(|e| c.def(&e.node))
        .map(|d| d.supply_ma)
        .sum()
}

fn currents(c: &mut Ctx) {
    let ids: Vec<String> = c
        .sys
        .nodes
        .iter()
        .filter(|n| c.is_controller(&n.id))
        .map(|n| n.id.clone())
        .collect();
    for id in ids {
        let Some(def) = c.def(&id) else { continue };
        let Some(ctl) = &def.controller else { continue };
        let mut total = 0.0;
        for p in def.pins.iter().filter(|p| p.kind == PinType::Io) {
            let e = end(&id, &p.id);
            let load: f64 = c
                .nets
                .peers(&e)
                .filter(|x| x.node != id)
                .filter_map(|x| c.def(&x.node).zip(c.pin(x)))
                .filter(|(_, q)| q.kind == PinType::Io && !q.output)
                .map(|(d, _)| d.gpio_load_ma)
                .sum();
            total += load;
            if ctl.pin_max_ma > 0.0 && load > ctl.pin_max_ma {
                let l = c.pin_label(&e);
                c.push((
                    Level::Warning,
                    "pin_current",
                    vec![id.clone()],
                    vec![e.clone()],
                    format!("{l} would give about {load} mA, more than the {} mA a pin can: drive it through a transistor", ctl.pin_max_ma),
                    format!("{l} должен отдать около {load} мА, а вывод выдерживает {} мА: подключите через транзистор", ctl.pin_max_ma),
                ));
            }
        }
        if ctl.total_max_ma > 0.0 && total > ctl.total_max_ma {
            let l = c.label(&id);
            c.push((
                Level::Warning,
                "total_current",
                vec![id.clone()],
                vec![],
                format!(
                    "{l}: all pins together would give {total} mA, more than {} mA",
                    ctl.total_max_ma
                ),
                format!(
                    "{l}: все выводы вместе отдадут {total} мА, больше допустимых {} мА",
                    ctl.total_max_ma
                ),
            ));
        }
        if ctl.rail_ma > 0.0
            && let Some(net) = rail_net(c, &id, 3.3)
        {
            let draw = consumers(c, net);
            if draw > ctl.rail_ma {
                let l = c.label(&id);
                c.push((
                    Level::Warning,
                    "rail_budget",
                    vec![id.clone()],
                    vec![],
                    format!("{l}: parts on its 3.3 V pins draw about {draw} mA, more than about {} mA it gives", ctl.rail_ma),
                    format!("{l}: детали на выводах 3,3 В берут около {draw} мА, а плата даёт примерно {} мА", ctl.rail_ma),
                ));
            }
        }
    }
}

fn supplies(c: &mut Ctx) {
    let ids: Vec<String> = c
        .sys
        .nodes
        .iter()
        .filter(|n| c.def(&n.id).is_some_and(|d| d.source.is_some()))
        .map(|n| n.id.clone())
        .collect();
    for id in ids {
        let Some(def) = c.def(&id) else { continue };
        let Some(src) = &def.source else { continue };
        let Some(out) = def.pins.iter().find(|p| p.source) else {
            continue;
        };
        let Some(net) = c.nets.net_of(&end(&id, &out.id)) else {
            continue;
        };
        let mut total = consumers(c, net)
            + through_contacts(c, net)
                .into_iter()
                .map(|n| consumers(c, n))
                .sum::<f64>();
        let boards: BTreeSet<String> = c.nets.nets[net]
            .iter()
            .filter(|e| c.is_controller(&e.node))
            .map(|e| e.node.clone())
            .collect();
        for b in &boards {
            total += c.def(b).map(|d| d.supply_ma).unwrap_or_default();
            if let Some(rail) = rail_net(c, b, 3.3) {
                total += consumers(c, rail);
            }
        }
        let l = c.label(&id);
        if total > src.max_ma {
            c.push((
                Level::Error,
                "psu_budget",
                vec![id.clone()],
                vec![],
                format!(
                    "{l} gives {} mA, but the system draws about {total} mA",
                    src.max_ma
                ),
                format!(
                    "{l} даёт {} мА, а система берёт около {total} мА",
                    src.max_ma
                ),
            ));
        }
        if let Some(cap) = src.capacity_mah
            && total > 0.0
        {
            let wh = cap * src.cell_v.unwrap_or(src.v) / 1000.0 * src.efficiency.unwrap_or(1.0);
            let hours = wh / (src.v * total / 1000.0);
            c.push((
                Level::Info,
                "battery_runtime",
                vec![id.clone()],
                vec![],
                format!("{l}: about {hours:.1} h at about {total} mA"),
                format!("{l}: примерно {hours:.1} ч при токе около {total} мА"),
            ));
        }
    }
}

fn esp_pins(c: &mut Ctx, outputs: &BTreeSet<End>) {
    let mut found = Vec::new();
    for n in &c.sys.nodes {
        let Some(def) = c.def(&n.id) else { continue };
        if def.controller.as_ref().and_then(|x| x.esp_chip).is_none() {
            continue;
        }
        for p in &def.pins {
            let Some(role) = p.role.as_deref() else {
                continue;
            };
            let e = end(&n.id, &p.id);
            let is_out = outputs.contains(&e);
            if c.nets.wired(&e) || is_out {
                found.push((role.to_owned(), e, is_out));
            }
        }
    }
    for (role, e, is_out) in found {
        let l = c.pin_label(&e);
        let nodes = vec![e.node.clone()];
        let f: Option<F> = match role.as_str() {
            "flash" => Some((
                Level::Error,
                "esp_flash_pin",
                nodes,
                vec![e],
                format!("{l} belongs to the module's flash memory: using it crashes the chip"),
                format!("{l} занят flash-памятью модуля: если его использовать, чип упадёт"),
            )),
            "strapping" => Some((
                Level::Warning,
                "esp_strapping",
                nodes,
                vec![e],
                format!(
                    "{l} is a strapping pin: what is wired to it must not pull it the wrong way at reset, or the board will not boot"
                ),
                format!(
                    "{l} — strapping-пин: подключённое к нему не должно тянуть уровень не туда при перезапуске, иначе плата не загрузится"
                ),
            )),
            "inputOnly" if is_out => Some((
                Level::Error,
                "esp_input_only",
                nodes,
                vec![e],
                format!("{l} can only be an input, but a rule drives it"),
                format!("{l} может быть только входом, а правило делает его выходом"),
            )),
            "usb" => Some((
                Level::Warning,
                "esp_usb_pin",
                nodes,
                vec![e],
                format!("{l} is the chip's USB: using it drops the USB connection to the computer"),
                format!(
                    "{l} — USB самого чипа: если его занять, пропадёт связь с компьютером по USB"
                ),
            )),
            "console" => Some((
                Level::Info,
                "esp_console_pin",
                nodes,
                vec![e],
                format!("{l} carries the serial console and the REPL"),
                format!("{l} — последовательная консоль и REPL"),
            )),
            _ => None,
        };
        if let Some(f) = f {
            c.push(f);
        }
    }
}

/// Linked to an MQTT broker by an MQTT, Wi-Fi or Ethernet link.
pub fn linked_to_broker(sys: &System, lib: &[PartDef], node: &str) -> bool {
    let is_broker = |id: &str| {
        sys.node(id)
            .and_then(|n| crate::parts::find(lib, &n.part))
            .is_some_and(|d| d.sim == "broker")
    };
    sys.links.iter().any(|l| {
        matches!(l.kind, LinkKind::Mqtt | LinkKind::Wifi | LinkKind::Ethernet)
            && (l.a == node || l.b == node)
            && (is_broker(&l.a) || is_broker(&l.b))
    })
}

fn rules(c: &mut Ctx) {
    let lib: Vec<PartDef> = c.defs.values().map(|d| (*d).clone()).collect();
    for r in &c.sys.rules.clone() {
        let rl = if r.name.is_empty() {
            r.id.clone()
        } else {
            r.name.clone()
        };
        let Some(def) = c.def(&r.node) else {
            c.push((
                Level::Error,
                "rule_no_node",
                vec![],
                vec![],
                format!("Rule \"{rl}\": its board is gone"),
                format!("Правило «{rl}»: его платы больше нет"),
            ));
            continue;
        };
        let nl = c.label(&r.node);
        let Some(ctl) = &def.controller else {
            c.push((
                Level::Error,
                "rule_not_controller",
                vec![r.node.clone()],
                vec![],
                format!("Rule \"{rl}\": {nl} does not run programs"),
                format!("Правило «{rl}»: {nl} не выполняет программ"),
            ));
            continue;
        };
        let mut pins: Vec<String> = r
            .then
            .iter()
            .filter_map(|a| match a {
                Action::Set { pin, .. } | Action::Toggle { pin, .. } | Action::Pwm { pin, .. } => {
                    Some(pin.clone())
                }
                _ => None,
            })
            .chain(r.only_if.iter().filter_map(|c| match c {
                Cond::Pin { pin, .. } => Some(pin.clone()),
                _ => None,
            }))
            .collect();
        if let Trigger::Pin { pin, .. } = &r.when {
            pins.push(pin.clone());
        }
        for pin in pins {
            let e = end(&r.node, &pin);
            match def.pin(&pin) {
                Some(p) if p.kind == PinType::Io => {
                    if !c.nets.wired(&e) {
                        c.push((
                            Level::Warning,
                            "rule_pin_unwired",
                            vec![r.node.clone()],
                            vec![e],
                            format!("Rule \"{rl}\" uses {nl}.{pin}, which is not wired"),
                            format!(
                                "Правило «{rl}» использует {nl}.{pin}, а он никуда не подключён"
                            ),
                        ));
                    }
                }
                _ => c.push((
                    Level::Error,
                    "rule_bad_pin",
                    vec![r.node.clone()],
                    vec![],
                    format!("Rule \"{rl}\": {nl} has no GPIO pin {pin}"),
                    format!("Правило «{rl}»: у {nl} нет GPIO-вывода {pin}"),
                )),
            }
        }
        let mqtt = matches!(r.when, Trigger::Mqtt { .. })
            || r.then.iter().any(|a| matches!(a, Action::Publish { .. }));
        if mqtt {
            if !ctl.network {
                c.push((
                    Level::Error,
                    "no_network",
                    vec![r.node.clone()],
                    vec![],
                    format!("Rule \"{rl}\" uses MQTT, but {nl} has no network"),
                    format!("Правило «{rl}» использует MQTT, а у {nl} нет сети"),
                ));
            } else if !linked_to_broker(c.sys, &lib, &r.node) {
                c.push((
                    Level::Warning,
                    "mqtt_no_broker",
                    vec![r.node.clone()],
                    vec![],
                    format!("Rule \"{rl}\" uses MQTT, but {nl} is not linked to an MQTT broker"),
                    format!("Правило «{rl}» использует MQTT, а {nl} не связан с MQTT-брокером"),
                ));
            }
        }
        let mut sensed: Vec<(String, Option<String>)> = r
            .only_if
            .iter()
            .filter_map(|c| match c {
                Cond::Sensor {
                    sensor, quantity, ..
                } => Some((sensor.clone(), Some(quantity.clone()))),
                _ => None,
            })
            .collect();
        match &r.when {
            Trigger::Sensor {
                sensor, quantity, ..
            } => sensed.push((sensor.clone(), Some(quantity.clone()))),
            Trigger::Card { sensor, .. } => sensed.push((sensor.clone(), None)),
            _ => {}
        }
        for (sensor, quantity) in &sensed {
            match c.def(sensor) {
                None => c.push((
                    Level::Error,
                    "sensor_missing",
                    vec![r.node.clone()],
                    vec![],
                    format!("Rule \"{rl}\": its sensor is gone"),
                    format!("Правило «{rl}»: его датчика больше нет"),
                )),
                Some(sd) => {
                    let sl = c.label(sensor);
                    if let Some(quantity) = quantity
                        .as_ref()
                        .filter(|q| !sd.quantities.iter().any(|x| &x.id == *q))
                    {
                        c.push((
                            Level::Error,
                            "sensor_quantity",
                            vec![sensor.clone()],
                            vec![],
                            format!("Rule \"{rl}\": {sl} does not measure {quantity}"),
                            format!("Правило «{rl}»: {sl} не измеряет {quantity}"),
                        ));
                    }
                    if !reaches(c, sensor, &r.node) {
                        c.push((
                            Level::Warning,
                            "sensor_not_wired",
                            vec![sensor.clone(), r.node.clone()],
                            vec![],
                            format!("Rule \"{rl}\": {sl} is not wired to {nl}"),
                            format!("Правило «{rl}»: {sl} не подключён к {nl}"),
                        ));
                    }
                }
            }
        }
        for a in &r.then {
            match a {
                Action::Send { to, .. } => {
                    let linked =
                        c.sys.links.iter().any(|l| {
                            (l.a == r.node && &l.b == to) || (&l.a == to && l.b == r.node)
                        }) || c.sys.wires.iter().any(|w| {
                            (w.a.node == r.node && &w.b.node == to)
                                || (&w.a.node == to && w.b.node == r.node)
                        });
                    if !linked {
                        let tl = c.label(to);
                        c.push((
                            Level::Warning,
                            "send_no_link",
                            vec![r.node.clone(), to.clone()],
                            vec![],
                            format!("Rule \"{rl}\" sends to {tl}, but they are not linked"),
                            format!("Правило «{rl}» отправляет сообщение {tl}, а они не связаны"),
                        ));
                    }
                }
                Action::Value { target, .. }
                | Action::Pixels { target, .. }
                | Action::Step { target, .. }
                    if c.node(target).is_none() =>
                {
                    c.push((
                        Level::Error,
                        "value_no_target",
                        vec![r.node.clone()],
                        vec![],
                        format!("Rule \"{rl}\": its target is gone"),
                        format!("Правило «{rl}»: цели больше нет"),
                    ))
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Node, Wire};
    use crate::parts::builtin;

    fn node(id: &str, part: &str) -> Node {
        Node {
            id: id.into(),
            part: part.into(),
            label: id.into(),
            x: 0.0,
            y: 0.0,
            rot: 0,
            props: Default::default(),
            binding: None,
        }
    }
    fn wire(sys: &mut System, a: (&str, &str), b: (&str, &str)) {
        let id = sys.next_id("w");
        sys.wires.push(Wire {
            id,
            a: end(a.0, a.1),
            b: end(b.0, b.1),
            points: vec![],
            color: None,
            plug: false,
        });
    }
    fn codes(sys: &System) -> Vec<&'static str> {
        run(sys, &builtin()).into_iter().map(|f| f.code).collect()
    }

    #[test]
    fn five_volts_on_a_gpio() {
        let mut s = System::new("t");
        s.nodes.push(node("pi", "rpi5"));
        wire(&mut s, ("pi", "5V-2"), ("pi", "GPIO17"));
        assert!(codes(&s).contains(&"overvoltage_pin"));
    }

    #[test]
    fn hcsr04_echo_needs_a_divider() {
        let mut s = System::new("t");
        s.nodes.push(node("pi", "rpi5"));
        s.nodes.push(node("d", "hcsr04"));
        wire(&mut s, ("d", "ECHO"), ("pi", "GPIO24"));
        wire(&mut s, ("d", "VCC"), ("pi", "5V-4"));
        wire(&mut s, ("d", "GND"), ("pi", "GND-6"));
        assert!(codes(&s).contains(&"overvoltage_pin"));
    }

    #[test]
    fn shorts_and_grounds() {
        let mut s = System::new("t");
        s.nodes.push(node("pi", "rpi5"));
        wire(&mut s, ("pi", "3V3-1"), ("pi", "GND-9"));
        assert!(codes(&s).contains(&"short"));

        let mut s = System::new("t");
        s.nodes.push(node("pi", "rpi5"));
        s.nodes.push(node("led", "led"));
        wire(&mut s, ("led", "SIG"), ("pi", "GPIO17"));
        let c = codes(&s);
        assert!(c.contains(&"no_ground"), "{c:?}");
        wire(&mut s, ("led", "GND"), ("pi", "GND-39"));
        let c = codes(&s);
        assert!(
            !c.contains(&"no_ground") && !c.contains(&"no_common_ground"),
            "{c:?}"
        );
    }

    #[test]
    fn i2c_buses() {
        let mut s = System::new("t");
        s.nodes.push(node("pi", "rpi5"));
        s.nodes.push(node("a", "bme280"));
        s.nodes.push(node("b", "bme280"));
        for d in ["a", "b"] {
            wire(&mut s, (d, "SDA"), ("pi", "GPIO2"));
            wire(&mut s, (d, "SCL"), ("pi", "GPIO3"));
            wire(&mut s, (d, "VCC"), ("pi", "3V3-1"));
            wire(&mut s, (d, "GND"), ("pi", "GND-6"));
        }
        assert!(codes(&s).contains(&"i2c_conflict"));
        s.nodes[2]
            .props
            .insert("address".into(), serde_json::json!(0x77));
        let c = codes(&s);
        assert!(!c.contains(&"i2c_conflict"), "{c:?}");

        let mut s2 = System::new("t");
        s2.nodes.push(node("pi", "rpi5"));
        s2.nodes.push(node("a", "bme280"));
        wire(&mut s2, ("a", "SDA"), ("pi", "GPIO17"));
        assert!(codes(&s2).contains(&"i2c_wrong_pin"));

        let mut s3 = System::new("t");
        s3.nodes.push(node("e", "esp32-devkitc"));
        s3.nodes.push(node("a", "bme280"));
        wire(&mut s3, ("a", "SDA"), ("e", "GPIO25"));
        assert!(!codes(&s3).contains(&"i2c_wrong_pin"));
    }

    #[test]
    fn voltages_currents_and_supplies() {
        let mut s = System::new("t");
        s.nodes.push(node("pi", "rpi5"));
        s.nodes.push(node("bz", "buzzer"));
        s.nodes.push(node("bme", "bme280"));
        wire(&mut s, ("bz", "SIG"), ("pi", "GPIO18"));
        wire(&mut s, ("bme", "VCC"), ("pi", "5V-2"));
        let c = codes(&s);
        assert!(c.contains(&"pin_current"), "{c:?}");
        assert!(c.contains(&"overvoltage_supply"), "{c:?}");

        let mut s = System::new("t");
        s.nodes.push(node("bat", "battery"));
        s.nodes.push(node("e", "esp32-devkitc"));
        wire(&mut s, ("bat", "V5"), ("e", "5V"));
        wire(&mut s, ("bat", "GND"), ("e", "GND"));
        let f = run(&s, &builtin());
        let rt = f
            .iter()
            .find(|x| x.code == "battery_runtime")
            .expect("runtime");
        assert!(rt.en.contains("h at about 250 mA"), "{}", rt.en);
        s.nodes.push(node("pi", "rpi5"));
        wire(&mut s, ("bat", "V5"), ("pi", "5V-2"));
        assert!(codes(&s).contains(&"psu_budget"));
    }

    #[test]
    fn esp_flash_pins_and_fighting_outputs() {
        let mut s = System::new("t");
        s.nodes.push(node("e", "esp32-devkitc"));
        s.nodes.push(node("led", "led"));
        wire(&mut s, ("led", "SIG"), ("e", "GPIO7"));
        assert!(codes(&s).contains(&"esp_flash_pin"));

        let mut s = System::new("t");
        s.nodes.push(node("pi", "rpi5"));
        s.nodes.push(node("pir", "pir"));
        wire(&mut s, ("pir", "OUT"), ("pi", "GPIO17"));
        s.rules.push(crate::model::Rule {
            id: "r1".into(),
            node: "pi".into(),
            name: "x".into(),
            when: Trigger::Start,
            only_if: vec![],
            then: vec![Action::Set {
                pin: "GPIO17".into(),
                level: true,
                after_ms: 0,
            }],
        });
        assert!(codes(&s).contains(&"two_outputs"));
    }

    #[test]
    fn templates_are_clean() {
        for t in crate::templates::list() {
            let s = crate::templates::get(t.id).unwrap();
            let bad: Vec<_> = run(&s, &builtin())
                .into_iter()
                .filter(|f| f.level != Level::Info)
                .collect();
            assert!(bad.is_empty(), "{}: {:#?}", t.id, bad);
        }
    }
}
