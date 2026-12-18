//! Names of chips commonly found at I2C addresses (several chips share one
//! address, so the answer is a list of candidates).

pub fn candidates(addr: u8) -> &'static [&'static str] {
    match addr {
        0x0d => &["QMC5883L compass"],
        0x10 => &["VEML7700 light"],
        0x18 | 0x19 => &["LIS3DH accelerometer", "MCP9808 temperature"],
        0x1e => &["HMC5883L compass"],
        0x23 => &[
            "BH1750 light",
            "MCP23017/MCP23008 GPIO expander",
            "PCF8574 (LCD backpack)",
        ],
        0x20..=0x27 => &["MCP23017/MCP23008 GPIO expander", "PCF8574 (LCD backpack)"],
        0x29 => &["VL53L0X distance", "TSL2591 light"],
        0x38 => &["AHT10/AHT20 humidity", "PCF8574A"],
        0x39 => &["TSL2561 light", "APDS-9960 gesture"],
        0x3c | 0x3d => &["SSD1306/SH1106 OLED display"],
        0x40 => &[
            "INA219 current",
            "PCA9685 PWM/servo driver",
            "HTU21D/Si7021 humidity",
        ],
        0x41..=0x45 => &["INA219/INA226 current", "SHT3x humidity (0x44/0x45)"],
        0x48..=0x4b => &["ADS1115/ADS1015 ADC", "TMP102 temperature", "PCF8591 ADC"],
        0x50..=0x57 => &["AT24C EEPROM"],
        0x5a => &["MLX90614 IR thermometer", "MPR121 touch"],
        0x5c => &["AM2320/AM2315 humidity", "BH1750 light (alt)"],
        0x60 => &["MCP4725 DAC", "Si5351 clock"],
        0x62 => &["SCD40/SCD41 CO₂"],
        0x68 => &["DS3231/DS1307 RTC", "MPU-6050 IMU"],
        0x69 => &["MPU-6050 IMU (alt)"],
        0x6a | 0x6b => &["LSM6DS IMU"],
        0x70 => &["TCA9548A I2C multiplexer", "HT16K33 LED matrix"],
        0x76 | 0x77 => &[
            "BME280/BMP280 pressure",
            "BME680 air quality",
            "MS5611 pressure",
        ],
        _ => &[],
    }
}

/// Parses the grid printed by `i2cdetect -y <bus>`.
pub fn parse_i2cdetect(text: &str) -> Vec<u8> {
    let mut found = Vec::new();
    for line in text.lines() {
        let Some((row, cells)) = line.split_once(':') else {
            continue;
        };
        let Ok(base) = u8::from_str_radix(row.trim(), 16) else {
            continue;
        };
        for (i, cell) in cells.split_whitespace().enumerate() {
            if cell == "--" || cell.is_empty() {
                continue;
            }
            if cell == "UU" {
                found.push(base + i as u8);
                continue;
            }
            if let Ok(addr) = u8::from_str_radix(cell, 16) {
                found.push(addr);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_known_chips() {
        assert!(candidates(0x76).iter().any(|c| c.contains("BME280")));
        assert!(candidates(0x3c)[0].contains("OLED"));
        assert!(candidates(0x7f).is_empty());
    }

    #[test]
    fn parses_grid() {
        let text = "     0  1  2  3  4  5  6  7  8  9  a  b  c  d  e  f
00:                         -- -- -- -- -- -- -- --
10: -- -- -- -- -- -- -- -- -- -- -- -- -- -- -- --
30: -- -- -- -- -- -- -- -- -- -- -- -- 3c -- -- --
60: -- -- -- -- -- -- -- -- UU -- -- -- -- -- -- --
70: -- -- -- -- -- -- 76 --
";
        assert_eq!(parse_i2cdetect(text), vec![0x3c, 0x68, 0x76]);
    }
}
