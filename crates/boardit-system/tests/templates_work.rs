//! Every template does what it says: its emulation runs the scenario it ships with, and the
//! programs BoardIt writes for it compile.

use boardit_system::parts::builtin;
use boardit_system::sim::{ScriptEvent, Sim, Snapshot};
use boardit_system::templates;
use serde_json::Value;

fn sim(id: &str) -> Sim {
    Sim::new(templates::get(id).expect(id), builtin())
}

fn at(s: &mut Sim, ms: u64) -> Snapshot {
    if ms > s.now() {
        s.advance(ms - s.now());
    }
    s.snapshot()
}

fn st<'a>(s: &'a Snapshot, node: &str, key: &str) -> &'a Value {
    s.nodes[node].get(key).unwrap_or(&Value::Null)
}

fn on(s: &Snapshot, node: &str) -> bool {
    st(s, node, "on").as_bool().unwrap_or(false)
}

fn input(s: &mut Sim, ms: u64, node: &str, what: &str, value: f64) {
    if ms > s.now() {
        s.advance(ms - s.now());
    } else if s.now() == 0 {
        s.advance(0);
    }
    s.input(node, what, value);
}

#[test]
fn greenhouse() {
    let mut s = sim("greenhouse");
    let a = at(&mut s, 1000);
    assert!(!on(&a, "n8") && !on(&a, "n9"), "nothing runs at the start");
    // The soil dries below 35 % at about 19 s: the pump runs for 5 s.
    let a = at(&mut s, 20_000);
    assert!(on(&a, "n8"), "pump on: {:#?}", s.timeline());
    // It is above 28 °C from about 18 s: the fan runs.
    assert!(on(&a, "n9"), "fan on");
    let a = at(&mut s, 25_000);
    assert!(!on(&a, "n8"), "pump off after 5 s");
    // Cooler than 25 °C from about 47 s.
    let a = at(&mut s, 50_000);
    assert!(!on(&a, "n9"), "fan off");
    // The light rule runs every minute and it is noon: the grow light is on.
    let a = at(&mut s, 61_000);
    assert!(on(&a, "n11"), "grow light");
    assert!(s.timeline().iter().any(|e| e.kind == "mqtt"));
}

#[test]
fn greenhouse_keeps_the_light_off_at_night() {
    let mut sys = templates::get("greenhouse").unwrap();
    sys.sim.start_hour = Some(23.0);
    let mut s = Sim::new(sys, builtin());
    let a = at(&mut s, 61_000);
    assert!(!on(&a, "n11"));
    assert!(
        s.timeline()
            .iter()
            .any(|e| e.ru.contains("Свет днём") && e.ru.contains("пропущено"))
    );
}

#[test]
fn thermostat() {
    let mut s = sim("thermostat");
    let a = at(&mut s, 1000);
    assert!(on(&a, "n5"), "17 °C: the heater runs");
    let a = at(&mut s, 2100);
    assert!(st(&a, "n6", "shown").as_str().unwrap().ends_with("°C"));
    let a = at(&mut s, 30_000);
    assert!(!on(&a, "n5"), "24 °C: off");
}

#[test]
fn water_tank() {
    let mut s = sim("water-tank");
    let a = at(&mut s, 6000);
    assert!(on(&a, "n6"), "low water: the pump fills");
    let a = at(&mut s, 15_000);
    assert!(!on(&a, "n6"), "full: stop");
}

#[test]
fn autolight() {
    let mut s = sim("autolight");
    input(&mut s, 1000, "n3", "motion", 1.0);
    let a = at(&mut s, 1100);
    assert_eq!(st(&a, "n4", "color"), "#ffd27a", "dark and moving: on");
    input(&mut s, 2000, "n3", "motion", 0.0);
    let a = at(&mut s, 32_000);
    assert_eq!(st(&a, "n4", "color"), "#000000", "off after 30 s");
    // At midday of the scenario it is bright: motion does nothing.
    input(&mut s, 60_000, "n3", "motion", 1.0);
    let a = at(&mut s, 60_100);
    assert_eq!(st(&a, "n4", "color"), "#000000");
}

#[test]
fn door() {
    let mut s = sim("door");
    let a = at(&mut s, 100);
    assert!(on(&a, "n2"), "the door starts shut");
    input(&mut s, 200, "n2", "toggle", 0.0);
    let a = at(&mut s, 300);
    assert!(on(&a, "n3"), "opened: beep");
    assert!(
        s.timeline()
            .iter()
            .any(|e| e.en.contains("home/door: open"))
    );
    let a = at(&mut s, 2500);
    assert!(!on(&a, "n3"));
    input(&mut s, 3000, "n2", "toggle", 0.0);
    at(&mut s, 3100);
    assert!(
        s.timeline()
            .iter()
            .any(|e| e.en.contains("home/door: closed"))
    );
}

#[test]
fn rfid_lock() {
    let mut s = sim("rfid-lock");
    input(&mut s, 100, "n2", "card:584190971230", 0.0);
    let a = at(&mut s, 200);
    assert!(on(&a, "n5") && on(&a, "n6"), "known card: open");
    assert!(!on(&a, "n7"));
    let a = at(&mut s, 3500);
    assert!(!on(&a, "n5"), "locked again");
    input(&mut s, 4000, "n2", "card:111", 0.0);
    let a = at(&mut s, 4100);
    assert!(on(&a, "n7") && !on(&a, "n5"), "unknown card: red only");
    assert_eq!(st(&a, "n2", "card"), "111");
}

#[test]
fn gas() {
    let mut s = sim("gas");
    let a = at(&mut s, 1000);
    assert!(!on(&a, "n4"));
    let a = at(&mut s, 3000);
    assert!(on(&a, "n4"), "gas: beep");
    let a = at(&mut s, 15_000);
    assert!(!on(&a, "n4"), "clean again");
    let mqtt: Vec<_> = s.timeline().iter().filter(|e| e.kind == "mqtt").collect();
    assert!(mqtt.len() >= 2, "{mqtt:#?}");
}

#[test]
fn traffic_light() {
    let mut s = sim("traffic-light");
    let a = at(&mut s, 50);
    assert!(on(&a, "n4") && !on(&a, "n2"), "green at the start");
    input(&mut s, 100, "n5", "press", 1.0);
    input(&mut s, 200, "n5", "release", 0.0);
    let a = at(&mut s, 1000);
    assert!(on(&a, "n3") && !on(&a, "n4"), "yellow");
    let a = at(&mut s, 3000);
    assert!(on(&a, "n2") && !on(&a, "n3"), "red");
    let a = at(&mut s, 12_000);
    assert!(on(&a, "n4") && !on(&a, "n2"), "green again");
}

#[test]
fn night_light() {
    let mut s = sim("night-light");
    let a = at(&mut s, 5000);
    let d = st(&a, "n3", "duty").as_f64().expect("duty");
    assert!((45.0..=55.0).contains(&d), "{d}");
    assert!(on(&a, "n3"));
}

#[test]
fn scale() {
    let mut s = sim("scale");
    let a = at(&mut s, 4000);
    assert_eq!(st(&a, "n3", "shown"), "250 g");
}

#[test]
fn robot() {
    let mut s = sim("robot");
    let a = at(&mut s, 100);
    assert_eq!(st(&a, "n3", "dir"), 1);
    assert_eq!(st(&a, "n3", "speed"), 70.0);
    assert_eq!(st(&a, "n4", "dir"), 1);
    let a = at(&mut s, 3200);
    assert_eq!(st(&a, "n3", "dir"), -1, "obstacle: the left motor backs");
    assert_eq!(st(&a, "n4", "dir"), 1);
    let a = at(&mut s, 3800);
    assert_eq!(st(&a, "n3", "dir"), 1, "and drives on");
}

#[test]
fn stepper() {
    let mut s = sim("stepper");
    input(&mut s, 100, "n3", "press", 1.0);
    input(&mut s, 150, "n3", "release", 0.0);
    let a = at(&mut s, 200);
    assert_eq!(st(&a, "n2", "angle"), 90.0);
    input(&mut s, 300, "n4", "press", 1.0);
    input(&mut s, 350, "n4", "release", 0.0);
    input(&mut s, 400, "n4", "press", 1.0);
    let a = at(&mut s, 500);
    assert_eq!(st(&a, "n2", "angle"), 270.0);
}

#[test]
fn power_meter() {
    let mut s = sim("power-meter");
    let a = at(&mut s, 2100);
    assert_eq!(st(&a, "n2", "current"), 150.0);
    assert_eq!(st(&a, "n2", "voltage"), 5.0);
    assert_eq!(st(&a, "n5", "shown"), "150 mA\n5 V");
    assert!(on(&a, "n4"));
}

#[test]
fn air_quality() {
    let mut s = sim("air-quality");
    let a = at(&mut s, 10_100);
    assert!(!on(&a, "n5"));
    assert!(s.timeline().iter().any(|e| e.en.contains("home/air/co2")));
    let a = at(&mut s, 20_000);
    assert!(on(&a, "n5"), "stuffy: the LED asks to air the room");
}

#[test]
fn temp_logger() {
    let mut s = sim("temp-logger");
    at(&mut s, 60_100);
    let n = s.timeline().iter().filter(|e| e.kind == "mqtt").count();
    assert_eq!(n, 3);
}

#[test]
fn a_scripted_run_takes_switches_and_cards() {
    let sys = templates::get("rfid-lock").unwrap();
    let ev = [ScriptEvent {
        at_ms: 50,
        node: "n2".into(),
        input: "card:584190971230".into(),
        value: 0.0,
    }];
    let (_, snap) = boardit_system::sim::run_script(sys, builtin(), &ev, 300);
    assert!(on(&snap, "n5"));
}

/// The emulation at ×1000: a 5 s timer still fires at 5 s, not a step late.
#[test]
fn timers_hold_at_high_speed() {
    let mut s = sim("water-tank");
    s.advance(5000);
    let a = s.snapshot();
    assert_eq!(a.t, 5000);
    let mut w = Sim::new(templates::get("watering").unwrap(), builtin());
    w.input("n2", "moisture", 10.0);
    w.advance(4990);
    assert!(on(&w.snapshot(), "n5"));
    w.advance(20);
    assert!(!on(&w.snapshot(), "n5"));
}

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|p| {
        std::process::Command::new(p)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

/// Every program BoardIt writes for a template is valid Python (MicroPython is checked as
/// Python syntax; Arduino sketches are not compiled here).
#[test]
fn generated_python_compiles() {
    let Some(py) = python() else {
        eprintln!("no Python here: skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("boardit-py-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lib = builtin();
    let mut n = 0;
    for t in templates::list() {
        let sys = templates::get(t.id).unwrap();
        for p in boardit_system::codegen::generate_all(&sys, &lib) {
            if p.lang == "arduino" {
                assert!(p.code.contains("void loop()"), "{}", t.id);
                continue;
            }
            assert!(!p.code.contains("TODO: read"), "{}: {}", t.id, p.code);
            let f = dir.join(format!("{}_{}.py", t.id.replace('-', "_"), p.node));
            std::fs::write(&f, &p.code).unwrap();
            let out = std::process::Command::new(py)
                .args(["-m", "py_compile"])
                .arg(&f)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{} {}: {}\n{}",
                t.id,
                p.node,
                String::from_utf8_lossy(&out.stderr),
                p.code
            );
            n += 1;
        }
    }
    assert!(n >= 17, "{n}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scenarios_hold_from_the_first_frame() {
    let s = sim("greenhouse");
    let snap = s.snapshot();
    let sys = templates::get("greenhouse").unwrap();
    assert!(!sys.sim.scenarios.is_empty());
    for (node, qs) in &sys.sim.scenarios {
        for (q, sc) in qs {
            let got = snap.nodes[node][q].as_f64().unwrap();
            assert!(
                (got - sc.at(0)).abs() < 0.01,
                "{node}/{q}: {got} vs {}",
                sc.at(0)
            );
        }
    }
}
