//! A breadboard joins what is pushed into one row, and nothing else.

use boardit_system::check::run as check;
use boardit_system::model::{Action, End, Node as SysNode, Rule, System, Trigger, Wire};
use boardit_system::nets::Nets;
use boardit_system::parts::builtin;
use boardit_system::sim::Sim;

fn node(id: &str, part: &str) -> SysNode {
    serde_json::from_value(serde_json::json!({"id": id, "part": part, "label": id, "x": 0, "y": 0}))
        .unwrap()
}

fn end(node: &str, pin: &str) -> End {
    End {
        node: node.into(),
        pin: pin.into(),
    }
}

fn wire(id: &str, a: End, b: End, plug: bool) -> Wire {
    Wire {
        id: id.into(),
        a,
        b,
        points: vec![],
        color: None,
        plug,
    }
}

/// Pi GPIO17 → a10; the LED's legs in e10 and e14; a14 → the − rail → Pi GND.
fn led_on_breadboard() -> System {
    let mut s: System = serde_json::from_value(serde_json::json!({
        "format": 3, "name": "t", "note": "", "nodes": [], "wires": [], "links": [], "rules": []
    }))
    .unwrap();
    s.nodes = vec![
        node("n1", "rpi5"),
        node("n2", "breadboard"),
        node("n3", "led"),
    ];
    s.wires = vec![
        wire("w1", end("n1", "GPIO17"), end("n2", "a10"), false),
        wire("w2", end("n3", "SIG"), end("n2", "e10"), true),
        wire("w3", end("n3", "GND"), end("n2", "e14"), true),
        wire("w4", end("n2", "a14"), end("n2", "tn3"), false),
        wire("w5", end("n2", "tn20"), end("n1", "GND-6"), false),
    ];
    s.rules = vec![Rule {
        id: "r1".into(),
        node: "n1".into(),
        name: "on".into(),
        when: Trigger::Start,
        only_if: vec![],
        then: vec![Action::Set {
            pin: "GPIO17".into(),
            level: true,
            after_ms: 0,
        }],
    }];
    s
}

#[test]
fn rows_and_rails_join_and_the_channel_does_not() {
    let lib = builtin();
    let s = led_on_breadboard();
    let nets = Nets::build(&s, &lib);
    assert!(
        nets.same(&end("n1", "GPIO17"), &end("n3", "SIG")),
        "a10–e10 is one row"
    );
    assert!(
        nets.same(&end("n3", "GND"), &end("n1", "GND-6")),
        "row 14 → − rail → GND"
    );
    assert!(
        !nets.same(&end("n2", "e10"), &end("n2", "f10")),
        "the channel splits a column"
    );
    assert!(
        !nets.same(&end("n2", "a10"), &end("n2", "a11")),
        "next column is apart"
    );
    assert!(
        !nets.same(&end("n2", "tp1"), &end("n2", "bp1")),
        "top and bottom rails apart"
    );
}

#[test]
fn an_led_on_a_breadboard_checks_clean_and_lights() {
    let lib = builtin();
    let s = led_on_breadboard();
    let bad: Vec<_> = check(&s, &lib)
        .into_iter()
        .filter(|f| f.level != boardit_system::check::Level::Info)
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    // Empty holes are not "unwired" pins: an empty breadboard says nothing.
    let board = check(&s, &lib)
        .into_iter()
        .filter(|f| f.nodes.iter().any(|n| n == "n2"))
        .count();
    assert_eq!(board, 0);
    let mut sim = Sim::new(s, lib);
    sim.advance(100);
    let snap = sim.snapshot();
    assert_eq!(
        snap.nodes["n3"]["on"],
        serde_json::Value::Bool(true),
        "LED lights"
    );
}
