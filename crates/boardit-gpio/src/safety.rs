//! Electrical limits of the header and why a line may be locked.

/// GPIO lines are 3.3 V; 5 V on one of them destroys the chip.
pub const LOGIC_VOLTS: f64 = 3.3;
/// Keep a single line under this current.
pub const MAX_PIN_MA: f64 = 16.0;
/// Keep all lines together under this current.
pub const MAX_TOTAL_MA: f64 = 50.0;
/// Default life of an output before it goes back to input, seconds.
pub const DEFAULT_OUTPUT_TIMEOUT: u32 = 300;
pub const MAX_OUTPUT_TIMEOUT: u32 = 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locked {
    /// Lines 0/1 read the HAT EEPROM at boot.
    Eeprom,
    /// The kernel or another program holds the line.
    Used,
    /// The line is switched to another function (I2C, SPI, UART, PWM…).
    Function,
}

/// Parses the helper's `locked` field: `eeprom`, `used:<who>`, `func:<name>`.
pub fn parse_locked(text: &str) -> (Locked, &str) {
    if let Some(who) = text.strip_prefix("used:") {
        (Locked::Used, who)
    } else if let Some(name) = text.strip_prefix("func:") {
        (Locked::Function, name)
    } else {
        (Locked::Eeprom, "")
    }
}

/// English explanation (for agents over MCP; the interface has its own texts).
pub fn explain_locked(text: &str) -> String {
    match parse_locked(text) {
        (Locked::Eeprom, _) => "reserved for the HAT EEPROM (ID_SD/ID_SC)".into(),
        (Locked::Used, who) => format!("used by {who}"),
        (Locked::Function, name) => format!("switched to another function ({name})"),
    }
}

/// English meaning of a helper error code.
pub fn explain_error(code: &str) -> String {
    match code {
        "driven" => "refused: something outside drives this line (it ignores both pulls); \
                     making it an output could short-circuit it"
            .into(),
        "not_output" => "the line is not an output".into(),
        "no_lgpio" => {
            "the lgpio Python module is missing on the board (sudo apt install python3-lgpio)"
                .into()
        }
        "no_bus" => "this I2C bus is not enabled".into(),
        "bad_pin" => "not a header GPIO line (0–27)".into(),
        "locked_ui" => "GPIO control is locked; unlock it in BoardIt first".into(),
        c if c.starts_with("locked:") => {
            format!(
                "the line is locked: {}",
                explain_locked(&c["locked:".len()..])
            )
        }
        c => c.to_string(),
    }
}

/// Clamps a requested output life to the allowed range.
pub fn clamp_timeout(seconds: u32) -> u32 {
    seconds.clamp(1, MAX_OUTPUT_TIMEOUT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_reasons() {
        assert_eq!(parse_locked("eeprom").0, Locked::Eeprom);
        assert_eq!(parse_locked("used:w1-gpio"), (Locked::Used, "w1-gpio"));
        assert_eq!(parse_locked("func:SDA1"), (Locked::Function, "SDA1"));
        assert!(explain_error("locked:used:kernel").contains("used by kernel"));
        assert!(explain_error("driven").contains("short-circuit"));
        assert_eq!(clamp_timeout(0), 1);
        assert_eq!(clamp_timeout(99_999), MAX_OUTPUT_TIMEOUT);
    }
}
