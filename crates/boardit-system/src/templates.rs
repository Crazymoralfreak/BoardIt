//! Ready systems to start from. Each one passes the checks and works in the emulator
//! (the tests in `check` and `sim` hold them to that).

use serde::Serialize;
use serde_json::json;

use crate::model::{Action, Edge, End, Link, LinkKind, Node, Rule, System, Trigger, Wire};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub name_ru: &'static str,
    pub about: &'static str,
    pub about_ru: &'static str,
}

pub fn list() -> Vec<TemplateInfo> {
    vec![
        TemplateInfo {
            id: "weather-station",
            name: "Weather station",
            name_ru: "Метеостанция",
            about: "Raspberry Pi with a BME280 and an OLED on I2C; sends the readings to Home Assistant over MQTT and warns when it is hot",
            about_ru: "Raspberry Pi с BME280 и OLED на I2C: отправляет показания в Home Assistant по MQTT и предупреждает о жаре",
        },
        TemplateInfo {
            id: "smart-relay",
            name: "Smart relay",
            name_ru: "Умное реле",
            about: "A button on a Raspberry Pi switches a relay on an ESP32 over MQTT",
            about_ru: "Кнопка на Raspberry Pi включает реле на ESP32 по MQTT",
        },
        TemplateInfo {
            id: "watering",
            name: "Plant watering",
            name_ru: "Полив растений",
            about: "ESP32 with a soil sensor runs a pump through a relay for 5 seconds when the soil is dry",
            about_ru: "ESP32 с датчиком почвы включает насос через реле на 5 секунд, когда земля сухая",
        },
        TemplateInfo {
            id: "alarm",
            name: "Security alarm",
            name_ru: "Охранная сигнализация",
            about: "A motion sensor on a Raspberry Pi lights the alarm LED and sends a message to Telegram through MQTT",
            about_ru: "Датчик движения на Raspberry Pi зажигает светодиод тревоги и отправляет сообщение в Telegram через MQTT",
        },
    ]
}

struct B {
    s: System,
}

impl B {
    fn new(name: &str, note: &str) -> Self {
        let mut s = System::new(name);
        s.note = note.into();
        Self { s }
    }
    fn node(&mut self, id: &str, part: &str, label: &str, x: f64, y: f64) -> &mut Self {
        self.s.nodes.push(Node {
            id: id.into(),
            part: part.into(),
            label: label.into(),
            x,
            y,
            rot: 0,
            props: Default::default(),
            binding: None,
        });
        self
    }
    /// Turns the last node added clockwise (the layout «Arrange» gives).
    fn turned(&mut self, rot: u16) -> &mut Self {
        if let Some(n) = self.s.nodes.last_mut() {
            n.rot = rot;
        }
        self
    }
    fn wire(&mut self, a: (&str, &str), b: (&str, &str)) -> &mut Self {
        let id = self.s.next_id("w");
        self.s.wires.push(Wire {
            id,
            a: End {
                node: a.0.into(),
                pin: a.1.into(),
            },
            b: End {
                node: b.0.into(),
                pin: b.1.into(),
            },
            points: vec![],
            color: None,
        });
        self
    }
    fn link(&mut self, kind: LinkKind, a: &str, b: &str) -> &mut Self {
        let id = self.s.next_id("l");
        self.s.links.push(Link {
            id,
            kind,
            a: a.into(),
            b: b.into(),
            note: String::new(),
        });
        self
    }
    fn rule(&mut self, node: &str, name: &str, when: Trigger, then: Vec<Action>) -> &mut Self {
        let id = self.s.next_id("r");
        self.s.rules.push(Rule {
            id,
            node: node.into(),
            name: name.into(),
            when,
            then,
        });
        self
    }
}

pub fn get(id: &str) -> Option<System> {
    let mut b;
    match id {
        "smart-relay" => {
            b = B::new("Умное реле", "Кнопка на Pi → MQTT → реле на ESP32");
            b.node("n1", "rpi5", "Raspberry Pi", 0.0, 0.0)
                .node("n2", "esp32-devkitc", "ESP32", 1430.0, 0.0)
                .node("n3", "button", "Кнопка", 580.0, 110.0)
                .node("n4", "mqtt-broker", "MQTT", 780.0, -200.0)
                .node("n5", "relay", "Реле", 870.0, 180.0)
                .turned(180)
                .wire(("n3", "SIG"), ("n1", "GPIO17"))
                .wire(("n3", "GND"), ("n1", "GND-9"))
                .wire(("n5", "IN"), ("n2", "GPIO26"))
                .wire(("n5", "VCC"), ("n2", "5V"))
                .wire(("n5", "GND"), ("n2", "GND"))
                .link(LinkKind::Mqtt, "n1", "n4")
                .link(LinkKind::Mqtt, "n2", "n4")
                .rule(
                    "n1",
                    "Кнопка → MQTT",
                    Trigger::Pin {
                        pin: "GPIO17".into(),
                        edge: Edge::Falling,
                    },
                    vec![Action::Publish {
                        topic: "home/relay".into(),
                        payload: "toggle".into(),
                        after_ms: 0,
                    }],
                )
                .rule(
                    "n2",
                    "MQTT → реле",
                    Trigger::Mqtt {
                        topic: "home/relay".into(),
                        payload: "toggle".into(),
                    },
                    vec![Action::Toggle {
                        pin: "GPIO26".into(),
                        after_ms: 0,
                    }],
                );
        }
        "watering" => {
            b = B::new("Полив растений", "Сухая земля → насос на 5 секунд");
            b.node("n1", "esp32-devkitc", "ESP32", 690.0, 0.0)
                .node("n2", "soil", "Датчик почвы", 0.0, 60.0)
                .turned(180)
                .node("n3", "psu-5v", "Блок питания", 570.0, 520.0)
                .node("n4", "relay", "Реле насоса", 80.0, 270.0)
                .turned(180)
                .node("n5", "pump", "Насос", 550.0, 790.0)
                .wire(("n2", "VCC"), ("n1", "3V3"))
                .wire(("n2", "GND"), ("n1", "GND"))
                .wire(("n2", "DO"), ("n1", "GPIO34"))
                .wire(("n3", "V5"), ("n1", "5V"))
                .wire(("n3", "GND"), ("n1", "GND"))
                .wire(("n4", "IN"), ("n1", "GPIO25"))
                .wire(("n4", "VCC"), ("n3", "V5"))
                .wire(("n4", "GND"), ("n3", "GND"))
                .wire(("n4", "COM"), ("n3", "V5"))
                .wire(("n4", "NO"), ("n5", "VCC"))
                .wire(("n5", "GND"), ("n3", "GND"))
                .rule(
                    "n1",
                    "Сухо → полить",
                    Trigger::Pin {
                        pin: "GPIO34".into(),
                        edge: Edge::Rising,
                    },
                    vec![
                        Action::Set {
                            pin: "GPIO25".into(),
                            level: true,
                            after_ms: 0,
                        },
                        Action::Set {
                            pin: "GPIO25".into(),
                            level: false,
                            after_ms: 5000,
                        },
                    ],
                );
        }
        "alarm" => {
            b = B::new(
                "Охранная сигнализация",
                "Движение → светодиод и сообщение в Telegram",
            );
            b.node("n1", "rpi5", "Raspberry Pi", 0.0, 0.0)
                .node("n2", "pir", "Датчик движения", 630.0, 10.0)
                .turned(90)
                .node("n3", "led", "Тревога", 630.0, 250.0)
                .turned(90)
                .node("n4", "mqtt-broker", "MQTT", 130.0, -200.0)
                .node("n5", "telegram", "Telegram", -80.0, -200.0)
                .wire(("n2", "VCC"), ("n1", "5V-2"))
                .wire(("n2", "GND"), ("n1", "GND-6"))
                .wire(("n2", "OUT"), ("n1", "GPIO4"))
                .wire(("n3", "SIG"), ("n1", "GPIO27"))
                .wire(("n3", "GND"), ("n1", "GND-14"))
                .link(LinkKind::Mqtt, "n1", "n4")
                .link(LinkKind::Mqtt, "n5", "n4")
                .rule(
                    "n1",
                    "Движение → тревога",
                    Trigger::Pin {
                        pin: "GPIO4".into(),
                        edge: Edge::Rising,
                    },
                    vec![
                        Action::Set {
                            pin: "GPIO27".into(),
                            level: true,
                            after_ms: 0,
                        },
                        Action::Publish {
                            topic: "home/alarm".into(),
                            payload: "motion".into(),
                            after_ms: 0,
                        },
                        Action::Set {
                            pin: "GPIO27".into(),
                            level: false,
                            after_ms: 10000,
                        },
                    ],
                );
        }
        "weather-station" => {
            b = B::new(
                "Метеостанция",
                "BME280 и OLED на I2C, показания в Home Assistant",
            );
            b.node("n1", "rpi5", "Raspberry Pi", 0.0, 0.0)
                .node("n2", "bme280", "BME280", 670.0, 40.0)
                .turned(90)
                .node("n3", "oled", "Экран", 670.0, 200.0)
                .turned(270)
                .node("n4", "mqtt-broker", "MQTT", 130.0, -200.0)
                .node("n5", "home-assistant", "Home Assistant", -80.0, -200.0)
                .wire(("n2", "VCC"), ("n1", "3V3-1"))
                .wire(("n2", "GND"), ("n1", "GND-6"))
                .wire(("n2", "SDA"), ("n1", "GPIO2"))
                .wire(("n2", "SCL"), ("n1", "GPIO3"))
                .wire(("n3", "VCC"), ("n1", "3V3-17"))
                .wire(("n3", "GND"), ("n1", "GND-14"))
                .wire(("n3", "SDA"), ("n1", "GPIO2"))
                .wire(("n3", "SCL"), ("n1", "GPIO3"))
                .link(LinkKind::Mqtt, "n1", "n4")
                .link(LinkKind::Mqtt, "n5", "n4")
                .rule(
                    "n1",
                    "Каждую секунду",
                    Trigger::Every { ms: 1000 },
                    vec![
                        Action::Publish {
                            topic: "home/weather".into(),
                            payload: "{temperature}".into(),
                            after_ms: 0,
                        },
                        Action::Value {
                            target: "n3".into(),
                            value: json!("{temperature} °C"),
                            after_ms: 0,
                        },
                    ],
                )
                .rule(
                    "n1",
                    "Жарко",
                    Trigger::Sensor {
                        sensor: "n2".into(),
                        quantity: "temperature".into(),
                        above: Some(30.0),
                        below: None,
                    },
                    vec![Action::Publish {
                        topic: "home/weather/alert".into(),
                        payload: "hot".into(),
                        after_ms: 0,
                    }],
                );
        }
        _ => return None,
    }
    Some(b.s)
}
