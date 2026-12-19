//! Validated changes to a system, for agents (MCP) and the app: a part must exist in the
//! library, a wire must join real pins, a link must join real nodes.

use std::path::Path;

use serde_json::Value;

use crate::model::{End, Link, LinkKind, Node, Rule, System, Wire};
use crate::parts::PartDef;

/// Built-in parts plus the user's own from `<data>/parts`.
pub fn library(data_dir: &Path) -> (Vec<PartDef>, Vec<String>) {
    crate::parts::library(Some(&data_dir.join("parts")))
}

pub fn add_node(
    sys: &mut System,
    lib: &[PartDef],
    part: &str,
    label: Option<&str>,
    at: Option<(f64, f64)>,
    props: Option<&Value>,
) -> Result<String, String> {
    let def = crate::parts::find(lib, part).ok_or_else(|| {
        format!("no part \"{part}\" in the library: see system_list for the part ids")
    })?;
    let id = sys.next_id("n");
    let (x, y) = at.unwrap_or_else(|| {
        let i = sys.nodes.len() as f64;
        (80.0 + (i % 4.0) * 280.0, 60.0 + (i / 4.0).floor() * 260.0)
    });
    let mut n = Node {
        id: id.clone(),
        part: part.to_owned(),
        label: label.map(str::to_owned).unwrap_or_else(|| def.name.clone()),
        x,
        y,
        rot: 0,
        props: Default::default(),
        binding: None,
    };
    if let Some(Value::Object(m)) = props {
        for (k, v) in m {
            n.props.insert(k.clone(), v.clone());
        }
    }
    sys.nodes.push(n);
    Ok(id)
}

/// "n1.GPIO17" → End, checked against the library.
pub fn end(sys: &System, lib: &[PartDef], text: &str) -> Result<End, String> {
    let (node, pin) = text
        .split_once('.')
        .ok_or_else(|| format!("\"{text}\": write a pin as node.pin, e.g. n1.GPIO17"))?;
    let n = sys
        .node(node)
        .ok_or_else(|| format!("no node \"{node}\" in this system"))?;
    let def = crate::parts::find(lib, &n.part)
        .ok_or_else(|| format!("{node}: unknown part {}", n.part))?;
    if def.pin(pin).is_none() {
        let pins: Vec<&str> = def.pins.iter().map(|p| p.id.as_str()).collect();
        return Err(format!(
            "{} ({}) has no pin \"{pin}\"; its pins: {}",
            n.label,
            n.part,
            pins.join(", ")
        ));
    }
    Ok(End {
        node: node.to_owned(),
        pin: pin.to_owned(),
    })
}

pub fn wire(sys: &mut System, lib: &[PartDef], a: &str, b: &str) -> Result<String, String> {
    let (a, b) = (end(sys, lib, a)?, end(sys, lib, b)?);
    if a == b {
        return Err("a wire needs two different pins".into());
    }
    if sys
        .wires
        .iter()
        .any(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
    {
        return Err("these pins are already wired".into());
    }
    let id = sys.next_id("w");
    sys.wires.push(Wire {
        id: id.clone(),
        a,
        b,
        points: vec![],
        color: None,
        plug: false,
    });
    Ok(id)
}

pub fn link(
    sys: &mut System,
    kind: LinkKind,
    a: &str,
    b: &str,
    note: &str,
) -> Result<String, String> {
    for n in [a, b] {
        if sys.node(n).is_none() {
            return Err(format!("no node \"{n}\" in this system"));
        }
    }
    if a == b {
        return Err("a link needs two different nodes".into());
    }
    let id = sys.next_id("l");
    sys.links.push(Link {
        id: id.clone(),
        kind,
        a: a.to_owned(),
        b: b.to_owned(),
        note: note.to_owned(),
    });
    Ok(id)
}

/// A rule from JSON: {"node", "name", "when": {...}, "then": [...]} (the file format).
pub fn rule(sys: &mut System, v: &Value) -> Result<String, String> {
    let mut v = v.clone();
    let id = sys.next_id("r");
    if let Value::Object(m) = &mut v {
        m.insert("id".into(), Value::String(id.clone()));
    }
    let r: Rule = serde_json::from_value(v).map_err(|e| format!("bad rule: {e}"))?;
    if sys.node(&r.node).is_none() {
        return Err(format!("no node \"{}\" in this system", r.node));
    }
    sys.rules.push(r);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::builtin;
    use serde_json::json;

    #[test]
    fn builds_a_working_system() {
        let lib = builtin();
        let mut s = System::new("t");
        let pi = add_node(&mut s, &lib, "rpi5", None, None, None).unwrap();
        let led = add_node(&mut s, &lib, "led", Some("LED"), None, None).unwrap();
        assert!(add_node(&mut s, &lib, "nope", None, None, None).is_err());
        wire(&mut s, &lib, &format!("{led}.SIG"), &format!("{pi}.GPIO17")).unwrap();
        wire(&mut s, &lib, &format!("{led}.GND"), &format!("{pi}.GND-6")).unwrap();
        assert!(wire(&mut s, &lib, &format!("{led}.GND"), &format!("{pi}.GND-6")).is_err());
        let e = wire(&mut s, &lib, &format!("{led}.X"), &format!("{pi}.GPIO4")).unwrap_err();
        assert!(e.contains("its pins: SIG"), "{e}");
        rule(
            &mut s,
            &json!({"node": pi, "name": "on", "when": {"kind": "start"},
                    "then": [{"kind": "set", "pin": "GPIO17", "level": true}]}),
        )
        .unwrap();
        let (_, snap) = crate::sim::run_script(s.clone(), lib.clone(), &[], 50);
        assert_eq!(snap.nodes[&led]["on"], json!(true));
        assert!(
            crate::check::run(&s, &lib)
                .iter()
                .all(|f| f.level == crate::check::Level::Info)
        );
    }
}
