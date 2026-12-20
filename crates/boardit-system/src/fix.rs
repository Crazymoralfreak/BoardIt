//! "Fix" for findings of the checks that have one safe, obvious repair:
//! a missing ground or supply wire, an I2C line on the wrong pin, an ESP pin that should not
//! be used, a 5 V signal into a 3.3 V pin. Each fix returns a new system; the caller keeps undo.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::model::{End, Node, System, Wire};
use crate::nets::Nets;
use crate::parts::{self, PartDef, PinDef, PinType};

/// Finding codes this module can repair.
pub const FIXABLE: &[&str] = &[
    "no_ground",
    "no_common_ground",
    "no_power",
    "i2c_wrong_pin",
    "esp_flash_pin",
    "esp_strapping",
    "esp_input_only",
    "esp_usb_pin",
    "overvoltage_pin",
];

fn def<'a>(sys: &System, lib: &'a [PartDef], node: &str) -> Option<&'a PartDef> {
    parts::find(lib, &sys.node(node)?.part)
}

fn pin<'a>(sys: &System, lib: &'a [PartDef], e: &End) -> Option<&'a PinDef> {
    def(sys, lib, &e.node)?.pin(&e.pin)
}

fn end(node: &str, pin: &str) -> End {
    End {
        node: node.to_owned(),
        pin: pin.to_owned(),
    }
}

fn add_wire(sys: &mut System, a: End, b: End) {
    if sys
        .wires
        .iter()
        .any(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
    {
        return;
    }
    let id = sys.next_id("w");
    sys.wires.push(Wire {
        id,
        a,
        b,
        points: vec![],
        color: None,
        plug: false,
    });
}

/// The controller a part talks to: wired to one of its signal pins, else the first one.
fn controller_of(sys: &System, lib: &[PartDef], nets: &Nets, node: &str) -> Option<String> {
    let d = def(sys, lib, node)?;
    let talks = d
        .pins
        .iter()
        .filter(|p| p.kind == PinType::Io)
        .flat_map(|p| nets.peers(&end(node, &p.id)).cloned().collect::<Vec<_>>())
        .find(|e| def(sys, lib, &e.node).is_some_and(PartDef::is_controller))
        .map(|e| e.node);
    talks.or_else(|| {
        sys.nodes
            .iter()
            .find(|n| n.id != node && parts::find(lib, &n.part).is_some_and(PartDef::is_controller))
            .map(|n| n.id.clone())
    })
}

fn ground_of(sys: &System, lib: &[PartDef], node: &str) -> Option<End> {
    def(sys, lib, node)?
        .pins
        .iter()
        .find(|p| p.kind == PinType::Ground)
        .map(|p| end(node, &p.id))
}

/// Replaces every `"pin": old` in the rules a controller runs.
fn rename_rule_pins(sys: &mut System, node: &str, old: &str, new: &str) {
    fn walk(v: &mut Value, old: &str, new: &str) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    if k == "pin" && x.as_str() == Some(old) {
                        *x = Value::String(new.to_owned());
                    } else {
                        walk(x, old, new);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, old, new)),
            _ => {}
        }
    }
    for r in sys.rules.iter_mut().filter(|r| r.node == node) {
        let Ok(mut v) = serde_json::to_value(&*r) else {
            continue;
        };
        walk(&mut v, old, new);
        if let Ok(next) = serde_json::from_value(v) {
            *r = next;
        }
    }
}

/// Moves every wire end and rule that uses `from` to the pin `to` of the same node.
fn move_pin(sys: &mut System, from: &End, to: &str) {
    for w in sys.wires.iter_mut() {
        for e in [&mut w.a, &mut w.b] {
            if e == from {
                e.pin = to.to_owned();
            }
        }
    }
    rename_rule_pins(sys, &from.node, &from.pin, to);
}

/// A free GPIO of the controller that can take over `old`'s job.
fn free_pin(sys: &System, lib: &[PartDef], nets: &Nets, old: &End) -> Option<String> {
    let d = def(sys, lib, &old.node)?;
    let was = d.pin(&old.pin)?;
    let analog = was.funcs.iter().any(|f| f.starts_with("ADC"));
    let used: BTreeSet<&str> = sys
        .wires
        .iter()
        .flat_map(|w| [&w.a, &w.b])
        .filter(|e| e.node == old.node)
        .map(|e| e.pin.as_str())
        .collect();
    d.pins
        .iter()
        .filter(|p| p.kind == PinType::Io && p.role.is_none() && p.id != old.pin)
        .filter(|p| !used.contains(p.id.as_str()) && !nets.wired(&end(&old.node, &p.id)))
        .filter(|p| !analog || p.funcs.iter().any(|f| f.starts_with("ADC")))
        // Keep the bus pins free for buses.
        .filter(|p| {
            !p.funcs.iter().any(|f| {
                matches!(
                    f.as_str(),
                    "SDA" | "SCL" | "MOSI" | "MISO" | "SCLK" | "TX" | "RX"
                )
            })
        })
        .map(|p| p.id.clone())
        .next()
        .or_else(|| {
            d.pins
                .iter()
                .filter(|p| p.kind == PinType::Io && p.role.is_none() && p.id != old.pin)
                .filter(|p| !used.contains(p.id.as_str()) && !nets.wired(&end(&old.node, &p.id)))
                .filter(|p| !analog || p.funcs.iter().any(|f| f.starts_with("ADC")))
                .map(|p| p.id.clone())
                .next()
        })
}

/// A supply pin of the controller that suits `need` (a part's power pin).
fn supply_for(sys: &System, lib: &[PartDef], ctrl: &str, need: &PinDef) -> Option<End> {
    let d = def(sys, lib, ctrl)?;
    let ok = |v: f64| {
        need.v_min.is_none_or(|m| v >= m - 0.05) && need.v_max.is_none_or(|m| v <= m + 0.05)
    };
    let mut src: Vec<&PinDef> = d
        .pins
        .iter()
        .filter(|p| p.kind == PinType::Power && p.source && ok(p.v))
        .collect();
    // The part's own voltage first, then 3.3 V (safe for the board's logic), then the rest.
    src.sort_by_key(|p| {
        (
            ((p.v - need.v).abs() > 0.05) as u8,
            ((p.v - 3.3).abs() > 0.05) as u8,
        )
    });
    src.first().map(|p| end(ctrl, &p.id))
}

/// Repairs one finding. `nodes` and `pins` are the finding's own.
pub fn apply(
    sys: &System,
    lib: &[PartDef],
    code: &str,
    nodes: &[String],
    pins: &[End],
) -> Result<System, String> {
    let mut out = sys.clone();
    let nets = Nets::build(sys, lib);
    let first = pins.first().ok_or("the finding names no pin")?;
    match code {
        "no_ground" => {
            let ctrl = controller_of(sys, lib, &nets, &first.node).ok_or("no controller")?;
            let g = ground_of(sys, lib, &ctrl).ok_or("the controller has no GND")?;
            add_wire(&mut out, first.clone(), g);
        }
        "no_common_ground" => {
            let ctrl = nodes.get(1).ok_or("no controller")?;
            let g = ground_of(sys, lib, ctrl).ok_or("the controller has no GND")?;
            add_wire(&mut out, first.clone(), g);
        }
        "no_power" => {
            let need = pin(sys, lib, first).ok_or("unknown pin")?;
            let ctrl = controller_of(sys, lib, &nets, &first.node).ok_or("no controller")?;
            let src = supply_for(sys, lib, &ctrl, need)
                .ok_or("the controller has no supply pin of a suitable voltage")?;
            add_wire(&mut out, first.clone(), src);
        }
        "i2c_wrong_pin" => {
            let cp = pins.get(1).ok_or("no controller pin")?;
            let func = first.pin.as_str();
            let d = def(sys, lib, &cp.node).ok_or("unknown controller")?;
            let to = d
                .pins
                .iter()
                .find(|p| p.funcs.iter().any(|f| f == func))
                .ok_or("the controller has no such pin")?;
            for w in out.wires.iter_mut() {
                if (w.a == *first && w.b == *cp) || (w.b == *first && w.a == *cp) {
                    for e in [&mut w.a, &mut w.b] {
                        if e == cp {
                            e.pin = to.id.clone();
                        }
                    }
                }
            }
        }
        "esp_flash_pin" | "esp_strapping" | "esp_input_only" | "esp_usb_pin" => {
            let to = free_pin(sys, lib, &nets, first).ok_or("no free pin to move to")?;
            move_pin(&mut out, first, &to);
        }
        "overvoltage_pin" => {
            // The 5 V signal wired to the controller pin: put a divider between them.
            let io_v = pin(sys, lib, first).map_or(3.3, |p| p.v);
            let (wire, from) = sys
                .wires
                .iter()
                .find_map(|w| {
                    let other = if w.a == *first {
                        &w.b
                    } else if w.b == *first {
                        &w.a
                    } else {
                        return None;
                    };
                    pin(sys, lib, other)
                        .filter(|p| p.kind == PinType::Io && p.v > io_v + 0.3)
                        .map(|_| (w.id.clone(), other.clone()))
                })
                .ok_or("the 5 V signal is not wired straight to this pin")?;
            let at = out.node(&first.node).map_or((0.0, 0.0), |n| (n.x, n.y));
            let src = out.node(&from.node).map_or(at, |n| (n.x, n.y));
            let id = out.next_id("n");
            out.nodes.push(Node {
                id: id.clone(),
                part: "divider".into(),
                label: "Divider".into(),
                x: ((at.0 + src.0) / 2.0).round(),
                y: ((at.1 + src.1) / 2.0 + 40.0).round(),
                rot: 0,
                props: Default::default(),
                binding: None,
            });
            out.wires.retain(|w| w.id != wire);
            add_wire(&mut out, from, end(&id, "IN"));
            add_wire(&mut out, end(&id, "OUT"), first.clone());
            if let Some(g) = ground_of(sys, lib, &first.node) {
                add_wire(&mut out, end(&id, "GND"), g);
            }
        }
        _ => return Err(format!("no fix for {code}")),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{check, templates};

    /// Every fix on a template with the mistake put in takes the finding away.
    #[test]
    fn fixes_take_findings_away() {
        let lib = parts::builtin();
        let mut fixed = 0;
        for t in templates::list() {
            let base = templates::get(t.id).expect("template");
            // Break it in every way a fix covers, one at a time.
            for w in base.wires.clone() {
                let mut broken = base.clone();
                broken.wires.retain(|x| x.id != w.id);
                for f in check::run(&broken, &lib) {
                    if !FIXABLE.contains(&f.code) {
                        continue;
                    }
                    let Ok(next) = apply(&broken, &lib, f.code, &f.nodes, &f.pins) else {
                        continue;
                    };
                    let after = check::run(&next, &lib);
                    assert!(
                        !after.iter().any(|g| g.code == f.code && g.pins == f.pins),
                        "{}: fixing {} on {:?} left it",
                        t.id,
                        f.code,
                        f.pins
                    );
                    fixed += 1;
                }
            }
        }
        assert!(fixed > 10, "only {fixed} fixes tried");
    }

    #[test]
    fn a_moved_pin_takes_its_rules_along() {
        // A rule that uses a wired pin of its controller, in any template.
        let (mut sys, i, used) = templates::list()
            .into_iter()
            .filter_map(|t| templates::get(t.id))
            .find_map(|s| {
                s.rules.iter().enumerate().find_map(|(i, r)| {
                    let v = serde_json::to_string(r).unwrap();
                    s.wires
                        .iter()
                        .flat_map(|w| [&w.a, &w.b])
                        .find(|e| e.node == r.node && v.contains(&format!("\"pin\":\"{}\"", e.pin)))
                        .cloned()
                        .map(|e| (s.clone(), i, e))
                })
            })
            .expect("a template rule that uses a pin");
        move_pin(&mut sys, &used, "ZZ9");
        let after = serde_json::to_string(&sys.rules[i]).unwrap();
        assert!(after.contains("\"pin\":\"ZZ9\""));
        assert!(!after.contains(&format!("\"pin\":\"{}\"", used.pin)));
        assert!(
            sys.wires
                .iter()
                .any(|w| w.a.pin == "ZZ9" || w.b.pin == "ZZ9")
        );
    }
}
