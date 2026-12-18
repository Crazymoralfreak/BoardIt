//! Parts wired to header pins: resistor advice, dangerous circuits and the
//! gpiozero code that drives them.

use serde::{Deserialize, Serialize};

use crate::header::{self, HARDWARE_PWM};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartKind {
    Led,
    Button,
    Buzzer,
    /// A relay module with its own driver transistor (the usual blue board).
    RelayModule,
    /// A bare relay coil straight on a pin: dangerous.
    RelayCoil,
    /// A DC motor straight on a pin: dangerous.
    Motor,
    Servo,
    Pir,
    Dht,
    Ds18b20,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: String,
    pub kind: PartKind,
    /// BCM line.
    pub pin: u8,
    #[serde(default)]
    pub name: String,
    /// LED forward voltage, V.
    #[serde(default)]
    pub forward_v: Option<f64>,
    /// LED current, mA.
    #[serde(default)]
    pub current_ma: Option<f64>,
    /// Supply voltage of the part when it has its own (relay module, servo), V.
    #[serde(default)]
    pub supply_v: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Danger,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub part: String,
    pub level: Level,
    /// Message key for the interface (`wiring.<key>`), English text for agents.
    pub key: &'static str,
    pub text: String,
    /// Values for the interface's own text of `key` (resistor, current…).
    pub params: std::collections::BTreeMap<&'static str, String>,
}

/// Nearest standard E12 resistor not below `ohms`.
pub fn e12_at_least(ohms: f64) -> f64 {
    const E12: [f64; 12] = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
    if ohms <= 1.0 {
        return 1.0;
    }
    let mut decade = 10f64.powf(ohms.log10().floor());
    loop {
        for v in E12 {
            let r = v * decade;
            if r + 1e-9 >= ohms {
                return r;
            }
        }
        decade *= 10.0;
    }
}

/// Series resistor for an LED on a 3.3 V line: (resistor Ω, real current mA).
pub fn led_resistor(forward_v: f64, current_ma: f64) -> Option<(f64, f64)> {
    let drop = crate::safety::LOGIC_VOLTS - forward_v;
    if drop <= 0.05 || current_ma <= 0.0 {
        return None;
    }
    let ma = current_ma.min(crate::safety::MAX_PIN_MA);
    let r = e12_at_least(drop / (ma / 1000.0));
    Some((r, drop / r * 1000.0))
}

fn push(out: &mut Vec<Advice>, part: &str, level: Level, key: &'static str, text: String) {
    out.push(Advice {
        part: part.to_string(),
        level,
        key,
        text,
        params: Default::default(),
    });
}

pub fn check(parts: &[Part]) -> Vec<Advice> {
    let mut out = Vec::new();
    let mut total_ma = 0.0;
    let mut used = std::collections::HashMap::<u8, &str>::new();
    for p in parts {
        if header::physical_of(p.pin).is_none() || p.pin > 27 {
            push(
                &mut out,
                &p.id,
                Level::Danger,
                "badPin",
                format!("GPIO{} is not on the header", p.pin),
            );
            continue;
        }
        if p.pin <= 1 {
            push(
                &mut out,
                &p.id,
                Level::Danger,
                "eepromPin",
                "GPIO0/1 are reserved for the HAT EEPROM".into(),
            );
        }
        if let Some(other) = used.insert(p.pin, &p.id) {
            push(
                &mut out,
                &p.id,
                Level::Danger,
                "samePin",
                format!("GPIO{} is also used by {other}", p.pin),
            );
        }
        match p.kind {
            PartKind::Led => {
                let vf = p.forward_v.unwrap_or(2.0);
                let ma = p.current_ma.unwrap_or(8.0);
                match led_resistor(vf, ma) {
                    Some((r, real)) => {
                        total_ma += real;
                        push(
                            &mut out,
                            &p.id,
                            Level::Info,
                            "ledResistor",
                            format!("put a {r:.0} Ω resistor in series (≈{real:.1} mA)"),
                        );
                        if let Some(a) = out.last_mut() {
                            a.params.insert("r", format!("{r:.0}"));
                        a.params.insert("ma", format!("{real:.1}"));
                        }
                    }
                    None => push(&mut out, &p.id,
                        Level::Warn,
                        "ledTooHigh",
                        format!("a {vf:.1} V LED barely lights from 3.3 V; drive it through a transistor"),
                    ),
                }
                if ma > crate::safety::MAX_PIN_MA {
                    push(&mut out, &p.id, Level::Warn, "ledCurrent", format!(
                        "{ma:.0} mA is over the {:.0} mA a pin should give; limited to {:.0} mA",
                        crate::safety::MAX_PIN_MA,
                        crate::safety::MAX_PIN_MA
                    ));
                }
            }
            PartKind::Button => push(&mut out, &p.id,
                Level::Info,
                "buttonPull",
                "wire the button between the pin and GND; the internal pull-up is enough".into(),
            ),
            PartKind::Buzzer => {
                total_ma += 10.0;
                push(&mut out, &p.id, Level::Warn, "buzzer", "use an active 3.3 V buzzer or drive it through a transistor".into())
            }
            PartKind::RelayModule => {
                if p.supply_v.unwrap_or(5.0) > 3.4 {
                    push(&mut out, &p.id, Level::Info, "relayModule", "power the module from 5 V, its IN pin from the GPIO; \
                        check that IN does not pull the GPIO above 3.3 V".into())
                }
            }
            PartKind::RelayCoil => push(&mut out, &p.id,
                Level::Danger,
                "relayCoil",
                "a relay coil needs far more current than a pin gives and its back-EMF kills the pin: \
                 use a transistor (or a relay module) and a flyback diode"
                    .into(),
            ),
            PartKind::Motor => push(&mut out, &p.id,
                Level::Danger,
                "motor",
                "never connect a motor to a GPIO: use a motor driver (L298N, DRV8833, TB6612) with its own supply"
                    .into(),
            ),
            PartKind::Servo => {
                if !HARDWARE_PWM.contains(&p.pin) {
                    push(&mut out, &p.id, Level::Warn, "servoPwm", "software PWM jitters; prefer GPIO12, 13, 18 or 19".into());
                }
                push(&mut out, &p.id, Level::Info, "servoPower", "power the servo from 5 V (not from a GPIO), signal from the pin, common GND".into())
            }
            PartKind::Pir => push(&mut out, &p.id, Level::Info, "pir", "most PIR modules run on 5 V and output 3.3 V: check yours".into()),
            PartKind::Dht => push(&mut out, &p.id, Level::Info, "dht", "add a 10 kΩ pull-up from DATA to 3.3 V".into()),
            PartKind::Ds18b20 => {
                if p.pin != 4 {
                    push(&mut out, &p.id, Level::Info, "w1Pin", "1-Wire uses GPIO4 by default (dtoverlay=w1-gpio)".into());
                }
                push(&mut out, &p.id, Level::Info, "w1Pullup", "add a 4.7 kΩ pull-up from DATA to 3.3 V".into())
            }
            PartKind::Other => {}
        }
    }
    if total_ma > crate::safety::MAX_TOTAL_MA {
        out.push(Advice {
            part: String::new(),
            level: Level::Danger,
            key: "totalCurrent",
            params: [("ma", format!("{total_ma:.0}"))].into(),
            text: format!(
                "all outputs together draw ≈{total_ma:.0} mA, over the {:.0} mA the header should give",
                crate::safety::MAX_TOTAL_MA
            ),
        });
    }
    out
}

fn kind_name(kind: PartKind) -> &'static str {
    match kind {
        PartKind::Led => "led",
        PartKind::Button => "button",
        PartKind::Buzzer => "buzzer",
        PartKind::RelayModule | PartKind::RelayCoil => "relay",
        PartKind::Motor => "motor",
        PartKind::Servo => "servo",
        PartKind::Pir => "motion",
        PartKind::Dht => "dht",
        PartKind::Ds18b20 => "thermometer",
        PartKind::Other => "device",
    }
}

fn ident(p: &Part) -> String {
    let base: String = if p.name.trim().is_empty() {
        format!("{}{}", kind_name(p.kind), p.pin)
    } else {
        p.name.clone()
    };
    let mut s: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if !s.chars().any(|c| c.is_ascii_alphanumeric()) {
        s = format!("{}{}", kind_name(p.kind), p.pin);
    }
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert_str(0, "part_");
    }
    s
}

/// A gpiozero program that declares every part and shows how to use it.
pub fn gpiozero(parts: &[Part]) -> String {
    let mut imports = std::collections::BTreeSet::new();
    let mut decl = Vec::new();
    let mut demo = Vec::new();
    for p in parts {
        let n = ident(p);
        let pin = p.pin;
        match p.kind {
            PartKind::Led => {
                imports.insert("LED");
                decl.push(format!("{n} = LED({pin})"));
                demo.push(format!("{n}.blink(on_time=0.5, off_time=0.5)"));
            }
            PartKind::Button => {
                imports.insert("Button");
                decl.push(format!("{n} = Button({pin})  # to GND, internal pull-up"));
                demo.push(format!("{n}.when_pressed = lambda: print(\"{n} pressed\")"));
            }
            PartKind::Buzzer => {
                imports.insert("Buzzer");
                decl.push(format!("{n} = Buzzer({pin})"));
                demo.push(format!("{n}.beep(on_time=0.1, off_time=0.9, n=3)"));
            }
            PartKind::RelayModule => {
                imports.insert("OutputDevice");
                decl.push(format!(
                    "{n} = OutputDevice({pin}, active_high=False, initial_value=False)"
                ));
                demo.push(format!("{n}.on()  # many modules switch on LOW"));
            }
            PartKind::Servo => {
                imports.insert("AngularServo");
                decl.push(format!(
                    "{n} = AngularServo({pin}, min_angle=-90, max_angle=90)"
                ));
                demo.push(format!("{n}.angle = 0"));
            }
            PartKind::Pir => {
                imports.insert("MotionSensor");
                decl.push(format!("{n} = MotionSensor({pin})"));
                demo.push(format!("{n}.when_motion = lambda: print(\"motion\")"));
            }
            PartKind::Ds18b20 => {
                decl.push(format!(
                    "# {n}: DS18B20 on GPIO{pin}, read /sys/bus/w1/devices/28-*/temperature"
                ));
            }
            PartKind::Dht => {
                decl.push(format!(
                    "# {n}: DHT on GPIO{pin}, use the adafruit-circuitpython-dht package"
                ));
            }
            PartKind::RelayCoil | PartKind::Motor => {
                decl.push(format!(
                    "# {n}: not generated — needs a driver, see the wiring warnings"
                ));
            }
            PartKind::Other => {
                imports.insert("DigitalOutputDevice");
                decl.push(format!("{n} = DigitalOutputDevice({pin})"));
            }
        }
    }
    let mut out = String::from(
        "#!/usr/bin/env python3\n\"\"\"Generated by BoardIt from the wiring of this board.\"\"\"\n",
    );
    if !imports.is_empty() {
        out.push_str(&format!(
            "from gpiozero import {}\n",
            imports.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    out.push_str("from signal import pause\n\n");
    for d in decl {
        out.push_str(&d);
        out.push('\n');
    }
    out.push('\n');
    for d in demo {
        out.push_str(&d);
        out.push('\n');
    }
    out.push_str("\npause()\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: &str, kind: PartKind, pin: u8) -> Part {
        Part {
            id: id.into(),
            kind,
            pin,
            name: String::new(),
            forward_v: None,
            current_ma: None,
            supply_v: None,
        }
    }

    #[test]
    fn e12_series() {
        assert_eq!(e12_at_least(150.0), 150.0);
        assert_eq!(e12_at_least(151.0), 180.0);
        assert_eq!(e12_at_least(9000.0), 10000.0);
        assert_eq!(e12_at_least(0.5), 1.0);
    }

    #[test]
    fn led_resistor_for_red_led() {
        let (r, ma) = led_resistor(2.0, 8.0).unwrap();
        assert_eq!(r, 180.0);
        assert!((ma - 7.22).abs() < 0.01);
        assert!(led_resistor(3.3, 10.0).is_none());
    }

    #[test]
    fn flags_dangerous_circuits() {
        let adv = check(&[
            part("m", PartKind::Motor, 17),
            part("r", PartKind::RelayCoil, 27),
        ]);
        assert!(
            adv.iter()
                .any(|a| a.key == "motor" && a.level == Level::Danger)
        );
        assert!(adv.iter().any(|a| a.key == "relayCoil"));
        let adv = check(&[
            part("a", PartKind::Led, 17),
            part("b", PartKind::Button, 17),
        ]);
        assert!(adv.iter().any(|a| a.key == "samePin"));
        let adv = check(&[part("x", PartKind::Led, 0)]);
        assert!(adv.iter().any(|a| a.key == "eepromPin"));
        let leds: Vec<Part> = (2..10)
            .map(|i| Part {
                current_ma: Some(10.0),
                ..part(&format!("l{i}"), PartKind::Led, i)
            })
            .collect();
        assert!(check(&leds).iter().any(|a| a.key == "totalCurrent"));
    }

    #[test]
    fn generates_gpiozero() {
        let code = gpiozero(&[
            Part {
                name: "Red LED".into(),
                ..part("a", PartKind::Led, 17)
            },
            part("btn", PartKind::Button, 27),
            part("m", PartKind::Motor, 22),
            Part {
                name: "Лампа".into(),
                ..part("x", PartKind::Led, 5)
            },
        ]);
        assert!(code.contains("led5 = LED(5)"));
        assert!(code.contains("from gpiozero import Button, LED"));
        assert!(code.contains("red_led = LED(17)"));
        assert!(code.contains("button27 = Button(27)"));
        assert!(code.contains("# motor22: not generated"));
        assert!(code.trim_end().ends_with("pause()"));
    }
}
