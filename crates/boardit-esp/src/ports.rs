//! Serial ports of this computer and which of them are ESP boards.

use std::io::Read;

use serde::Serialize;

/// The USB side of a port: an ESP's own USB or the USB-serial chip of its board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Adapter {
    /// The chip's built-in USB Serial/JTAG (ESP32-S3, -C3, -C6, -H2): certainly an ESP.
    EspressifUsb,
    /// Silicon Labs CP210x, common on ESP32 DevKitC boards.
    Cp210x,
    /// WCH CH340 / CH9102 / CH343.
    Ch34x,
    /// FTDI FT232 and friends.
    Ftdi,
    /// Raspberry Pi Debug Probe or Pico: not an ESP.
    RaspberryPi,
    Other,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EspPort {
    pub name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub product: Option<String>,
    /// The USB serial number: the MAC on an ESP's own USB, often missing or a placeholder.
    pub serial: Option<String>,
    pub adapter: Adapter,
    /// An ESP for sure (its own USB) rather than a USB-serial chip that may carry anything.
    pub certain: bool,
}

pub fn classify(vid: u16, pid: u16) -> Adapter {
    match (vid, pid) {
        (0x303a, _) => Adapter::EspressifUsb,
        (0x10c4, 0xea60 | 0xea70 | 0xea71) => Adapter::Cp210x,
        (0x1a86, 0x7523 | 0x55d4 | 0x55d3 | 0x7522) => Adapter::Ch34x,
        (0x0403, 0x6001 | 0x6010 | 0x6011 | 0x6014 | 0x6015) => Adapter::Ftdi,
        (0x2e8a, _) => Adapter::RaspberryPi,
        _ => Adapter::Other,
    }
}

/// Ports that may be an ESP board: its own USB or a USB-serial chip ESP boards use.
pub fn list() -> Vec<EspPort> {
    let mut out: Vec<EspPort> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) => {
                let adapter = classify(u.vid, u.pid);
                matches!(
                    adapter,
                    Adapter::EspressifUsb | Adapter::Cp210x | Adapter::Ch34x | Adapter::Ftdi
                )
                .then(|| EspPort {
                    name: p.port_name,
                    vid: Some(u.vid),
                    pid: Some(u.pid),
                    product: u.product.or(u.manufacturer),
                    serial: u.serial_number,
                    certain: adapter == Adapter::EspressifUsb,
                    adapter,
                })
            }
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| b.certain.cmp(&a.certain).then(a.name.cmp(&b.name)));
    out
}

/// Open a port without pulsing DTR, and release RTS: on boards with the usual auto-reset
/// circuit this keeps the running program alive (some adapters still reset on open).
pub fn open_quiet(name: &str, baud: u32) -> serialport::Result<Box<dyn serialport::SerialPort>> {
    let mut p = serialport::new(name, baud)
        .dtr_on_open(false)
        .timeout(std::time::Duration::from_millis(30))
        .open()?;
    let _ = p.write_request_to_send(false);
    let _ = p.write_data_terminal_ready(false);
    Ok(p)
}

/// Restart the program: EN (reset) is wired to RTS on ESP dev boards.
pub fn reset(port: &mut dyn serialport::SerialPort) -> serialport::Result<()> {
    port.write_data_terminal_ready(false)?;
    port.write_request_to_send(true)?;
    std::thread::sleep(std::time::Duration::from_millis(120));
    port.write_request_to_send(false)
}

/// What the board prints during `wait` (the serial monitor in one go).
pub fn read_for(name: &str, baud: u32, wait: std::time::Duration) -> serialport::Result<String> {
    let mut p = open_quiet(name, baud)?;
    let end = std::time::Instant::now() + wait;
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    while std::time::Instant::now() < end && out.len() < 256 * 1024 {
        match p.read(&mut buf) {
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// USB details espflash needs to pick a reset sequence for the port.
pub fn usb_info(name: &str) -> serialport::UsbPortInfo {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .find(|p| p.port_name == name)
        .and_then(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) => Some(u),
            _ => None,
        })
        .unwrap_or(serialport::UsbPortInfo {
            vid: 0,
            pid: 0,
            serial_number: None,
            manufacturer: None,
            product: None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapters() {
        assert_eq!(classify(0x303a, 0x1001), Adapter::EspressifUsb);
        assert_eq!(classify(0x10c4, 0xea60), Adapter::Cp210x);
        assert_eq!(classify(0x1a86, 0x7523), Adapter::Ch34x);
        assert_eq!(classify(0x1a86, 0x55d4), Adapter::Ch34x);
        assert_eq!(classify(0x0403, 0x6001), Adapter::Ftdi);
        assert_eq!(classify(0x2e8a, 0x000c), Adapter::RaspberryPi);
        assert_eq!(classify(0x1234, 0x5678), Adapter::Other);
    }
}
