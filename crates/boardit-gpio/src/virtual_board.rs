//! A board without hardware that speaks the helper's protocol: lessons run on
//! it before a real board, and tests of the GPIO tab and MCP use it.
//!
//! Wired parts react the way real ones do: a button pulls its line low while
//! pressed, an LED reports whether its line is high.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::protocol::Request;
use crate::wiring::{Part, PartKind};

#[derive(Clone, Debug, Default)]
struct Line {
    mode: Option<&'static str>,
    pull: &'static str,
    level: u8,
    /// Something outside drives the line (a pressed button, a sensor).
    external: Option<u8>,
    duty: Option<f64>,
    freq: Option<f64>,
}

#[derive(Debug)]
pub struct VirtualBoard {
    lines: BTreeMap<u8, Line>,
    parts: Vec<Part>,
    /// Events waiting to be read (`levels`), as the helper would send them.
    events: Vec<Value>,
    /// A capture in progress: when it began, the watched pins, edges seen so far.
    recording: Option<Recording>,
}

#[derive(Debug)]
struct Recording {
    started: std::time::Instant,
    pins: Vec<u8>,
    initial: serde_json::Map<String, Value>,
    edges: Vec<(u64, u8, u8)>,
}

impl Default for VirtualBoard {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl VirtualBoard {
    pub fn new(parts: Vec<Part>) -> Self {
        let mut lines = BTreeMap::new();
        for pin in 0..28u8 {
            let pull = if pin <= 8 { "pu" } else { "pd" };
            lines.insert(
                pin,
                Line {
                    pull,
                    level: u8::from(pin <= 8),
                    ..Line::default()
                },
            );
        }
        let mut board = Self {
            lines,
            parts: Vec::new(),
            events: Vec::new(),
            recording: None,
        };
        board.set_parts(parts);
        board
    }

    pub fn set_parts(&mut self, parts: Vec<Part>) {
        // A button to GND is read with the pull-up on, as gpiozero's Button does.
        for p in &parts {
            if p.kind == PartKind::Button
                && let Some(l) = self.lines.get_mut(&p.pin)
                && l.mode.is_none()
            {
                l.pull = "pu";
            }
        }
        self.parts = parts;
        self.settle();
    }

    /// Presses or releases a button (or any part that drives its line).
    pub fn press(&mut self, part_id: &str, down: bool) {
        // A button shorts its line to GND; a motion sensor drives it high.
        let pins: Vec<(u8, u8)> = self
            .parts
            .iter()
            .filter(|p| p.id == part_id)
            .map(|p| (p.pin, u8::from(p.kind == PartKind::Pir)))
            .collect();
        for (pin, active) in pins {
            if let Some(l) = self.lines.get_mut(&pin) {
                l.external = down.then_some(active);
            }
        }
        self.settle();
    }

    /// Lit LEDs and active outputs, by part id.
    pub fn outputs(&self) -> BTreeMap<String, f64> {
        self.parts
            .iter()
            .filter(|p| !matches!(p.kind, PartKind::Button | PartKind::Pir))
            .map(|p| {
                let l = &self.lines[&p.pin];
                let v = match (l.mode, l.duty) {
                    (Some("pwm"), Some(d)) => d / 100.0,
                    (Some("out"), _) => f64::from(l.level),
                    _ => 0.0,
                };
                (p.id.clone(), v)
            })
            .collect()
    }

    fn settle(&mut self) {
        let mut changed = serde_json::Map::new();
        for (pin, l) in self.lines.iter_mut() {
            let level = match (l.mode, l.external) {
                (Some("out") | Some("pwm"), _) => l.level,
                (_, Some(v)) => v,
                _ => u8::from(l.pull == "pu"),
            };
            if level != l.level {
                changed.insert(pin.to_string(), level.into());
                if let Some(r) = self.recording.as_mut()
                    && r.pins.contains(pin)
                {
                    let ns = r.started.elapsed().as_nanos() as u64;
                    r.edges.push((ns, *pin, level));
                }
            }
            l.level = level;
        }
        if !changed.is_empty() {
            self.events.push(json!({"t": "levels", "v": changed}));
        }
    }

    /// Starts watching pins for edges, the way the helper's capture does.
    pub fn start_capture(&mut self, pins: &[u8]) {
        let watched: Vec<u8> = pins
            .iter()
            .copied()
            .filter(|p| {
                // Like the helper: the board's own outputs are not watched.
                self.lines
                    .get(p)
                    .is_some_and(|l| !matches!(l.mode, Some("out") | Some("pwm")))
            })
            .collect();
        let initial = watched
            .iter()
            .map(|p| (p.to_string(), self.lines[p].level.into()))
            .collect();
        self.recording = Some(Recording {
            started: std::time::Instant::now(),
            pins: watched,
            initial,
            edges: Vec::new(),
        });
    }

    /// Ends the capture with the helper's reply.
    pub fn finish_capture(&mut self, ms: u32) -> Value {
        let r = self.recording.take().unwrap_or(Recording {
            started: std::time::Instant::now(),
            pins: Vec::new(),
            initial: Default::default(),
            edges: Vec::new(),
        });
        let events: Vec<Value> = r.edges.iter().map(|(t, p, l)| json!([t, p, l])).collect();
        let t0 = r.edges.first().map(|e| e.0).unwrap_or(0);
        json!({"ok": true, "start": 0, "ms": ms, "initial": r.initial, "events": events, "truncated": false, "t0": t0})
    }

    pub fn take_events(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.events)
    }

    fn locked(pin: u8) -> Option<&'static str> {
        (pin <= 1).then_some("eeprom")
    }

    pub fn state(&self) -> Value {
        let pins: Vec<Value> = self
            .lines
            .iter()
            .map(|(pin, l)| {
                json!({
                    "pin": pin, "func": if l.mode == Some("out") || l.mode == Some("pwm") { "op" } else { "ip" },
                    "desc": format!("GPIO{pin}"), "pull": l.pull, "level": l.level,
                    "mode": l.mode, "deadline": null, "duty": l.duty, "freq": l.freq,
                    "locked": Self::locked(*pin),
                })
            })
            .collect();
        json!({"chip": "virtual", "lgpio": true, "pins": pins})
    }

    /// Handles one request exactly as the helper does and returns the reply.
    pub fn handle(&mut self, req: &Request) -> Value {
        if let Some(pin) = req.pin() {
            if pin > 27 {
                return json!({"ok": false, "error": "bad_pin"});
            }
            if let Some(r) = Self::locked(pin)
                && req.changes()
            {
                return json!({"ok": false, "error": format!("locked:{r}")});
            }
        }
        let reply = match req {
            Request::Ping => json!({"ok": true}),
            Request::State => json!({"ok": true, "state": self.state()}),
            Request::Probe { pin } => {
                let ext = self.lines[pin].external.is_some();
                json!({"ok": true, "external": ext, "up": if ext { 0 } else { 1 }, "down": 0})
            }
            Request::Output { pin, value, .. } => {
                let l = self.lines.get_mut(pin).expect("pin checked");
                if l.external.is_some() && !matches!(l.mode, Some("out") | Some("pwm")) {
                    return json!({"ok": false, "error": "driven", "probe": {"external": true}});
                }
                l.mode = Some("out");
                l.level = value.unwrap_or(l.level).min(1);
                json!({"ok": true, "level": l.level})
            }
            Request::Write { pin, value } => {
                let l = self.lines.get_mut(pin).expect("pin checked");
                if l.mode != Some("out") {
                    return json!({"ok": false, "error": "not_output"});
                }
                l.level = (*value).min(1);
                json!({"ok": true})
            }
            Request::Pwm { pin, freq, duty } => {
                let l = self.lines.get_mut(pin).expect("pin checked");
                if l.mode.is_none() || l.mode == Some("in") {
                    return json!({"ok": false, "error": "not_output"});
                }
                l.mode = Some("pwm");
                l.freq = Some(freq.clamp(0.1, 10_000.0));
                l.duty = Some(duty.clamp(0.0, 100.0));
                json!({"ok": true})
            }
            Request::Input { pin, pull } => {
                let l = self.lines.get_mut(pin).expect("pin checked");
                l.mode = Some("in");
                l.duty = None;
                l.freq = None;
                l.pull = match pull {
                    Some(crate::protocol::Pull::Up) => "pu",
                    Some(crate::protocol::Pull::Down) => "pd",
                    _ => "pn",
                };
                json!({"ok": true})
            }
            Request::Release { pin } => {
                let l = self.lines.get_mut(pin).expect("pin checked");
                l.mode = None;
                l.duty = None;
                l.freq = None;
                json!({"ok": true})
            }
            Request::ReleaseAll => {
                for l in self.lines.values_mut() {
                    l.mode = None;
                    l.duty = None;
                    l.freq = None;
                }
                json!({"ok": true})
            }
            Request::Extend { .. } => json!({"ok": true}),
            Request::Capture { pins, ms } => {
                // An instant capture; `start_capture` + `finish_capture` record over time.
                self.start_capture(pins);
                self.finish_capture(*ms)
            }
            Request::I2cScan { .. } => json!({"ok": true, "found": [0x76]}),
            Request::Buses => {
                json!({"ok": true, "i2c": ["i2c-1"], "spi": [], "serial": [], "w1": []})
            }
            Request::UartOpen { .. } | Request::UartClose => {
                json!({"ok": false, "error": "no_uart"})
            }
        };
        self.settle();
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Pull;

    fn parts() -> Vec<Part> {
        vec![
            Part {
                id: "led".into(),
                kind: PartKind::Led,
                pin: 17,
                name: String::new(),
                forward_v: None,
                current_ma: None,
                supply_v: None,
            },
            Part {
                id: "btn".into(),
                kind: PartKind::Button,
                pin: 27,
                name: String::new(),
                forward_v: None,
                current_ma: None,
                supply_v: None,
            },
        ]
    }

    #[test]
    fn led_follows_output() {
        let mut b = VirtualBoard::new(parts());
        assert_eq!(b.outputs()["led"], 0.0);
        assert_eq!(
            b.handle(&Request::Output {
                pin: 17,
                value: Some(1),
                timeout: 60
            })["ok"],
            true
        );
        assert_eq!(b.outputs()["led"], 1.0);
        b.handle(&Request::Pwm {
            pin: 17,
            freq: 100.0,
            duty: 25.0,
        });
        assert_eq!(b.outputs()["led"], 0.25);
        b.handle(&Request::ReleaseAll);
        assert_eq!(b.outputs()["led"], 0.0);
    }

    #[test]
    fn button_pulls_low_and_refuses_output() {
        let mut b = VirtualBoard::new(parts());
        b.handle(&Request::Input {
            pin: 27,
            pull: Some(Pull::Up),
        });
        b.take_events();
        b.press("btn", true);
        let ev = b.take_events();
        assert_eq!(ev[0]["v"]["27"], 0);
        assert_eq!(
            b.handle(&Request::Output {
                pin: 27,
                value: Some(1),
                timeout: 5
            })["error"],
            "driven"
        );
        b.press("btn", false);
        assert_eq!(b.take_events()[0]["v"]["27"], 1);
    }

    #[test]
    fn a_wired_button_works_without_setting_a_pull() {
        // GPIO27 is pulled down at power-on; wiring a button pulls it up like gpiozero does.
        let mut b = VirtualBoard::new(parts());
        b.take_events();
        b.press("btn", true);
        assert_eq!(b.take_events()[0]["v"]["27"], 0);
        b.press("btn", false);
        assert_eq!(b.take_events()[0]["v"]["27"], 1);
    }

    #[test]
    fn a_capture_records_button_presses() {
        let mut b = VirtualBoard::new(parts());
        b.start_capture(&[27, 17]);
        b.press("btn", true);
        b.press("btn", false);
        let r = b.finish_capture(1000);
        let ev = r["events"].as_array().unwrap();
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0][1], 27);
        assert_eq!(ev[0][2], 0);
        assert_eq!(ev[1][2], 1);
        assert_eq!(r["initial"]["27"], 1);
    }

    #[test]
    fn a_motion_sensor_drives_its_line_high() {
        let mut b = VirtualBoard::new(vec![Part {
            id: "pir".into(),
            kind: PartKind::Pir,
            pin: 22,
            name: String::new(),
            forward_v: None,
            current_ma: None,
            supply_v: None,
        }]);
        b.take_events();
        b.press("pir", true);
        assert_eq!(b.take_events()[0]["v"]["22"], 1);
    }

    #[test]
    fn eeprom_lines_are_locked() {
        let mut b = VirtualBoard::default();
        assert_eq!(
            b.handle(&Request::Output {
                pin: 0,
                value: Some(1),
                timeout: 5
            })["error"],
            "locked:eeprom"
        );
        assert_eq!(
            b.handle(&Request::Write { pin: 5, value: 1 })["error"],
            "not_output"
        );
        assert_eq!(
            b.handle(&Request::State)["state"]["pins"]
                .as_array()
                .unwrap()
                .len(),
            28
        );
    }
}
