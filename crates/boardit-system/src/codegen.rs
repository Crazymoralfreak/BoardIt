//! A program for every controller of a system, from its wiring and its rules: Python with
//! gpiozero for a Raspberry Pi, MicroPython for an ESP or a Pico, an Arduino sketch for an
//! Arduino. Pins, MQTT topics and the broker's address come from the canvas; what BoardIt
//! cannot know (Wi-Fi password, a display driver) is left as a marked TODO.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Serialize;
use serde_json::Value;

use crate::model::{Action, Edge, End, System, Trigger};
use crate::nets::Nets;
use crate::parts::{PartDef, PinType};

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    pub node: String,
    pub lang: String,
    /// Where it goes: "main.py" on an ESP or a Pico, a path in the home folder on a Pi.
    pub file: String,
    pub code: String,
}

struct Plan {
    name: String,
    label: String,
    lang: String,
    /// Pin id → (number in code, comment).
    inputs: BTreeMap<String, (String, String, bool)>,
    outputs: BTreeMap<String, (String, String)>,
    servos: BTreeMap<String, String>,
    displays: BTreeMap<String, String>,
    /// quantity → (sensor part sim/id, pin number, sensor label, i2c address)
    sensors: BTreeMap<String, (String, String, String, u8)>,
    subscribe: BTreeSet<String>,
    mqtt: bool,
    broker: String,
}

fn number(pin: &str) -> String {
    pin.trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .to_owned()
}

fn plan(sys: &System, lib: &[PartDef], node: &str) -> Result<Plan, String> {
    let n = sys.node(node).ok_or("no such node")?;
    let def = crate::parts::find(lib, &n.part).ok_or("unknown part")?;
    let ctl = def.controller.as_ref().ok_or("this part runs no program")?;
    let nets = Nets::build(sys, lib);
    let label_of = |id: &str| sys.node(id).map(|x| x.label.clone()).unwrap_or_default();
    let def_of = |id: &str| sys.node(id).and_then(|x| crate::parts::find(lib, &x.part));
    let peer_parts = |pin: &str| -> Vec<(String, PartDef)> {
        nets.peers(&End {
            node: node.into(),
            pin: pin.into(),
        })
        .filter(|e| e.node != node)
        .filter_map(|e| def_of(&e.node).map(|d| (e.node.clone(), d.clone())))
        .collect()
    };
    let mut p = Plan {
        name: sys.name.clone(),
        label: n.label.clone(),
        lang: ctl.lang.clone(),
        inputs: BTreeMap::new(),
        outputs: BTreeMap::new(),
        servos: BTreeMap::new(),
        displays: BTreeMap::new(),
        sensors: BTreeMap::new(),
        subscribe: BTreeSet::new(),
        mqtt: false,
        broker: "mqtt.local".into(),
    };
    let rules: Vec<_> = sys.rules.iter().filter(|r| r.node == node).collect();
    for r in &rules {
        if let Trigger::Pin { pin, .. } = &r.when {
            let peers = peer_parts(pin);
            let pull_up = peers.iter().any(|(_, d)| d.sim == "button");
            let what = peers
                .iter()
                .map(|(id, _)| label_of(id))
                .collect::<Vec<_>>()
                .join(", ");
            p.inputs.insert(pin.clone(), (number(pin), what, pull_up));
        }
        if let Trigger::Mqtt { topic, .. } = &r.when {
            p.subscribe.insert(topic.clone());
            p.mqtt = true;
        }
        for a in &r.then {
            match a {
                Action::Set { pin, .. } | Action::Toggle { pin, .. } => {
                    let what = peer_parts(pin)
                        .iter()
                        .map(|(id, _)| label_of(id))
                        .collect::<Vec<_>>()
                        .join(", ");
                    p.outputs.insert(pin.clone(), (number(pin), what));
                }
                Action::Publish { .. } => p.mqtt = true,
                Action::Value { target, .. } => {
                    if let Some(d) = def_of(target) {
                        if d.sim == "servo" {
                            let sig = nets
                                .peers(&End {
                                    node: target.clone(),
                                    pin: "SIG".into(),
                                })
                                .find(|e| e.node == node)
                                .map(|e| number(&e.pin));
                            if let Some(s) = sig {
                                p.servos.insert(target.clone(), s);
                            }
                        } else {
                            p.displays.insert(target.clone(), label_of(target));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // Sensors wired to this controller.
    for other in &sys.nodes {
        let Some(d) = crate::parts::find(lib, &other.part) else {
            continue;
        };
        if d.quantities.is_empty() || d.sim == "pir" || d.sim == "threshold" {
            continue;
        }
        let data_pin = d
            .pins
            .iter()
            .filter(|q| q.kind == PinType::Io)
            .find_map(|q| {
                nets.peers(&End {
                    node: other.id.clone(),
                    pin: q.id.clone(),
                })
                .find(|e| e.node == node)
                .cloned()
            });
        let Some(dp) = data_pin else { continue };
        let addr = other
            .props
            .get("address")
            .and_then(Value::as_u64)
            .map(|a| a as u8)
            .or(d.i2c.first().copied())
            .unwrap_or(0);
        for q in &d.quantities {
            p.sensors.entry(q.id.clone()).or_insert((
                d.id.clone(),
                number(&dp.pin),
                other.label.clone(),
                addr,
            ));
        }
    }
    if let Some(b) = sys.links.iter().find_map(|l| {
        let other = if l.a == node {
            &l.b
        } else if l.b == node {
            &l.a
        } else {
            return None;
        };
        let o = sys.node(other)?;
        let d = crate::parts::find(lib, &o.part)?;
        (d.sim == "broker").then(|| {
            o.props
                .get("host")
                .and_then(Value::as_str)
                .unwrap_or("mqtt.local")
                .to_owned()
        })
    }) {
        p.broker = b;
    }
    Ok(p)
}

fn fn_name(id: &str) -> String {
    format!(
        "rule_{}",
        id.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
    )
}

fn py_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// `{temperature}` in a payload becomes the reading, other text stays.
fn py_fill(text: &str, plan: &Plan) -> String {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else { break };
        let key = &rest[i + 1..i + j];
        if plan.sensors.contains_key(key) {
            if i > 0 {
                parts.push(py_str(&rest[..i]));
            }
            parts.push(format!("str(read_{key}())"));
            rest = &rest[i + j + 1..];
        } else {
            break;
        }
    }
    if !rest.is_empty() || parts.is_empty() {
        parts.push(py_str(rest));
    }
    parts.join(" + ")
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// One program per controller that has rules or wired parts.
pub fn generate_all(sys: &System, lib: &[PartDef]) -> Vec<Program> {
    sys.nodes
        .iter()
        .filter(|n| crate::parts::find(lib, &n.part).is_some_and(PartDef::is_controller))
        .filter_map(|n| generate(sys, lib, &n.id).ok())
        .collect()
}

pub fn generate(sys: &System, lib: &[PartDef], node: &str) -> Result<Program, String> {
    let p = plan(sys, lib, node)?;
    let rules: Vec<_> = sys
        .rules
        .iter()
        .filter(|r| r.node == node)
        .cloned()
        .collect();
    let (code, file) = match p.lang.as_str() {
        "python" => (
            python(&p, &rules, false),
            format!("boardit/{}/main.py", crate::store::slug(&sys.name)),
        ),
        "micropython" => (python(&p, &rules, true), "main.py".to_owned()),
        "arduino" => (
            arduino(&p, &rules),
            format!("{}.ino", crate::store::slug(&p.label)),
        ),
        _ => return Err("BoardIt cannot write a program for this board yet".into()),
    };
    Ok(Program {
        node: node.to_owned(),
        lang: p.lang.clone(),
        file,
        code,
    })
}

fn python(p: &Plan, rules: &[crate::model::Rule], micro: bool) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "# {} — {}", p.name, p.label);
    let _ = writeln!(
        o,
        "# Generated by BoardIt from the System canvas: pins and topics come from the wiring."
    );
    let _ = writeln!(o, "import time");
    if micro {
        let _ = writeln!(o, "from machine import Pin, PWM");
        if p.mqtt {
            let _ = writeln!(o, "import network\nfrom umqtt.simple import MQTTClient");
        }
    } else {
        let _ = writeln!(
            o,
            "from gpiozero import DigitalInputDevice, DigitalOutputDevice, AngularServo"
        );
        if p.mqtt {
            let _ = writeln!(o, "import paho.mqtt.client as mqtt");
        }
    }
    let _ = writeln!(o);
    if p.mqtt {
        let _ = writeln!(o, "BROKER = {}  # the MQTT broker", py_str(&p.broker));
        if micro {
            let _ = writeln!(o, "WIFI_SSID = \"\"      # TODO: your Wi-Fi network");
            let _ = writeln!(o, "WIFI_PASSWORD = \"\"  # TODO: its password");
        }
        let _ = writeln!(o);
    }
    let _ = writeln!(o, "# Pins");
    for (pin, (num, what, pull)) in &p.inputs {
        let var = format!("pin_{}", pin.to_lowercase());
        if micro {
            let pull = if *pull { ", Pin.PULL_UP" } else { "" };
            let _ = writeln!(o, "{var} = Pin({num}, Pin.IN{pull})  # {what}");
        } else {
            let pull = if *pull { "True" } else { "False" };
            let _ = writeln!(
                o,
                "{var} = DigitalInputDevice({num}, pull_up={pull})  # {what}"
            );
        }
    }
    for (pin, (num, what)) in &p.outputs {
        let var = format!("pin_{}", pin.to_lowercase());
        if p.inputs.contains_key(pin) {
            continue;
        }
        if micro {
            let _ = writeln!(o, "{var} = Pin({num}, Pin.OUT, value=0)  # {what}");
        } else {
            let _ = writeln!(
                o,
                "{var} = DigitalOutputDevice({num}, initial_value=False)  # {what}"
            );
        }
    }
    for (node, num) in &p.servos {
        if micro {
            let _ = writeln!(o, "servo_{node} = PWM(Pin({num}), freq=50)");
        } else {
            let _ = writeln!(
                o,
                "servo_{node} = AngularServo({num}, min_angle=0, max_angle=180)"
            );
        }
    }
    let _ = writeln!(o);
    let _ = writeln!(o, "def level(p):");
    if micro {
        let _ = writeln!(o, "    return p.value()");
    } else {
        let _ = writeln!(o, "    return 1 if p.pin.state else 0");
    }
    let _ = writeln!(o, "\ndef write(p, v):");
    if micro {
        let _ = writeln!(o, "    p.value(1 if v else 0)");
    } else {
        let _ = writeln!(o, "    p.on() if v else p.off()");
    }
    for (node, label) in &p.displays {
        let _ = writeln!(
            o,
            "\ndef show_{node}(text):\n    # TODO: draw on {label} with its driver (ssd1306 / luma.oled).\n    print({}, text)",
            py_str(label)
        );
    }
    for node in p.servos.keys() {
        if micro {
            let _ = writeln!(
                o,
                "\ndef angle_{node}(a):\n    # 0.5 ms .. 2.5 ms pulse every 20 ms\n    servo_{node}.duty_u16(int((0.5 + float(a) / 180 * 2) / 20 * 65535))"
            );
        } else {
            let _ = writeln!(
                o,
                "\ndef angle_{node}(a):\n    servo_{node}.angle = float(a)"
            );
        }
    }
    sensors_py(&mut o, p, micro);

    let _ = writeln!(o, "\n_timers = []\n\ndef later(ms, fn):");
    if micro {
        let _ = writeln!(
            o,
            "    _timers.append((time.ticks_add(time.ticks_ms(), ms), fn))"
        );
    } else {
        let _ = writeln!(o, "    _timers.append((time.monotonic() + ms / 1000, fn))");
    }
    if p.mqtt {
        let _ = writeln!(
            o,
            "\nclient = None\n\ndef publish(topic, payload):\n    client.publish(topic, payload)"
        );
    }

    for r in rules {
        let _ = writeln!(o, "\ndef {}():", fn_name(&r.id));
        let _ = writeln!(
            o,
            "    # {}",
            if r.name.is_empty() { &r.id } else { &r.name }
        );
        let mut body = Vec::new();
        for a in &r.then {
            let line = match a {
                Action::Set { pin, level, .. } => {
                    format!("write(pin_{}, {})", pin.to_lowercase(), u8::from(*level))
                }
                Action::Toggle { pin, .. } => {
                    let v = format!("pin_{}", pin.to_lowercase());
                    format!("write({v}, not level({v}))")
                }
                Action::Publish { topic, payload, .. } => {
                    format!("publish({}, {})", py_str(topic), py_fill(payload, p))
                }
                Action::Send { to, payload, .. } => format!(
                    "print(\"to {to}:\", {})  # TODO: send over its link",
                    py_str(payload)
                ),
                Action::Value { target, value, .. } => {
                    if p.servos.contains_key(target) {
                        format!("angle_{target}({})", value_text(value))
                    } else {
                        format!("show_{target}({})", py_fill(&value_text(value), p))
                    }
                }
                Action::Log { text } => format!("print({})", py_str(text)),
            };
            if a.after_ms() > 0 {
                body.push(format!("later({}, lambda: {line})", a.after_ms()));
            } else {
                body.push(line);
            }
        }
        if body.is_empty() {
            body.push("pass".into());
        }
        for l in body {
            let _ = writeln!(o, "    {l}");
        }
    }

    if p.mqtt {
        let _ = writeln!(o, "\ndef on_message(*args):");
        if micro {
            let _ = writeln!(o, "    topic, msg = args[0].decode(), args[1].decode()");
        } else {
            let _ = writeln!(
                o,
                "    topic, msg = args[-1].topic, args[-1].payload.decode()"
            );
        }
        for r in rules {
            if let Trigger::Mqtt { topic, payload } = &r.when {
                let cond = if payload.is_empty() {
                    format!("topic == {}", py_str(topic))
                } else {
                    format!("topic == {} and msg == {}", py_str(topic), py_str(payload))
                };
                let _ = writeln!(o, "    if {cond}:\n        {}()", fn_name(&r.id));
            }
        }
        let _ = writeln!(o, "    return");
        let _ = writeln!(o, "\ndef connect():\n    global client");
        if micro {
            let _ = writeln!(
                o,
                "    wlan = network.WLAN(network.STA_IF)\n    wlan.active(True)\n    if not wlan.isconnected():\n        wlan.connect(WIFI_SSID, WIFI_PASSWORD)\n        while not wlan.isconnected():\n            time.sleep_ms(200)"
            );
            let _ = writeln!(
                o,
                "    client = MQTTClient(\"boardit-{}\", BROKER)\n    client.set_callback(on_message)\n    client.connect()",
                crate::store::slug(&p.label)
            );
            for t in &p.subscribe {
                let _ = writeln!(o, "    client.subscribe({})", py_str(t));
            }
        } else {
            let _ = writeln!(
                o,
                "    try:\n        client = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2)\n    except AttributeError:\n        client = mqtt.Client()\n    client.on_message = on_message\n    client.connect(BROKER)"
            );
            for t in &p.subscribe {
                let _ = writeln!(o, "    client.subscribe({})", py_str(t));
            }
        }
    }

    // Main loop.
    let _ = writeln!(o, "\n\ndef main():");
    if p.mqtt {
        let _ = writeln!(o, "    connect()");
    }
    let _ = writeln!(o, "    last = {{}}");
    for pin in p.inputs.keys() {
        let _ = writeln!(
            o,
            "    last[{}] = level(pin_{})",
            py_str(pin),
            pin.to_lowercase()
        );
    }
    let now = if micro {
        "time.ticks_ms()"
    } else {
        "time.monotonic() * 1000"
    };
    let _ = writeln!(o, "    every = {{}}\n    sensed = {{}}");
    for r in rules.iter().filter(|r| matches!(r.when, Trigger::Start)) {
        let _ = writeln!(o, "    {}()", fn_name(&r.id));
    }
    let _ = writeln!(o, "    while True:");
    let _ = writeln!(o, "        now = {now}");
    for r in rules {
        match &r.when {
            Trigger::Pin { pin, edge } => {
                let v = format!("pin_{}", pin.to_lowercase());
                let cond = match edge {
                    Edge::Rising => "v == 1",
                    Edge::Falling => "v == 0",
                    Edge::Change => "True",
                };
                let _ = writeln!(
                    o,
                    "        v = level({v})\n        if v != last[{k}]:\n            last[{k}] = v\n            if {cond}:\n                {f}()",
                    k = py_str(pin),
                    f = fn_name(&r.id)
                );
            }
            Trigger::Every { ms } => {
                let since = if micro {
                    format!("time.ticks_diff(now, every.get({}, 0))", py_str(&r.id))
                } else {
                    format!("now - every.get({}, 0)", py_str(&r.id))
                };
                let _ = writeln!(
                    o,
                    "        if {since} >= {ms}:\n            every[{k}] = now\n            {f}()",
                    k = py_str(&r.id),
                    f = fn_name(&r.id)
                );
            }
            Trigger::Sensor {
                quantity,
                above,
                below,
                ..
            } if p.sensors.contains_key(quantity) => {
                let mut c = vec!["x is not None".to_owned()];
                if let Some(a) = above {
                    c.push(format!("x > {a}"));
                }
                if let Some(b) = below {
                    c.push(format!("x < {b}"));
                }
                let _ = writeln!(
                    o,
                    "        x = read_{quantity}()\n        on = {}\n        if on and not sensed.get({k}):\n            {f}()\n        sensed[{k}] = on",
                    c.join(" and "),
                    k = py_str(&r.id),
                    f = fn_name(&r.id)
                );
            }
            _ => {}
        }
    }
    let due = if micro {
        "time.ticks_diff(now, t[0]) >= 0"
    } else {
        "now >= t[0] * 1000"
    };
    let _ = writeln!(
        o,
        "        for t in [t for t in _timers if {due}]:\n            _timers.remove(t)\n            t[1]()"
    );
    if p.mqtt {
        if micro {
            let _ = writeln!(o, "        client.check_msg()");
        } else {
            let _ = writeln!(o, "        client.loop(timeout=0.01)");
        }
    }
    if micro {
        let _ = writeln!(o, "        time.sleep_ms(10)");
    } else {
        let _ = writeln!(o, "        time.sleep(0.01)");
    }
    let _ = writeln!(o, "\n\nmain()");
    o
}

fn sensors_py(o: &mut String, p: &Plan, micro: bool) {
    let mut done = BTreeSet::new();
    for (q, (part, pin, label, addr)) in &p.sensors {
        let _ = writeln!(o, "\ndef read_{q}():");
        let _ = writeln!(o, "    # {label}");
        let body = match (part.as_str(), micro) {
            ("bme280", false) => format!(
                "    import smbus2, bme280  # pip install RPi.bme280\n    bus = smbus2.SMBus(1)\n    cal = bme280.load_calibration_params(bus, 0x{addr:02x})\n    d = bme280.sample(bus, 0x{addr:02x}, cal)\n    return round(d.{}, 1)",
                match q.as_str() {
                    "humidity" => "humidity",
                    "pressure" => "pressure",
                    _ => "temperature",
                }
            ),
            ("ds18b20", false) => "    import glob\n    for f in glob.glob('/sys/bus/w1/devices/28-*/w1_slave'):\n        t = open(f).read().split('t=')[-1]\n        return round(int(t) / 1000, 1)\n    return None".into(),
            ("dht22", true) => format!(
                "    import dht\n    d = dht.DHT22(Pin({pin}))\n    d.measure()\n    return d.{}()",
                if q == "humidity" { "humidity" } else { "temperature" }
            ),
            ("ds18b20", true) => format!(
                "    import onewire, ds18x20\n    ds = ds18x20.DS18X20(onewire.OneWire(Pin({pin})))\n    roms = ds.scan()\n    if not roms:\n        return None\n    ds.convert_temp()\n    time.sleep_ms(750)\n    return ds.read_temp(roms[0])"
            ),
            _ => format!("    # TODO: read {q} from {label} with its driver.\n    return None"),
        };
        let _ = writeln!(o, "{body}");
        done.insert(q.clone());
    }
}

fn arduino(p: &Plan, rules: &[crate::model::Rule]) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "// {} — {}", p.name, p.label);
    let _ = writeln!(
        o,
        "// Generated by BoardIt from the System canvas: pins come from the wiring."
    );
    if !p.servos.is_empty() {
        let _ = writeln!(o, "#include <Servo.h>");
    }
    if p.mqtt {
        let _ = writeln!(
            o,
            "// TODO: this board has no network; MQTT parts of the rules are left as comments."
        );
    }
    let _ = writeln!(o);
    for (pin, (_, what, _)) in &p.inputs {
        let _ = writeln!(o, "const int PIN_{pin} = {pin};  // {what}");
    }
    for (pin, (_, what)) in &p.outputs {
        if !p.inputs.contains_key(pin) {
            let _ = writeln!(o, "const int PIN_{pin} = {pin};  // {what}");
        }
    }
    for node in p.servos.keys() {
        let _ = writeln!(o, "Servo servo_{node};");
    }
    let _ = writeln!(
        o,
        "\nstruct Timer {{ unsigned long at; void (*fn)(); }};\nTimer timers[16];\nint ntimers = 0;\nvoid later(unsigned long ms, void (*fn)()) {{ if (ntimers < 16) timers[ntimers++] = {{ millis() + ms, fn }}; }}"
    );
    let mut lambdas = String::new();
    for r in rules {
        let mut body = String::new();
        for (i, a) in r.then.iter().enumerate() {
            let line = match a {
                Action::Set { pin, level, .. } => format!(
                    "digitalWrite(PIN_{pin}, {});",
                    if *level { "HIGH" } else { "LOW" }
                ),
                Action::Toggle { pin, .. } => {
                    format!("digitalWrite(PIN_{pin}, !digitalRead(PIN_{pin}));")
                }
                Action::Publish { topic, payload, .. } => format!("// MQTT {topic}: {payload}"),
                Action::Send { to, payload, .. } => {
                    format!("Serial.println(\"to {to}: {payload}\");")
                }
                Action::Value { target, value, .. } => {
                    if p.servos.contains_key(target) {
                        format!("servo_{target}.write({});", value_text(value))
                    } else {
                        format!(
                            "Serial.println(\"{}\");  // TODO: show on {target}",
                            value_text(value).replace('"', "'")
                        )
                    }
                }
                Action::Log { text } => format!("Serial.println(\"{}\");", text.replace('"', "'")),
            };
            if a.after_ms() > 0 {
                let f = format!("{}_later{i}", fn_name(&r.id));
                let _ = writeln!(lambdas, "void {f}() {{ {line} }}");
                let _ = writeln!(body, "  later({}, {f});", a.after_ms());
            } else {
                let _ = writeln!(body, "  {line}");
            }
        }
        let _ = writeln!(
            o,
            "\n{lambdas}void {}() {{  // {}\n{body}}}",
            fn_name(&r.id),
            r.name
        );
        lambdas.clear();
    }
    let _ = writeln!(
        o,
        "\nint last[32];\nunsigned long every[16];\n\nvoid setup() {{\n  Serial.begin(115200);"
    );
    for (pin, (_, _, pull)) in &p.inputs {
        let _ = writeln!(
            o,
            "  pinMode(PIN_{pin}, {});",
            if *pull { "INPUT_PULLUP" } else { "INPUT" }
        );
    }
    for pin in p.outputs.keys() {
        if !p.inputs.contains_key(pin) {
            let _ = writeln!(o, "  pinMode(PIN_{pin}, OUTPUT);");
        }
    }
    for (node, num) in &p.servos {
        let _ = writeln!(o, "  servo_{node}.attach({num});");
    }
    for (i, pin) in p.inputs.keys().enumerate() {
        let _ = writeln!(o, "  last[{i}] = digitalRead(PIN_{pin});");
    }
    for r in rules.iter().filter(|r| matches!(r.when, Trigger::Start)) {
        let _ = writeln!(o, "  {}();", fn_name(&r.id));
    }
    let _ = writeln!(
        o,
        "}}\n\nvoid loop() {{\n  unsigned long now = millis();\n  int v;"
    );
    let input_index: BTreeMap<&String, usize> =
        p.inputs.keys().enumerate().map(|(i, k)| (k, i)).collect();
    for (ri, r) in rules.iter().enumerate() {
        match &r.when {
            Trigger::Pin { pin, edge } => {
                let i = input_index.get(pin).copied().unwrap_or(0);
                let cond = match edge {
                    Edge::Rising => "v == HIGH",
                    Edge::Falling => "v == LOW",
                    Edge::Change => "true",
                };
                let _ = writeln!(
                    o,
                    "  v = digitalRead(PIN_{pin});\n  if (v != last[{i}]) {{ last[{i}] = v; if ({cond}) {}(); }}",
                    fn_name(&r.id)
                );
            }
            Trigger::Every { ms } => {
                let _ = writeln!(
                    o,
                    "  if (now - every[{ri}] >= {ms}UL) {{ every[{ri}] = now; {}(); }}",
                    fn_name(&r.id)
                );
            }
            Trigger::Mqtt { topic, .. } => {
                let _ = writeln!(
                    o,
                    "  // MQTT {topic} → {}(): this board has no network",
                    fn_name(&r.id)
                );
            }
            Trigger::Sensor { quantity, .. } => {
                let _ = writeln!(
                    o,
                    "  // TODO: read {quantity} and call {}() when it crosses the limit",
                    fn_name(&r.id)
                );
            }
            _ => {}
        }
    }
    let _ = writeln!(
        o,
        "  for (int i = 0; i < ntimers; i++) {{\n    if ((long)(now - timers[i].at) >= 0) {{ void (*f)() = timers[i].fn; timers[i] = timers[--ntimers]; i--; f(); }}\n  }}\n  delay(10);\n}}"
    );
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::builtin;

    #[test]
    fn smart_relay_programs() {
        let s = crate::templates::get("smart-relay").unwrap();
        let all = generate_all(&s, &builtin());
        assert_eq!(all.len(), 2);
        let pi = all.iter().find(|p| p.node == "n1").unwrap();
        assert_eq!(pi.lang, "python");
        assert!(
            pi.code.contains("DigitalInputDevice(17, pull_up=True)"),
            "{}",
            pi.code
        );
        assert!(pi.code.contains("publish(\"home/relay\", \"toggle\")"));
        assert!(pi.code.contains("BROKER = \"mqtt.local\""));
        let esp = all.iter().find(|p| p.node == "n2").unwrap();
        assert_eq!(esp.file, "main.py");
        assert!(
            esp.code.contains("Pin(26, Pin.OUT, value=0)"),
            "{}",
            esp.code
        );
        assert!(esp.code.contains("client.subscribe(\"home/relay\")"));
        assert!(esp.code.contains("WIFI_PASSWORD = \"\""));
    }

    #[test]
    fn weather_reads_the_bme280_and_delays_work() {
        let s = crate::templates::get("weather-station").unwrap();
        let pi = generate(&s, &builtin(), "n1").unwrap();
        assert!(
            pi.code.contains("bme280.sample(bus, 0x76, cal)"),
            "{}",
            pi.code
        );
        assert!(pi.code.contains("str(read_temperature())"));
        let w = crate::templates::get("watering").unwrap();
        let esp = generate(&w, &builtin(), "n1").unwrap();
        assert!(
            esp.code
                .contains("later(5000, lambda: write(pin_gpio25, 0))"),
            "{}",
            esp.code
        );
        assert!(generate(&w, &builtin(), "n2").is_err());
    }

    #[test]
    fn arduino_sketch() {
        let mut s = crate::templates::get("alarm").unwrap();
        s.nodes[0].part = "arduino-uno".into();
        for w in &mut s.wires {
            for e in [&mut w.a, &mut w.b] {
                if e.node == "n1" {
                    e.pin = match e.pin.as_str() {
                        "GPIO4" => "D2".into(),
                        "GPIO27" => "D7".into(),
                        p if p.starts_with("GND") => "GND".into(),
                        _ => "5V".into(),
                    };
                }
            }
        }
        for r in &mut s.rules {
            if let Trigger::Pin { pin, .. } = &mut r.when {
                *pin = "D2".into();
            }
            for a in &mut r.then {
                if let Action::Set { pin, .. } = a {
                    *pin = "D7".into();
                }
            }
        }
        let code = generate(&s, &builtin(), "n1").unwrap().code;
        assert!(code.contains("pinMode(PIN_D2, INPUT);"), "{code}");
        assert!(code.contains("later(10000,"));
    }
}
