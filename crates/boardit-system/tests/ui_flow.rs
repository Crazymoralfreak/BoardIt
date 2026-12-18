//! The emulator driven the way the canvas drives it: start, ticks, a short click on the button.
use boardit_system::{parts, sim::Sim, templates};

#[test]
fn a_short_click_toggles_the_relay_like_the_canvas_does() {
    let lib = parts::builtin();
    let sys = templates::get("smart-relay").unwrap();
    let mut s = Sim::new(sys, lib);
    s.advance(200);
    s.input("n3", "press", 1.0);
    s.input("n3", "release", 0.0);
    s.advance(500);
    for e in s.timeline() {
        println!("{} {} {}", e.t, e.node, e.en);
    }
    assert!(!s.timeline().is_empty());
    println!("{:?}", s.snapshot().nodes["n5"]);
    assert!(
        s.snapshot().nodes["n5"]["on"] == serde_json::json!(true),
        "relay should be on"
    );
}
