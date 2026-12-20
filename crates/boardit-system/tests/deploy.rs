//! What deploying a template's programs takes: every import and include is known, so the
//! deploy window can list what to install, and every sketch knows its board.

use boardit_system::codegen::{generate_all, needs};
use boardit_system::parts::builtin;
use boardit_system::templates;

#[test]
fn every_template_program_has_known_needs() {
    let lib = builtin();
    let mut sketches = 0;
    for t in templates::list() {
        let sys = templates::get(t.id).expect(t.id);
        for p in generate_all(&sys, &lib) {
            let unknown: Vec<_> = p.needs.iter().filter(|n| n.kind == "unknown").collect();
            assert!(unknown.is_empty(), "{}: {} needs {unknown:?}", t.id, p.node);
            if p.lang == "arduino" {
                sketches += 1;
                assert_eq!(p.fqbn.as_deref(), Some("arduino:avr:uno"), "{}", t.id);
                assert!(
                    p.needs
                        .iter()
                        .any(|n| n.kind == "core" && n.name == "arduino:avr")
                );
            }
            if p.lang == "python" && p.code.contains("from gpiozero") {
                assert!(
                    p.needs.iter().any(|n| n.name == "python3-gpiozero"),
                    "{}",
                    t.id
                );
            }
        }
    }
    assert!(sketches >= 1, "no template has an Arduino sketch");
}

#[test]
fn needs_read_imports_anywhere() {
    let code = "import time\n\ndef f():\n    import smbus2, bme280  # pip install RPi.bme280\n    from luma.oled.device import ssd1306\n# import nothing\n";
    let n = needs("python", code, None);
    let names: Vec<_> = n.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["RPi.bme280", "luma.oled", "smbus2"]);
    let m = needs(
        "micropython",
        "from umqtt.simple import MQTTClient\nimport foo\n",
        None,
    );
    assert!(
        m.iter()
            .any(|x| x.kind == "mip" && x.name == "umqtt.simple")
    );
    assert!(m.iter().any(|x| x.kind == "unknown" && x.name == "foo"));
    let a = needs(
        "arduino",
        "#include <Servo.h>\n#include <Wire.h>\n",
        Some("arduino:avr:uno"),
    );
    assert_eq!(a.len(), 2);
}
