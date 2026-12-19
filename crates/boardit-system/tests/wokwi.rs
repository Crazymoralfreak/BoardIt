//! Wokwi diagram.json: what the docs show opens, and every template's controller goes out
//! and comes back with the same parts and wires.

use boardit_system::{parts, templates, wokwi};

#[test]
fn opens_the_documented_example() {
    let lib = parts::builtin();
    let diagram = r#"{
      "version": 1, "author": "Uri Shaked", "editor": "wokwi",
      "parts": [
        { "type": "wokwi-arduino-uno", "id": "uno", "top": 0, "left": 0 },
        { "id": "led1", "type": "wokwi-led", "left": 100, "top": 50, "attrs": { "color": "red" } },
        { "id": "chip", "type": "wokwi-74hc595", "left": 200, "top": 50 }
      ],
      "connections": [
        ["led1:A", "uno:13", "green", []],
        ["led1:C", "uno:GND.1", "black", ["v10", "h5", "*", "v-15", "h10"]],
        ["uno:TX", "$serialMonitor:RX", "", []],
        ["chip:DS", "uno:2", "blue", []]
      ]
    }"#;
    let out = wokwi::import(
        "Пример",
        diagram,
        Some("void setup() {}\nvoid loop() {}\n"),
        &lib,
    )
    .unwrap();
    let s = &out.system;
    assert_eq!(s.nodes.len(), 2);
    assert_eq!(out.unknown, vec!["wokwi-74hc595".to_string()]);
    assert_eq!(out.skipped_wires, 2);
    let led = s.nodes.iter().find(|n| n.label == "led1").unwrap();
    let uno = s.nodes.iter().find(|n| n.label == "uno").unwrap();
    assert_eq!((led.part.as_str(), led.x, led.y), ("led", 100.0, 50.0));
    let pins: Vec<_> = s
        .wires
        .iter()
        .map(|w| (w.a.pin.as_str(), w.b.pin.as_str()))
        .collect();
    assert_eq!(pins, vec![("SIG", "D13"), ("GND", "GND")]);
    assert_eq!(
        s.code.get(&uno.id).map(|c| c.text.contains("loop")),
        Some(true)
    );
}

#[test]
fn templates_go_out_and_come_back() {
    let lib = parts::builtin();
    let mut seen = 0;
    for t in templates::list() {
        let sys = templates::get(t.id).unwrap();
        for ctl in wokwi::controllers(&sys) {
            let out = wokwi::export(&sys, &lib, &ctl.id).unwrap();
            let diagram = &out.files["diagram.json"];
            assert!(out.files.contains_key("main.py") || out.files.contains_key("sketch.ino"));
            let v: serde_json::Value = serde_json::from_str(diagram).unwrap();
            let parts = v["parts"].as_array().unwrap().len();
            let wires = v["connections"].as_array().unwrap().len();
            assert_eq!(parts + out.skipped.len(), sys.nodes.len(), "{}", t.id);
            assert_eq!(wires + out.skipped_wires, sys.wires.len(), "{}", t.id);
            let back = wokwi::import(&sys.name, diagram, None, &lib).unwrap();
            assert!(back.unknown.is_empty(), "{}: {:?}", t.id, back.unknown);
            assert_eq!(back.system.nodes.len(), parts, "{}", t.id);
            assert_eq!(back.system.wires.len(), wires, "{}", t.id);
            seen += 1;
        }
    }
    assert!(seen >= 3, "only {seen} controllers went to Wokwi");
}
