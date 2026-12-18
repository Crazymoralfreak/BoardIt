//! Arduino OTA, the protocol of `espota.py`: an invitation over UDP (port 3232 on ESP32,
//! 8266 on ESP8266) with the size and MD5 of the image, an optional MD5 challenge for the
//! password, then the device connects back over TCP and takes the image in chunks,
//! answering each, and `OK` at the end.

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};
use std::time::{Duration, Instant};

use md5::{Digest, Md5};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum OtaError {
    #[error("устройство не ответило на приглашение OTA")]
    NoAnswer,
    #[error("устройство отказало: {0}")]
    Refused(String),
    #[error("нужен пароль OTA")]
    PasswordNeeded,
    #[error("пароль OTA не подошёл")]
    WrongPassword,
    #[error("устройство не подключилось для передачи прошивки")]
    NoConnect,
    #[error("передача прервалась: {0}")]
    Transfer(String),
}

pub fn md5_hex(data: &[u8]) -> String {
    Md5::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The invitation: `0 <local port> <size> <md5>\n` (0 = flash, 100 would be the filesystem).
pub fn invitation(local_port: u16, size: usize, md5: &str) -> String {
    format!("0 {local_port} {size} {md5}\n")
}

/// The answer to `AUTH <nonce>`: `200 <cnonce> <response>\n`.
pub fn auth_reply(
    filename: &str,
    size: usize,
    md5: &str,
    remote: &str,
    nonce: &str,
    password: &str,
) -> String {
    let cnonce = md5_hex(format!("{filename}{size}{md5}{remote}").as_bytes());
    let passmd5 = md5_hex(password.as_bytes());
    let response = md5_hex(format!("{passmd5}:{nonce}:{cnonce}").as_bytes());
    format!("200 {cnonce} {response}\n")
}

/// Send `data` to the device; `progress(done, total)` after each chunk.
pub fn upload(
    ip: IpAddr,
    port: u16,
    password: Option<&str>,
    data: &[u8],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), OtaError> {
    let local_ip = if ip.is_ipv4() { "0.0.0.0" } else { "::" };
    let listener =
        TcpListener::bind((local_ip, 0)).map_err(|e| OtaError::Transfer(e.to_string()))?;
    let local_port = listener
        .local_addr()
        .map_err(|e| OtaError::Transfer(e.to_string()))?
        .port();
    let udp = UdpSocket::bind((local_ip, 0)).map_err(|e| OtaError::Transfer(e.to_string()))?;
    udp.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let target = SocketAddr::new(ip, port);
    let md5 = md5_hex(data);
    udp.send_to(invitation(local_port, data.len(), &md5).as_bytes(), target)
        .map_err(|e| OtaError::Transfer(e.to_string()))?;
    let mut buf = [0u8; 128];
    let n = udp.recv(&mut buf).map_err(|_| OtaError::NoAnswer)?;
    let answer = String::from_utf8_lossy(&buf[..n]).trim().to_owned();
    if let Some(nonce) = answer.strip_prefix("AUTH ") {
        let Some(pw) = password else {
            return Err(OtaError::PasswordNeeded);
        };
        let reply = auth_reply(
            "firmware.bin",
            data.len(),
            &md5,
            &ip.to_string(),
            nonce.trim(),
            pw,
        );
        udp.send_to(reply.as_bytes(), target)
            .map_err(|e| OtaError::Transfer(e.to_string()))?;
        let n = udp.recv(&mut buf).map_err(|_| OtaError::NoAnswer)?;
        if String::from_utf8_lossy(&buf[..n]).trim() != "OK" {
            return Err(OtaError::WrongPassword);
        }
    } else if answer != "OK" {
        return Err(OtaError::Refused(answer));
    }

    listener.set_nonblocking(true).ok();
    let start = Instant::now();
    let mut stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(_) if start.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return Err(OtaError::NoConnect),
        }
    };
    stream.set_nonblocking(false).ok();
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    // Everything the device sends: a byte count after each chunk, then "OK" once the image is
    // checked and written. Over TCP these replies can arrive glued together (the last count
    // and "OK" in one read), so nothing read here is thrown away.
    let mut received = Vec::new();
    let mut sent = 0;
    for chunk in data.chunks(1460) {
        stream
            .write_all(chunk)
            .map_err(|e| OtaError::Transfer(e.to_string()))?;
        sent += chunk.len();
        if let Ok(n) = stream.read(&mut buf) {
            received.extend_from_slice(&buf[..n]);
        }
        progress(sent, data.len());
    }
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    while !contains_ok(&received) {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => received.extend_from_slice(&buf[..n]),
            Err(e) => return Err(OtaError::Transfer(e.to_string())),
        }
    }
    if contains_ok(&received) {
        Ok(())
    } else {
        Err(OtaError::Transfer(
            String::from_utf8_lossy(&received).trim().to_owned(),
        ))
    }
}

fn contains_ok(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|w| w == b"OK")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_ok_in_glued_replies() {
        assert!(contains_ok(b"14602920OK"));
        assert!(!contains_ok(b"1460"));
        assert!(!contains_ok(b""));
    }

    #[test]
    fn messages() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(invitation(40000, 1024, "abc"), "0 40000 1024 abc\n");
        let r = auth_reply("firmware.bin", 10, "m", "192.168.1.60", "n", "pw");
        let parts: Vec<&str> = r.trim().split(' ').collect();
        assert_eq!(parts[0], "200");
        assert_eq!(parts[1], md5_hex(b"firmware.bin10m192.168.1.60"));
        let expect = md5_hex(format!("{}:n:{}", md5_hex(b"pw"), parts[1]).as_bytes());
        assert_eq!(parts[2], expect);
    }

    /// A device that accepts the invitation, connects back and takes the image.
    #[test]
    fn uploads_to_a_fake_device() {
        let dev = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = dev.local_addr().unwrap().port();
        let image = vec![7u8; 5000];
        let device = std::thread::spawn(move || {
            let mut b = [0u8; 128];
            let (n, from) = dev.recv_from(&mut b).unwrap();
            let inv = String::from_utf8_lossy(&b[..n]).to_string();
            let back: u16 = inv.split(' ').nth(1).unwrap().parse().unwrap();
            let size: usize = inv.split(' ').nth(2).unwrap().parse().unwrap();
            dev.send_to(b"OK", from).unwrap();
            let mut s = std::net::TcpStream::connect(("127.0.0.1", back)).unwrap();
            let mut got = 0;
            let mut buf = [0u8; 2048];
            while got < size {
                let n = s.read(&mut buf).unwrap();
                got += n;
                // The last count and "OK" go out in one write, as they can on a real network.
                let reply = if got >= size {
                    format!("{got}OK")
                } else {
                    got.to_string()
                };
                s.write_all(reply.as_bytes()).unwrap();
            }
            got
        });
        let mut last = 0;
        upload(
            "127.0.0.1".parse().unwrap(),
            port,
            None,
            &image,
            &mut |d, _| last = d,
        )
        .unwrap();
        assert_eq!(last, 5000);
        assert_eq!(device.join().unwrap(), 5000);
    }
}
