//! Messages of the board helper. Requests go out as one JSON object per line
//! with an `id`; replies come back with the same `id` and `"t":"reply"`.
//! Events (`hello`, `levels`, `expired`, `watchdog`, `uart`) have no `id`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pull {
    Up,
    Down,
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Ping,
    State,
    Probe {
        pin: u8,
    },
    Output {
        pin: u8,
        value: Option<u8>,
        timeout: u32,
    },
    Write {
        pin: u8,
        value: u8,
    },
    Pwm {
        pin: u8,
        freq: f64,
        duty: f64,
    },
    Input {
        pin: u8,
        pull: Option<Pull>,
    },
    Release {
        pin: u8,
    },
    ReleaseAll,
    Extend {
        pin: u8,
        timeout: u32,
    },
    Capture {
        pins: Vec<u8>,
        ms: u32,
    },
    I2cScan {
        bus: u8,
    },
    Buses,
    UartOpen {
        dev: String,
        baud: u32,
    },
    UartClose,
}

impl Request {
    /// The request can drive a line: allowed only after the user unlocked control.
    pub fn drives(&self) -> bool {
        matches!(
            self,
            Request::Output { .. } | Request::Write { .. } | Request::Pwm { .. }
        )
    }

    /// The request changes a line in any way (an input with a pull included).
    pub fn changes(&self) -> bool {
        self.drives() || matches!(self, Request::Input { .. } | Request::Probe { .. })
    }

    pub fn pin(&self) -> Option<u8> {
        match self {
            Request::Probe { pin }
            | Request::Output { pin, .. }
            | Request::Write { pin, .. }
            | Request::Pwm { pin, .. }
            | Request::Input { pin, .. }
            | Request::Release { pin }
            | Request::Extend { pin, .. } => Some(*pin),
            _ => None,
        }
    }
}

/// One line for the helper's stdin.
pub fn encode(id: u64, request: &Request) -> String {
    let mut value = serde_json::to_value(request).unwrap_or_default();
    if let Some(map) = value.as_object_mut() {
        map.insert("id".into(), id.into());
    }
    let mut line = value.to_string();
    line.push('\n');
    line
}

/// State of one header line as the helper reports it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinState {
    pub pin: u8,
    /// pinctrl function: `no`, `ip`, `op`, `a0`…`a8`.
    pub func: String,
    #[serde(default)]
    pub desc: String,
    /// `pu`, `pd` or `pn`.
    pub pull: String,
    pub level: Option<u8>,
    /// What BoardIt does with the line: `in`, `out`, `pwm` or nothing.
    pub mode: Option<String>,
    pub deadline: Option<f64>,
    pub duty: Option<f64>,
    pub freq: Option<f64>,
    /// Why the line cannot be used (`eeprom`, `used:<who>`, `func:<name>`).
    pub locked: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BoardState {
    pub chip: String,
    pub lgpio: bool,
    pub pins: Vec<PinState>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_with_id() {
        let line = encode(
            7,
            &Request::Output {
                pin: 17,
                value: Some(1),
                timeout: 60,
            },
        );
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["op"], "output");
        assert_eq!(v["id"], 7);
        assert_eq!(v["pin"], 17);
        assert!(line.ends_with('\n'));
        let v: serde_json::Value =
            serde_json::from_str(encode(1, &Request::ReleaseAll).trim()).unwrap();
        assert_eq!(v["op"], "release_all");
    }

    #[test]
    fn classifies_requests() {
        assert!(Request::Write { pin: 4, value: 1 }.drives());
        assert!(!Request::State.drives());
        assert!(
            Request::Input {
                pin: 4,
                pull: Some(Pull::Up)
            }
            .changes()
        );
        assert_eq!(
            Request::Pwm {
                pin: 18,
                freq: 50.0,
                duty: 7.5
            }
            .pin(),
            Some(18)
        );
    }

    #[test]
    fn parses_state_from_the_helper() {
        let text = r#"{"chip":"pinctrl-rp1","lgpio":true,"pins":[{"pin":0,"func":"ip","desc":"input","pull":"pu","level":1,"mode":null,"deadline":null,"duty":null,"freq":null,"locked":"eeprom"}]}"#;
        let s: BoardState = serde_json::from_str(text).unwrap();
        assert_eq!(s.pins[0].locked.as_deref(), Some("eeprom"));
    }
}
