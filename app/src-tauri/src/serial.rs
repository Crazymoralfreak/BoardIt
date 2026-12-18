//! UART console on this computer: a USB-serial adapter or the Raspberry Pi Debug Probe
//! wired to the board's serial pins. Works when the board has no network at all.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::Channel;

use crate::error::{UiError, UiResult};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortInfo {
    pub name: String,
    /// USB adapter details when known: "FTDI FT232R", "Debug Probe (CMSIS-DAP)"…
    pub description: Option<String>,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SerialEvent {
    Data { data: String },
    Closed { error: Option<String> },
}

struct Open {
    writer: Mutex<Box<dyn serialport::SerialPort>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Default)]
pub struct Ports {
    map: Mutex<HashMap<u64, Arc<Open>>>,
    next: AtomicU64,
}

pub fn list() -> Vec<PortInfo> {
    let mut out: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) => PortInfo {
                name: p.port_name,
                description: match (u.manufacturer, u.product) {
                    (Some(m), Some(pr)) => Some(format!("{m} {pr}")),
                    (m, pr) => m.or(pr),
                },
                vid: Some(u.vid),
                pid: Some(u.pid),
            },
            _ => PortInfo {
                name: p.port_name,
                description: None,
                vid: None,
                pid: None,
            },
        })
        .collect();
    out.sort_by(|a, b| {
        b.vid
            .is_some()
            .cmp(&a.vid.is_some())
            .then(a.name.cmp(&b.name))
    });
    out
}

pub fn open(ports: &Ports, name: &str, baud: u32, on: Channel<SerialEvent>) -> UiResult<u64> {
    let port = serialport::new(name, baud)
        .timeout(Duration::from_millis(100))
        .open()
        .map_err(|e| UiError::new("serial", format!("{name}: {e}")))?;
    let mut reader = port.try_clone().map_err(|e| UiError::new("serial", e))?;
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let id = ports.next.fetch_add(1, Ordering::Relaxed) + 1;
    ports.map.lock().expect("ports").insert(
        id,
        Arc::new(Open {
            writer: Mutex::new(port),
            stop: stop.clone(),
        }),
    );
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut carry: Vec<u8> = Vec::new();
        loop {
            if stop.load(Ordering::Relaxed) {
                let _ = on.send(SerialEvent::Closed { error: None });
                return;
            }
            match reader.read(&mut buf) {
                Ok(0) => {}
                Ok(n) => {
                    carry.extend_from_slice(&buf[..n]);
                    // Send whole UTF-8 characters; boot logs are mostly ASCII anyway.
                    let cut = match std::str::from_utf8(&carry) {
                        Ok(_) => carry.len(),
                        Err(e) if e.error_len().is_none() => e.valid_up_to(),
                        Err(_) => carry.len(),
                    };
                    let data = String::from_utf8_lossy(&carry[..cut]).into_owned();
                    carry.drain(..cut);
                    if on.send(SerialEvent::Data { data }).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    let _ = on.send(SerialEvent::Closed {
                        error: Some(e.to_string()),
                    });
                    return;
                }
            }
        }
    });
    Ok(id)
}

pub fn write(ports: &Ports, id: u64, data: &str) -> UiResult<()> {
    let p = ports
        .map
        .lock()
        .expect("ports")
        .get(&id)
        .cloned()
        .ok_or_else(|| UiError::new("closed", "порт закрыт"))?;
    let mut w = p.writer.lock().expect("port");
    w.write_all(data.as_bytes())
        .map_err(|e| UiError::new("serial", e))?;
    Ok(())
}

pub fn close(ports: &Ports, id: u64) {
    if let Some(p) = ports.map.lock().expect("ports").remove(&id) {
        p.stop.store(true, Ordering::Relaxed);
    }
}
