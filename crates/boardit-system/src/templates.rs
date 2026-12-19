//! Ready systems to start from. Each one passes the checks and works in the emulator
//! (the tests in `check` and `sim` hold them to that).

use serde::Serialize;
use serde_json::json;

use crate::model::{
    Action, Cond, Edge, End, Link, LinkKind, Node, Rule, Scenario, System, Trigger, Wire,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub name_ru: &'static str,
    pub about: &'static str,
    pub about_ru: &'static str,
    /// "home", "security", "learn" or "monitor": how the New System window groups them.
    pub group: &'static str,
}

const fn t(
    id: &'static str,
    group: &'static str,
    name: &'static str,
    name_ru: &'static str,
    about: &'static str,
    about_ru: &'static str,
) -> TemplateInfo {
    TemplateInfo {
        id,
        name,
        name_ru,
        about,
        about_ru,
        group,
    }
}

pub fn list() -> Vec<TemplateInfo> {
    vec![
        TemplateInfo {
            id: "weather-station",
            group: "monitor",
            name: "Weather station",
            name_ru: "Метеостанция",
            about: "Raspberry Pi with a BME280 and an OLED on I2C; sends the readings to Home Assistant over MQTT and warns when it is hot",
            about_ru: "Raspberry Pi с BME280 и OLED на I2C: отправляет показания в Home Assistant по MQTT и предупреждает о жаре",
        },
        TemplateInfo {
            id: "smart-relay",
            group: "home",
            name: "Smart relay",
            name_ru: "Умное реле",
            about: "A button on a Raspberry Pi switches a relay on an ESP32 over MQTT",
            about_ru: "Кнопка на Raspberry Pi включает реле на ESP32 по MQTT",
        },
        TemplateInfo {
            id: "watering",
            group: "home",
            name: "Plant watering",
            name_ru: "Полив растений",
            about: "ESP32 with a soil sensor runs a pump through a relay for 5 seconds when the soil is dry",
            about_ru: "ESP32 с датчиком почвы включает насос через реле на 5 секунд, когда земля сухая",
        },
        TemplateInfo {
            id: "alarm",
            group: "security",
            name: "Security alarm",
            name_ru: "Охранная сигнализация",
            about: "A motion sensor on a Raspberry Pi lights the alarm LED and sends a message to Telegram through MQTT",
            about_ru: "Датчик движения на Raspberry Pi зажигает светодиод тревоги и отправляет сообщение в Telegram через MQTT",
        },
        t(
            "greenhouse",
            "home",
            "Smart greenhouse",
            "Умная теплица",
            "ESP32 with a DHT22 and a soil sensor: waters, runs a fan when it is hot, keeps a grow light on from 6 to 22, reports to Home Assistant",
            "ESP32 с DHT22 и датчиком почвы: поливает, включает вентилятор в жару, держит фитосвет с 6 до 22, шлёт показания в Home Assistant",
        ),
        t(
            "thermostat",
            "home",
            "Thermostat",
            "Термостат",
            "Raspberry Pi with a DS18B20 keeps 20–22 °C with a heater through a relay and shows the temperature on an OLED",
            "Raspberry Pi с DS18B20 держит 20–22 °C нагревателем через реле и показывает температуру на OLED",
        ),
        t(
            "water-tank",
            "home",
            "Water tank",
            "Бак с водой",
            "An HC-SR04 over the tank measures the level; the ESP32 tops it up with a pump. ECHO goes through a 5 → 3.3 V divider",
            "HC-SR04 над баком меряет уровень, ESP32 доливает насосом; ECHO идёт через делитель 5 → 3,3 В",
        ),
        t(
            "autolight",
            "home",
            "Automatic light",
            "Автосвет",
            "Dark and someone moves: an addressable LED strip lights for 30 seconds",
            "Темно и есть движение — адресная лента горит 30 секунд",
        ),
        t(
            "door",
            "security",
            "Door sensor",
            "Датчик двери",
            "A reed switch on the door: opened → a beep and a Telegram message through MQTT",
            "Геркон на двери: открыли — пищалка и сообщение в Telegram через MQTT",
        ),
        t(
            "rfid-lock",
            "security",
            "Card lock",
            "Замок по карте",
            "An RC522 on a Raspberry Pi: a known card opens a solenoid lock for 3 seconds, an unknown one lights red",
            "RC522 на Raspberry Pi: своя карта открывает электрозамок на 3 секунды, чужая зажигает красный",
        ),
        t(
            "gas",
            "security",
            "Gas alarm",
            "Датчик газа",
            "An MQ-2 on an ESP32: gas or smoke → a buzzer and an MQTT alarm. DOUT goes through a 5 → 3.3 V divider",
            "MQ-2 на ESP32: газ или дым — пищалка и тревога по MQTT; DOUT идёт через делитель 5 → 3,3 В",
        ),
        t(
            "traffic-light",
            "learn",
            "Traffic light with a button",
            "Светофор с кнопкой",
            "Arduino Uno: green for cars; the pedestrian button gives yellow, then red for 7 seconds, then green again",
            "Arduino Uno: зелёный для машин; кнопка пешехода — жёлтый, красный на 7 секунд, снова зелёный",
        ),
        t(
            "night-light",
            "learn",
            "Night light",
            "Ночник",
            "A potentiometer on an ESP32 sets an LED's brightness with PWM",
            "Потенциометр на ESP32 задаёт яркость светодиода через ШИМ",
        ),
        t(
            "scale",
            "learn",
            "Scale",
            "Весы",
            "A load cell through an HX711 on an ESP32, the weight on an OLED",
            "Тензодатчик через HX711 на ESP32, вес на OLED",
        ),
        t(
            "robot",
            "learn",
            "Robot car",
            "Робот-тележка",
            "An ESP32 drives two motors through an L298N and turns away from obstacles it sees with a distance sensor",
            "ESP32 ведёт два мотора через L298N и объезжает препятствия по дальномеру",
        ),
        t(
            "stepper",
            "learn",
            "Stepper motor",
            "Шаговый двигатель",
            "A 28BYJ-48 through a ULN2003: two buttons turn it a quarter turn forward and back",
            "28BYJ-48 через ULN2003: две кнопки поворачивают на четверть оборота вперёд и назад",
        ),
        t(
            "power-meter",
            "monitor",
            "Power meter",
            "Учёт питания",
            "An INA219 measures a fan's current and voltage; a Raspberry Pi shows them on an OLED and sends them to Home Assistant",
            "INA219 меряет ток и напряжение вентилятора; Raspberry Pi показывает их на OLED и шлёт в Home Assistant",
        ),
        t(
            "air-quality",
            "monitor",
            "Air quality",
            "Качество воздуха",
            "An MQ-135 and a DHT22 on an ESP32 report to Home Assistant; an LED asks to open a window when the air is bad",
            "MQ-135 и DHT22 на ESP32 шлют показания в Home Assistant; светодиод просит проветрить при плохом воздухе",
        ),
        t(
            "temp-logger",
            "monitor",
            "Temperature logger",
            "Логгер температуры",
            "A BME280 on a Raspberry Pi sends temperature, humidity and pressure to Home Assistant once a minute",
            "BME280 на Raspberry Pi раз в минуту отправляет температуру, влажность и давление в Home Assistant",
        ),
    ]
}

fn set(pin: &str, level: bool, after_ms: u64) -> Action {
    Action::Set {
        pin: pin.into(),
        level,
        after_ms,
    }
}

fn pwm(pin: &str, duty: f64) -> Action {
    Action::Pwm {
        pin: pin.into(),
        duty: json!(duty),
        after_ms: 0,
    }
}

fn publish(topic: &str, payload: &str) -> Action {
    Action::Publish {
        topic: topic.into(),
        payload: payload.into(),
        after_ms: 0,
    }
}

fn value(target: &str, text: &str) -> Action {
    Action::Value {
        target: target.into(),
        value: json!(text),
        after_ms: 0,
    }
}

fn pixels(target: &str, color: &str, after_ms: u64) -> Action {
    Action::Pixels {
        target: target.into(),
        color: color.into(),
        after_ms,
    }
}

fn step(target: &str, steps: i64) -> Action {
    Action::Step {
        target: target.into(),
        steps,
        after_ms: 0,
    }
}

fn pin_t(pin: &str, edge: Edge) -> Trigger {
    Trigger::Pin {
        pin: pin.into(),
        edge,
    }
}

fn sensor_t(sensor: &str, quantity: &str, above: Option<f64>, below: Option<f64>) -> Trigger {
    Trigger::Sensor {
        sensor: sensor.into(),
        quantity: quantity.into(),
        above,
        below,
    }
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
            plug: false,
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
        self.rule_if(node, name, when, vec![], then)
    }
    fn rule_if(
        &mut self,
        node: &str,
        name: &str,
        when: Trigger,
        only_if: Vec<Cond>,
        then: Vec<Action>,
    ) -> &mut Self {
        let id = self.s.next_id("r");
        self.s.rules.push(Rule {
            id,
            node: node.into(),
            name: name.into(),
            when,
            only_if,
            then,
        });
        self
    }
    /// A property of the last node added.
    fn prop(&mut self, k: &str, v: serde_json::Value) -> &mut Self {
        if let Some(n) = self.s.nodes.last_mut() {
            n.props.insert(k.into(), v);
        }
        self
    }
    fn scenario(&mut self, node: &str, quantity: &str, sc: Scenario) -> &mut Self {
        self.s
            .sim
            .scenarios
            .entry(node.into())
            .or_default()
            .insert(quantity.into(), sc);
        self
    }
    /// Where «Arrange» puts the nodes: (id, x, y, quarter turns in degrees).
    fn place(&mut self, at: &[(&str, f64, f64, u16)]) {
        for (id, x, y, rot) in at {
            if let Some(n) = self.s.nodes.iter_mut().find(|n| n.id == *id) {
                n.x = *x;
                n.y = *y;
                n.rot = *rot;
            }
        }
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
        "greenhouse" => {
            b = B::new(
                "Умная теплица",
                "DHT22 и датчик почвы на ESP32: полив, вентилятор и фитосвет по часам, показания в Home Assistant",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "dht22", "Воздух", 0.0, 0.0)
                .node("n3", "soil", "Почва", 0.0, 0.0)
                .node("n4", "relay", "Реле полива", 0.0, 0.0)
                .node("n5", "relay", "Реле вентилятора", 0.0, 0.0)
                .node("n6", "relay", "Реле света", 0.0, 0.0)
                .node("n7", "psu-5v", "Блок 5 В", 0.0, 0.0)
                .node("n8", "pump", "Насос", 0.0, 0.0)
                .node("n9", "fan", "Вентилятор", 0.0, 0.0)
                .node("n10", "psu-12v", "Блок 12 В", 0.0, 0.0)
                .node("n11", "grow-light", "Фитолента", 0.0, 0.0)
                .node("n12", "mqtt-broker", "MQTT", 0.0, 0.0)
                .node("n13", "home-assistant", "Home Assistant", 0.0, 0.0)
                .wire(("n2", "VCC"), ("n1", "3V3"))
                .wire(("n2", "GND"), ("n1", "GND"))
                .wire(("n2", "DATA"), ("n1", "GPIO4"))
                .wire(("n3", "VCC"), ("n1", "3V3"))
                .wire(("n3", "GND"), ("n1", "GND"))
                .wire(("n3", "DO"), ("n1", "GPIO34"))
                .wire(("n7", "V5"), ("n1", "5V"))
                .wire(("n7", "GND"), ("n1", "GND-2"));
            for (relay, pin) in [("n4", "GPIO25"), ("n5", "GPIO26"), ("n6", "GPIO27")] {
                b.wire((relay, "IN"), ("n1", pin))
                    .wire((relay, "VCC"), ("n7", "V5"))
                    .wire((relay, "GND"), ("n7", "GND"));
            }
            b.wire(("n4", "COM"), ("n7", "V5"))
                .wire(("n4", "NO"), ("n8", "VCC"))
                .wire(("n8", "GND"), ("n7", "GND"))
                .wire(("n5", "COM"), ("n7", "V5"))
                .wire(("n5", "NO"), ("n9", "VCC"))
                .wire(("n9", "GND"), ("n7", "GND"))
                .wire(("n6", "COM"), ("n10", "V12"))
                .wire(("n6", "NO"), ("n11", "VCC"))
                .wire(("n11", "GND"), ("n10", "GND"))
                .link(LinkKind::Mqtt, "n1", "n12")
                .link(LinkKind::Mqtt, "n13", "n12")
                .rule(
                    "n1",
                    "Сухо → полить",
                    pin_t("GPIO34", Edge::Rising),
                    vec![set("GPIO25", true, 0), set("GPIO25", false, 5000)],
                )
                .rule(
                    "n1",
                    "Жарко → вентилятор",
                    sensor_t("n2", "temperature", Some(28.0), None),
                    vec![set("GPIO26", true, 0)],
                )
                .rule(
                    "n1",
                    "Остыло → выключить",
                    sensor_t("n2", "temperature", None, Some(25.0)),
                    vec![set("GPIO26", false, 0)],
                )
                .rule_if(
                    "n1",
                    "Свет днём",
                    Trigger::Every { ms: 60_000 },
                    vec![Cond::Hours { from: 6, to: 22 }],
                    vec![set("GPIO27", true, 0)],
                )
                .rule_if(
                    "n1",
                    "Ночью без света",
                    Trigger::Every { ms: 60_000 },
                    vec![Cond::Hours { from: 22, to: 6 }],
                    vec![set("GPIO27", false, 0)],
                )
                .rule(
                    "n1",
                    "Отчёт",
                    Trigger::Every { ms: 10_000 },
                    vec![
                        publish("greenhouse/temperature", "{temperature}"),
                        publish("greenhouse/humidity", "{humidity}"),
                    ],
                )
                .scenario(
                    "n2",
                    "temperature",
                    Scenario::Day {
                        from: 20.0,
                        to: 32.0,
                        ms: 60_000,
                    },
                )
                .scenario(
                    "n3",
                    "moisture",
                    Scenario::Line {
                        from: 60.0,
                        to: 20.0,
                        ms: 30_000,
                    },
                );
        }
        "thermostat" => {
            b = B::new(
                "Термостат",
                "DS18B20 на Raspberry Pi держит 20–22 °C нагревателем через реле и показывает температуру на OLED",
            );
            b.node("n1", "rpi5", "Raspberry Pi", 0.0, 0.0)
                .node("n2", "ds18b20", "Термометр", 0.0, 0.0)
                .node("n3", "relay", "Реле нагрева", 0.0, 0.0)
                .node("n4", "psu-12v", "Блок 12 В", 0.0, 0.0)
                .node("n5", "heater", "Нагреватель", 0.0, 0.0)
                .node("n6", "oled", "Экран", 0.0, 0.0)
                .wire(("n2", "VCC"), ("n1", "3V3-17"))
                .wire(("n2", "GND"), ("n1", "GND-14"))
                .wire(("n2", "DQ"), ("n1", "GPIO4"))
                .wire(("n3", "IN"), ("n1", "GPIO17"))
                .wire(("n3", "VCC"), ("n1", "5V-4"))
                .wire(("n3", "GND"), ("n1", "GND-6"))
                .wire(("n3", "COM"), ("n4", "V12"))
                .wire(("n3", "NO"), ("n5", "VCC"))
                .wire(("n5", "GND"), ("n4", "GND"))
                .wire(("n6", "VCC"), ("n1", "3V3-1"))
                .wire(("n6", "GND"), ("n1", "GND-14"))
                .wire(("n6", "SDA"), ("n1", "GPIO2"))
                .wire(("n6", "SCL"), ("n1", "GPIO3"))
                .rule(
                    "n1",
                    "Холодно → греть",
                    sensor_t("n2", "temperature", None, Some(20.0)),
                    vec![set("GPIO17", true, 0)],
                )
                .rule(
                    "n1",
                    "Тепло → не греть",
                    sensor_t("n2", "temperature", Some(22.0), None),
                    vec![set("GPIO17", false, 0)],
                )
                .rule(
                    "n1",
                    "Показать",
                    Trigger::Every { ms: 2000 },
                    vec![value("n6", "{temperature} °C")],
                )
                .scenario(
                    "n2",
                    "temperature",
                    Scenario::Day {
                        from: 17.0,
                        to: 24.0,
                        ms: 60_000,
                    },
                );
        }
        "water-tank" => {
            b = B::new(
                "Бак с водой",
                "HC-SR04 над баком меряет уровень, ESP32 доливает насосом через реле; ECHO идёт через делитель 5 → 3,3 В",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "hcsr04", "Дальномер", 0.0, 0.0)
                .node("n3", "divider", "Делитель ECHO", 0.0, 0.0)
                .node("n4", "relay", "Реле насоса", 0.0, 0.0)
                .node("n5", "psu-5v", "Блок питания", 0.0, 0.0)
                .node("n6", "pump", "Насос", 0.0, 0.0)
                .wire(("n5", "V5"), ("n1", "5V"))
                .wire(("n5", "GND"), ("n1", "GND"))
                .wire(("n2", "VCC"), ("n5", "V5"))
                .wire(("n2", "GND"), ("n1", "GND-2"))
                .wire(("n2", "TRIG"), ("n1", "GPIO23"))
                .wire(("n2", "ECHO"), ("n3", "IN"))
                .wire(("n3", "OUT"), ("n1", "GPIO22"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .wire(("n4", "IN"), ("n1", "GPIO25"))
                .wire(("n4", "VCC"), ("n5", "V5"))
                .wire(("n4", "GND"), ("n5", "GND"))
                .wire(("n4", "COM"), ("n5", "V5"))
                .wire(("n4", "NO"), ("n6", "VCC"))
                .wire(("n6", "GND"), ("n5", "GND"))
                .rule(
                    "n1",
                    "Мало воды → долить",
                    sensor_t("n2", "distance", Some(80.0), None),
                    vec![set("GPIO25", true, 0)],
                )
                .rule(
                    "n1",
                    "Полный → стоп",
                    sensor_t("n2", "distance", None, Some(20.0)),
                    vec![set("GPIO25", false, 0)],
                )
                .scenario(
                    "n2",
                    "distance",
                    Scenario::Points {
                        points: vec![(0, 50.0), (5_000, 90.0), (15_000, 15.0), (25_000, 60.0)],
                    },
                );
        }
        "autolight" => {
            b = B::new(
                "Автосвет",
                "Темно и есть движение → адресная лента горит 30 секунд",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "ldr", "Освещённость", 0.0, 0.0)
                .node("n3", "pir", "Датчик движения", 0.0, 0.0)
                .node("n4", "ws2812", "Лента", 0.0, 0.0)
                .node("n5", "psu-5v", "Блок питания", 0.0, 0.0)
                .wire(("n5", "V5"), ("n1", "5V"))
                .wire(("n5", "GND"), ("n1", "GND"))
                .wire(("n2", "VCC"), ("n1", "3V3"))
                .wire(("n2", "GND"), ("n1", "GND-2"))
                .wire(("n2", "AO"), ("n1", "GPIO34"))
                .wire(("n3", "VCC"), ("n5", "V5"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .wire(("n3", "OUT"), ("n1", "GPIO27"))
                .wire(("n4", "VCC"), ("n5", "V5"))
                .wire(("n4", "GND"), ("n5", "GND"))
                .wire(("n4", "DIN"), ("n1", "GPIO13"))
                .rule_if(
                    "n1",
                    "Движение в темноте",
                    pin_t("GPIO27", Edge::Rising),
                    vec![Cond::Sensor {
                        sensor: "n2".into(),
                        quantity: "light".into(),
                        above: None,
                        below: Some(50.0),
                    }],
                    vec![pixels("n4", "#ffd27a", 0), pixels("n4", "#000000", 30_000)],
                )
                .scenario(
                    "n2",
                    "light",
                    Scenario::Day {
                        from: 0.0,
                        to: 800.0,
                        ms: 120_000,
                    },
                );
        }
        "door" => {
            b = B::new(
                "Датчик двери",
                "Геркон на двери: открыли → пищалка и сообщение в Telegram через MQTT",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "reed", "Геркон", 0.0, 0.0)
                .node("n3", "buzzer-module", "Пищалка", 0.0, 0.0)
                .node("n4", "mqtt-broker", "MQTT", 0.0, 0.0)
                .node("n5", "telegram", "Telegram", 0.0, 0.0)
                .wire(("n2", "SIG"), ("n1", "GPIO14"))
                .wire(("n2", "GND"), ("n1", "GND"))
                .wire(("n3", "SIG"), ("n1", "GPIO26"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .wire(("n3", "VCC"), ("n1", "5V"))
                .link(LinkKind::Mqtt, "n1", "n4")
                .link(LinkKind::Mqtt, "n5", "n4")
                .rule(
                    "n1",
                    "Дверь открыта",
                    pin_t("GPIO14", Edge::Rising),
                    vec![
                        set("GPIO26", true, 0),
                        publish("home/door", "open"),
                        set("GPIO26", false, 2000),
                    ],
                )
                .rule(
                    "n1",
                    "Дверь закрыта",
                    pin_t("GPIO14", Edge::Falling),
                    vec![publish("home/door", "closed")],
                );
        }
        "rfid-lock" => {
            b = B::new(
                "Замок по карте",
                "RC522 на Raspberry Pi: своя карта открывает электрозамок на 3 секунды, чужая зажигает красный",
            );
            b.node("n1", "rpi5", "Raspberry Pi", 0.0, 0.0)
                .node("n2", "rc522", "Считыватель", 0.0, 0.0)
                .node("n3", "relay", "Реле замка", 0.0, 0.0)
                .node("n4", "psu-12v", "Блок 12 В", 0.0, 0.0)
                .node("n5", "lock", "Замок", 0.0, 0.0)
                .node("n6", "led", "Открыто", 0.0, 0.0)
                .prop("color", json!("green"))
                .node("n7", "led", "Чужая карта", 0.0, 0.0)
                .wire(("n2", "SDA"), ("n1", "GPIO8"))
                .wire(("n2", "SCK"), ("n1", "GPIO11"))
                .wire(("n2", "MOSI"), ("n1", "GPIO10"))
                .wire(("n2", "MISO"), ("n1", "GPIO9"))
                .wire(("n2", "RST"), ("n1", "GPIO25"))
                .wire(("n2", "GND"), ("n1", "GND-20"))
                .wire(("n2", "3V3"), ("n1", "3V3-17"))
                .wire(("n3", "IN"), ("n1", "GPIO17"))
                .wire(("n3", "VCC"), ("n1", "5V-2"))
                .wire(("n3", "GND"), ("n1", "GND-6"))
                .wire(("n3", "COM"), ("n4", "V12"))
                .wire(("n3", "NO"), ("n5", "VCC"))
                .wire(("n5", "GND"), ("n4", "GND"))
                .wire(("n6", "SIG"), ("n1", "GPIO27"))
                .wire(("n6", "GND"), ("n1", "GND-14"))
                .wire(("n7", "SIG"), ("n1", "GPIO22"))
                .wire(("n7", "GND"), ("n1", "GND-9"))
                .rule(
                    "n1",
                    "Своя карта → открыть",
                    Trigger::Card {
                        sensor: "n2".into(),
                        cards: vec!["584190971230".into()],
                        other: false,
                    },
                    vec![
                        set("GPIO17", true, 0),
                        set("GPIO27", true, 0),
                        set("GPIO17", false, 3000),
                        set("GPIO27", false, 3000),
                    ],
                )
                .rule(
                    "n1",
                    "Чужая карта",
                    Trigger::Card {
                        sensor: "n2".into(),
                        cards: vec!["584190971230".into()],
                        other: true,
                    },
                    vec![set("GPIO22", true, 0), set("GPIO22", false, 1000)],
                );
        }
        "gas" => {
            b = B::new(
                "Датчик газа",
                "MQ-2 на ESP32: газ или дым → пищалка и тревога по MQTT; DOUT идёт через делитель 5 → 3,3 В",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "mq2", "MQ-2", 0.0, 0.0)
                .node("n3", "divider", "Делитель", 0.0, 0.0)
                .node("n4", "buzzer-module", "Пищалка", 0.0, 0.0)
                .node("n5", "psu-5v", "Блок питания", 0.0, 0.0)
                .node("n6", "mqtt-broker", "MQTT", 0.0, 0.0)
                .node("n7", "telegram", "Telegram", 0.0, 0.0)
                .wire(("n5", "V5"), ("n1", "5V"))
                .wire(("n5", "GND"), ("n1", "GND"))
                .wire(("n2", "VCC"), ("n1", "5V"))
                .wire(("n2", "GND"), ("n1", "GND-3"))
                .wire(("n2", "DO"), ("n3", "IN"))
                .wire(("n3", "OUT"), ("n1", "GPIO33"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .wire(("n4", "SIG"), ("n1", "GPIO25"))
                .wire(("n4", "GND"), ("n1", "GND-2"))
                .wire(("n4", "VCC"), ("n5", "V5"))
                .link(LinkKind::Mqtt, "n1", "n6")
                .link(LinkKind::Mqtt, "n7", "n6")
                .rule(
                    "n1",
                    "Газ → тревога",
                    pin_t("GPIO33", Edge::Falling),
                    vec![set("GPIO25", true, 0), publish("home/gas", "alarm")],
                )
                .rule(
                    "n1",
                    "Чисто",
                    pin_t("GPIO33", Edge::Rising),
                    vec![set("GPIO25", false, 0), publish("home/gas", "ok")],
                )
                .scenario(
                    "n2",
                    "gas",
                    Scenario::Points {
                        points: vec![(0, 300.0), (8_000, 3000.0), (16_000, 300.0)],
                    },
                );
        }
        "traffic-light" => {
            b = B::new(
                "Светофор с кнопкой",
                "Arduino Uno: зелёный для машин; кнопка пешехода → жёлтый, красный на 7 секунд, снова зелёный",
            );
            b.node("n1", "arduino-uno", "Arduino Uno", 0.0, 0.0)
                .node("n2", "led", "Красный", 0.0, 0.0)
                .node("n3", "led", "Жёлтый", 0.0, 0.0)
                .prop("color", json!("yellow"))
                .node("n4", "led", "Зелёный", 0.0, 0.0)
                .prop("color", json!("green"))
                .node("n5", "button", "Кнопка пешехода", 0.0, 0.0)
                .wire(("n2", "SIG"), ("n1", "D10"))
                .wire(("n2", "GND"), ("n1", "GND"))
                .wire(("n3", "SIG"), ("n1", "D9"))
                .wire(("n3", "GND"), ("n1", "GND"))
                .wire(("n4", "SIG"), ("n1", "D8"))
                .wire(("n4", "GND"), ("n1", "GND"))
                .wire(("n5", "SIG"), ("n1", "D2"))
                .wire(("n5", "GND"), ("n1", "GND-2"))
                .rule(
                    "n1",
                    "Зелёный при старте",
                    Trigger::Start,
                    vec![set("D8", true, 0)],
                )
                .rule(
                    "n1",
                    "Пешеход",
                    pin_t("D2", Edge::Falling),
                    vec![
                        set("D8", false, 0),
                        set("D9", true, 0),
                        set("D9", false, 2000),
                        set("D10", true, 2000),
                        set("D10", false, 9000),
                        set("D9", true, 9000),
                        set("D9", false, 10_000),
                        set("D8", true, 10_000),
                    ],
                );
        }
        "night-light" => {
            b = B::new(
                "Ночник",
                "Потенциометр на ESP32 задаёт яркость светодиода через ШИМ",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "potentiometer", "Яркость", 0.0, 0.0)
                .node("n3", "led", "Светодиод", 0.0, 0.0)
                .prop("color", json!("yellow"))
                .wire(("n2", "VCC"), ("n1", "3V3"))
                .wire(("n2", "GND"), ("n1", "GND"))
                .wire(("n2", "SIG"), ("n1", "GPIO34"))
                .wire(("n3", "SIG"), ("n1", "GPIO25"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .rule(
                    "n1",
                    "Яркость",
                    Trigger::Every { ms: 100 },
                    vec![Action::Pwm {
                        pin: "GPIO25".into(),
                        duty: json!("{position}"),
                        after_ms: 0,
                    }],
                )
                .scenario(
                    "n2",
                    "position",
                    Scenario::Line {
                        from: 0.0,
                        to: 100.0,
                        ms: 10_000,
                    },
                );
        }
        "scale" => {
            b = B::new("Весы", "Тензодатчик через HX711 на ESP32, вес на OLED");
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "hx711", "Тензодатчик", 0.0, 0.0)
                .node("n3", "oled", "Экран", 0.0, 0.0)
                .wire(("n2", "VCC"), ("n1", "3V3"))
                .wire(("n2", "GND"), ("n1", "GND"))
                .wire(("n2", "DT"), ("n1", "GPIO16"))
                .wire(("n2", "SCK"), ("n1", "GPIO17"))
                .wire(("n3", "VCC"), ("n1", "3V3"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .wire(("n3", "SDA"), ("n1", "GPIO21"))
                .wire(("n3", "SCL"), ("n1", "GPIO22"))
                .rule(
                    "n1",
                    "Показать вес",
                    Trigger::Every { ms: 500 },
                    vec![value("n3", "{weight} g")],
                )
                .scenario(
                    "n2",
                    "weight",
                    Scenario::Steps {
                        from: 0.0,
                        to: 250.0,
                        ms: 3000,
                    },
                );
        }
        "robot" => {
            b = B::new(
                "Робот-тележка",
                "ESP32 ведёт два мотора через L298N и объезжает препятствия по дальномеру",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "l298n", "Драйвер L298N", 0.0, 0.0)
                .node("n3", "dc-motor", "Левый мотор", 0.0, 0.0)
                .node("n4", "dc-motor", "Правый мотор", 0.0, 0.0)
                .node("n5", "rcwl1601", "Дальномер", 0.0, 0.0)
                .node("n6", "battery", "Аккумулятор", 0.0, 0.0)
                .wire(("n6", "V5"), ("n1", "5V"))
                .wire(("n6", "GND"), ("n1", "GND"))
                .wire(("n2", "VS"), ("n6", "V5"))
                .wire(("n2", "GND"), ("n6", "GND"))
                .wire(("n2", "ENA"), ("n1", "GPIO25"))
                .wire(("n2", "IN1"), ("n1", "GPIO26"))
                .wire(("n2", "IN2"), ("n1", "GPIO27"))
                .wire(("n2", "IN3"), ("n1", "GPIO14"))
                .wire(("n2", "IN4"), ("n1", "GPIO13"))
                .wire(("n2", "ENB"), ("n1", "GPIO33"))
                .wire(("n2", "OUT1"), ("n3", "M1"))
                .wire(("n2", "OUT2"), ("n3", "M2"))
                .wire(("n2", "OUT3"), ("n4", "M1"))
                .wire(("n2", "OUT4"), ("n4", "M2"))
                .wire(("n5", "VCC"), ("n1", "3V3"))
                .wire(("n5", "GND"), ("n1", "GND-2"))
                .wire(("n5", "TRIG"), ("n1", "GPIO18"))
                .wire(("n5", "ECHO"), ("n1", "GPIO19"))
                .rule(
                    "n1",
                    "Вперёд",
                    Trigger::Start,
                    vec![
                        pwm("GPIO25", 70.0),
                        pwm("GPIO33", 70.0),
                        set("GPIO26", true, 0),
                        set("GPIO27", false, 0),
                        set("GPIO14", true, 0),
                        set("GPIO13", false, 0),
                    ],
                )
                .rule(
                    "n1",
                    "Препятствие → поворот",
                    sensor_t("n5", "distance", None, Some(20.0)),
                    vec![
                        set("GPIO26", false, 0),
                        set("GPIO27", true, 0),
                        set("GPIO26", true, 600),
                        set("GPIO27", false, 600),
                    ],
                )
                .scenario(
                    "n5",
                    "distance",
                    Scenario::Steps {
                        from: 100.0,
                        to: 15.0,
                        ms: 3000,
                    },
                );
        }
        "stepper" => {
            b = B::new(
                "Шаговый двигатель",
                "28BYJ-48 через ULN2003: две кнопки поворачивают на четверть оборота вперёд и назад",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "stepper", "Шаговый мотор", 0.0, 0.0)
                .node("n3", "button", "Вперёд", 0.0, 0.0)
                .node("n4", "button", "Назад", 0.0, 0.0)
                .prop("color", json!("red"))
                .node("n5", "psu-5v", "Блок питания", 0.0, 0.0)
                .wire(("n5", "V5"), ("n1", "5V"))
                .wire(("n5", "GND"), ("n1", "GND"))
                .wire(("n2", "IN1"), ("n1", "GPIO19"))
                .wire(("n2", "IN2"), ("n1", "GPIO18"))
                .wire(("n2", "IN3"), ("n1", "GPIO17"))
                .wire(("n2", "IN4"), ("n1", "GPIO16"))
                .wire(("n2", "VCC"), ("n5", "V5"))
                .wire(("n2", "GND"), ("n5", "GND"))
                .wire(("n3", "SIG"), ("n1", "GPIO32"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .wire(("n4", "SIG"), ("n1", "GPIO33"))
                .wire(("n4", "GND"), ("n1", "GND-2"))
                .rule(
                    "n1",
                    "Вперёд на 90°",
                    pin_t("GPIO32", Edge::Falling),
                    vec![step("n2", 512)],
                )
                .rule(
                    "n1",
                    "Назад на 90°",
                    pin_t("GPIO33", Edge::Falling),
                    vec![step("n2", -512)],
                );
        }
        "power-meter" => {
            b = B::new(
                "Учёт питания",
                "INA219 меряет ток и напряжение вентилятора; Raspberry Pi показывает их на OLED и шлёт в Home Assistant",
            );
            b.node("n1", "rpi5", "Raspberry Pi", 0.0, 0.0)
                .node("n2", "ina219", "INA219", 0.0, 0.0)
                .node("n3", "psu-5v", "Блок питания", 0.0, 0.0)
                .node("n4", "fan", "Вентилятор", 0.0, 0.0)
                .node("n5", "oled", "Экран", 0.0, 0.0)
                .node("n6", "mqtt-broker", "MQTT", 0.0, 0.0)
                .node("n7", "home-assistant", "Home Assistant", 0.0, 0.0)
                .wire(("n2", "VCC"), ("n1", "3V3-1"))
                .wire(("n2", "GND"), ("n3", "GND"))
                .wire(("n2", "SDA"), ("n1", "GPIO2"))
                .wire(("n2", "SCL"), ("n1", "GPIO3"))
                .wire(("n2", "VIN+"), ("n3", "V5"))
                .wire(("n2", "VIN-"), ("n4", "VCC"))
                .wire(("n4", "GND"), ("n3", "GND"))
                .wire(("n3", "GND"), ("n1", "GND-9"))
                .wire(("n5", "VCC"), ("n1", "3V3-17"))
                .wire(("n5", "GND"), ("n1", "GND-14"))
                .wire(("n5", "SDA"), ("n1", "GPIO2"))
                .wire(("n5", "SCL"), ("n1", "GPIO3"))
                .link(LinkKind::Mqtt, "n1", "n6")
                .link(LinkKind::Mqtt, "n7", "n6")
                .rule(
                    "n1",
                    "Замер",
                    Trigger::Every { ms: 2000 },
                    vec![
                        value("n5", "{current} mA\n{voltage} V"),
                        publish("home/power/current", "{current}"),
                        publish("home/power/voltage", "{voltage}"),
                    ],
                );
        }
        "air-quality" => {
            b = B::new(
                "Качество воздуха",
                "MQ-135 и DHT22 на ESP32: показания в Home Assistant, светодиод «проветрить» при плохом воздухе",
            );
            b.node("n1", "esp32-devkitc", "ESP32", 0.0, 0.0)
                .node("n2", "mq135", "MQ-135", 0.0, 0.0)
                .node("n3", "divider", "Делитель", 0.0, 0.0)
                .node("n4", "dht22", "Воздух", 0.0, 0.0)
                .node("n5", "led", "Проветрить", 0.0, 0.0)
                .prop("color", json!("yellow"))
                .node("n6", "psu-5v", "Блок питания", 0.0, 0.0)
                .node("n7", "mqtt-broker", "MQTT", 0.0, 0.0)
                .node("n8", "home-assistant", "Home Assistant", 0.0, 0.0)
                .wire(("n6", "V5"), ("n1", "5V"))
                .wire(("n6", "GND"), ("n1", "GND"))
                .wire(("n2", "VCC"), ("n1", "5V"))
                .wire(("n2", "GND"), ("n1", "GND-3"))
                .wire(("n2", "AO"), ("n3", "IN"))
                .wire(("n3", "OUT"), ("n1", "GPIO35"))
                .wire(("n3", "GND"), ("n1", "GND-2"))
                .wire(("n4", "VCC"), ("n1", "3V3"))
                .wire(("n4", "DATA"), ("n1", "GPIO4"))
                .wire(("n4", "GND"), ("n1", "GND-2"))
                .wire(("n5", "SIG"), ("n1", "GPIO32"))
                .wire(("n5", "GND"), ("n1", "GND-3"))
                .link(LinkKind::Mqtt, "n1", "n7")
                .link(LinkKind::Mqtt, "n8", "n7")
                .rule(
                    "n1",
                    "Отчёт",
                    Trigger::Every { ms: 10_000 },
                    vec![
                        publish("home/air/co2", "{air}"),
                        publish("home/air/temperature", "{temperature}"),
                        publish("home/air/humidity", "{humidity}"),
                    ],
                )
                .rule(
                    "n1",
                    "Душно → проветрить",
                    sensor_t("n2", "air", Some(1200.0), None),
                    vec![set("GPIO32", true, 0)],
                )
                .rule(
                    "n1",
                    "Свежо",
                    sensor_t("n2", "air", None, Some(1000.0)),
                    vec![set("GPIO32", false, 0)],
                )
                .scenario(
                    "n2",
                    "air",
                    Scenario::Day {
                        from: 500.0,
                        to: 2000.0,
                        ms: 60_000,
                    },
                );
        }
        "temp-logger" => {
            b = B::new(
                "Логгер температуры",
                "BME280 на Raspberry Pi раз в минуту отправляет температуру, влажность и давление в Home Assistant",
            );
            b.node("n1", "rpi5", "Raspberry Pi", 0.0, 0.0)
                .node("n2", "bme280", "BME280", 0.0, 0.0)
                .node("n3", "mqtt-broker", "MQTT", 0.0, 0.0)
                .node("n4", "home-assistant", "Home Assistant", 0.0, 0.0)
                .wire(("n2", "VCC"), ("n1", "3V3-1"))
                .wire(("n2", "GND"), ("n1", "GND-9"))
                .wire(("n2", "SDA"), ("n1", "GPIO2"))
                .wire(("n2", "SCL"), ("n1", "GPIO3"))
                .link(LinkKind::Mqtt, "n1", "n3")
                .link(LinkKind::Mqtt, "n4", "n3")
                .rule(
                    "n1",
                    "Раз в минуту",
                    Trigger::Every { ms: 60_000 },
                    vec![
                        publish("home/log/temperature", "{temperature}"),
                        publish("home/log/humidity", "{humidity}"),
                        publish("home/log/pressure", "{pressure}"),
                    ],
                )
                .scenario(
                    "n2",
                    "temperature",
                    Scenario::Day {
                        from: 14.0,
                        to: 26.0,
                        ms: 600_000,
                    },
                );
        }
        _ => return None,
    }
    if let Some(at) = layout(id) {
        b.place(at);
    }
    Some(b.s)
}

/// The arranged layout of the newer templates (what «Arrange» gives; a test holds them to it).
fn layout(id: &str) -> Option<&'static [(&'static str, f64, f64, u16)]> {
    LAYOUTS.iter().find(|(t, _)| *t == id).map(|(_, at)| *at)
}

/// Where a template's node stands: id, x, y, turn.
type Spot = (&'static str, f64, f64, u16);

#[rustfmt::skip]
const LAYOUTS: &[(&str, &[Spot])] = &[
    ("greenhouse", &[("n1", 1790.0, 0.0, 0), ("n2", 1280.0, 520.0, 270), ("n3", 1060.0, 60.0, 180), ("n4", 1150.0, 270.0, 180), ("n5", 1150.0, 700.0, 180), ("n6", 1150.0, 1000.0, 180), ("n7", 1770.0, 1250.0, 0), ("n8", 760.0, 290.0, 0), ("n9", 740.0, 650.0, 0), ("n10", 810.0, 1000.0, 0), ("n11", 0.0, 1060.0, 0), ("n12", 860.0, -200.0, 0), ("n13", -80.0, -200.0, 0)]),
    ("thermostat", &[("n1", 0.0, 0.0, 0), ("n2", 700.0, 560.0, 90), ("n3", 700.0, 270.0, 0), ("n4", 1130.0, 270.0, 0), ("n5", 1470.0, 230.0, 0), ("n6", 700.0, 10.0, 270)]),
    ("water-tank", &[("n1", 950.0, 0.0, 0), ("n2", 1370.0, -120.0, 90), ("n3", 1140.0, 450.0, 270), ("n4", 390.0, 80.0, 180), ("n5", 840.0, 450.0, 0), ("n6", 0.0, 100.0, 0)]),
    ("autolight", &[("n1", 1210.0, 0.0, 0), ("n2", 630.0, 0.0, 0), ("n3", 1220.0, -240.0, 0), ("n4", 0.0, 240.0, 180), ("n5", 1090.0, 450.0, 0)]),
    ("door", &[("n1", 370.0, 0.0, 0), ("n2", 80.0, 330.0, 90), ("n3", 0.0, 140.0, 180), ("n4", 150.0, -200.0, 0), ("n5", -80.0, -200.0, 0)]),
    ("rfid-lock", &[("n1", 0.0, 0.0, 0), ("n2", 750.0, 560.0, 90), ("n3", 750.0, 10.0, 0), ("n4", 1190.0, 10.0, 0), ("n5", 1520.0, 10.0, 0), ("n6", 750.0, 420.0, 90), ("n7", 750.0, 270.0, 90)]),
    ("gas", &[("n1", 490.0, 0.0, 0), ("n2", 0.0, 190.0, 0), ("n3", 670.0, 450.0, 270), ("n4", 890.0, 50.0, 0), ("n5", 380.0, 450.0, 0), ("n6", 210.0, -200.0, 0), ("n7", -80.0, -200.0, 0)]),
    ("traffic-light", &[("n1", 0.0, 0.0, 0), ("n2", 210.0, -260.0, 0), ("n3", 330.0, -260.0, 0), ("n4", 450.0, -260.0, 0), ("n5", 330.0, 460.0, 90)]),
    ("night-light", &[("n1", 370.0, 0.0, 0), ("n2", 0.0, 60.0, 270), ("n3", 430.0, -160.0, 0)]),
    ("scale", &[("n1", 100.0, 0.0, 0), ("n2", 530.0, 230.0, 0), ("n3", 530.0, -30.0, 270)]),
    ("robot", &[("n1", 1720.0, 0.0, 0), ("n2", 1120.0, 50.0, 270), ("n3", 560.0, 120.0, 0), ("n4", 0.0, 120.0, 0), ("n5", 2120.0, -60.0, 90), ("n6", 1570.0, 450.0, 0)]),
    ("stepper", &[("n1", 110.0, 0.0, 0), ("n2", 560.0, 350.0, 0), ("n3", 560.0, 40.0, 0), ("n4", 560.0, 200.0, 0), ("n5", 0.0, 660.0, 0)]),
    ("power-meter", &[("n1", 0.0, 0.0, 0), ("n2", 670.0, 10.0, 0), ("n3", 220.0, 670.0, 0), ("n4", 930.0, -50.0, 0), ("n5", 670.0, 300.0, 270), ("n6", 130.0, -260.0, 0), ("n7", -80.0, -260.0, 0)]),
    ("air-quality", &[("n1", 510.0, 0.0, 0), ("n2", 0.0, 190.0, 0), ("n3", 690.0, 450.0, 270), ("n4", 940.0, 50.0, 90), ("n5", 570.0, -160.0, 0), ("n6", 390.0, 450.0, 0), ("n7", 220.0, -370.0, 0), ("n8", -80.0, -370.0, 0)]),
    ("temp-logger", &[("n1", 0.0, 0.0, 0), ("n2", 610.0, 50.0, 90), ("n3", 130.0, -200.0, 0), ("n4", -80.0, -200.0, 0)]),
];
