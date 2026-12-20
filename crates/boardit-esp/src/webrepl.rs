//! MicroPython WebREPL over the network: put a file and restart the program, the way
//! `webrepl_cli.py` from the MicroPython project does it.
//!
//! The server takes a very plain WebSocket: a fixed handshake, unmasked frames, a password
//! line after the `Password: ` prompt. A file goes as an 82-byte request
//! (`<2sBBQLH64s`: "WA", op 1, 0, 0, size, name length, name) in two binary frames, an
//! answer "WB" + u16 0, the data in 1024-byte binary frames, and a final "WB" + u16 0.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const PORT: u16 = 8266;
const TEXT: u8 = 0x81;
const BIN: u8 = 0x82;
const PUT_FILE: u8 = 1;
const NAME_MAX: usize = 64;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WebReplError {
    #[error("не удалось подключиться к WebREPL: {0}")]
    Connect(String),
    #[error("WebREPL не принял пароль")]
    WrongPassword,
    #[error("имя файла длиннее 64 байт: {0}")]
    LongName(String),
    #[error("ESP отказал в записи файла (код {0})")]
    Refused(u16),
    #[error("связь с WebREPL прервалась: {0}")]
    Io(String),
}

fn io(e: std::io::Error) -> WebReplError {
    WebReplError::Io(e.to_string())
}

pub struct WebRepl {
    s: TcpStream,
}

impl WebRepl {
    /// Connects and logs in.
    pub fn connect(host: &str, port: u16, password: &str) -> Result<Self, WebReplError> {
        let addr: SocketAddr = (host, port)
            .to_socket_addrs()
            .map_err(|e| WebReplError::Connect(format!("{host}: {e}")))?
            .next()
            .ok_or_else(|| WebReplError::Connect(host.to_owned()))?;
        let s = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
            .map_err(|e| WebReplError::Connect(format!("{host}:{port}: {e}")))?;
        s.set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(io)?;
        let mut w = WebRepl { s };
        w.handshake()?;
        w.login(password)?;
        Ok(w)
    }

    fn handshake(&mut self) -> Result<(), WebReplError> {
        self.s
            .write_all(
                b"GET / HTTP/1.1\r\nHost: echo.websocket.org\r\nConnection: Upgrade\r\n\
                  Upgrade: websocket\r\nSec-WebSocket-Key: foo\r\n\r\n",
            )
            .map_err(io)?;
        // Headers up to the empty line.
        let mut tail = [0u8; 4];
        loop {
            let mut b = [0u8; 1];
            self.s.read_exact(&mut b).map_err(io)?;
            tail = [tail[1], tail[2], tail[3], b[0]];
            if &tail == b"\r\n\r\n" {
                return Ok(());
            }
        }
    }

    fn login(&mut self, password: &str) -> Result<(), WebReplError> {
        let mut seen = Vec::new();
        loop {
            let chunk = self.read_frame(true)?;
            seen.extend_from_slice(&chunk);
            if seen.windows(2).any(|w| w == b": ") {
                break;
            }
            if seen.len() > 4096 {
                return Err(WebReplError::Io("no password prompt".into()));
            }
        }
        let mut line = password.as_bytes().to_vec();
        line.push(b'\r');
        self.write_frame(BIN, &line)?;
        // The answer: "\r\nWebREPL connected\r\n>>> " or "\r\nAccess denied\r\n".
        let mut answer = Vec::new();
        while !answer.windows(9).any(|w| w == b"connected") {
            if answer.windows(6).any(|w| w == b"denied") {
                return Err(WebReplError::WrongPassword);
            }
            match self.read_frame(true) {
                Ok(c) => answer.extend_from_slice(&c),
                Err(_) if answer.is_empty() => return Err(WebReplError::WrongPassword),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn write_frame(&mut self, kind: u8, data: &[u8]) -> Result<(), WebReplError> {
        let mut head = vec![kind];
        if data.len() < 126 {
            head.push(data.len() as u8);
        } else {
            head.push(126);
            head.extend_from_slice(&(data.len() as u16).to_be_bytes());
        }
        self.s.write_all(&head).map_err(io)?;
        self.s.write_all(data).map_err(io)
    }

    /// The payload of the next binary (or, with `text_ok`, text) frame.
    fn read_frame(&mut self, text_ok: bool) -> Result<Vec<u8>, WebReplError> {
        loop {
            let mut h = [0u8; 2];
            self.s.read_exact(&mut h).map_err(io)?;
            let mut len = (h[1] & 0x7f) as usize;
            if len == 126 {
                let mut l = [0u8; 2];
                self.s.read_exact(&mut l).map_err(io)?;
                len = u16::from_be_bytes(l) as usize;
            } else if len == 127 {
                return Err(WebReplError::Io("frame too long".into()));
            }
            let mut d = vec![0u8; len];
            self.s.read_exact(&mut d).map_err(io)?;
            if h[0] == BIN || (text_ok && h[0] == TEXT) {
                return Ok(d);
            }
        }
    }

    /// `n` bytes of binary frames.
    fn read_bin(&mut self, n: usize) -> Result<Vec<u8>, WebReplError> {
        let mut out = Vec::new();
        while out.len() < n {
            out.extend(self.read_frame(false)?);
        }
        Ok(out)
    }

    fn answer(&mut self) -> Result<(), WebReplError> {
        let r = self.read_bin(4)?;
        if &r[..2] != b"WB" {
            return Err(WebReplError::Io("unexpected answer".into()));
        }
        match u16::from_le_bytes([r[2], r[3]]) {
            0 => Ok(()),
            c => Err(WebReplError::Refused(c)),
        }
    }

    /// Keys for the REPL: Ctrl-C stops the running program, Ctrl-D restarts it from main.py.
    pub fn keys(&mut self, keys: &str) -> Result<(), WebReplError> {
        self.write_frame(TEXT, keys.as_bytes())
    }

    pub fn put_file(&mut self, path: &str, data: &[u8]) -> Result<(), WebReplError> {
        let req = request(path, data.len())?;
        self.write_frame(BIN, &req[..10])?;
        self.write_frame(BIN, &req[10..])?;
        self.answer()?;
        for chunk in data.chunks(1024) {
            self.write_frame(BIN, chunk)?;
        }
        self.answer()
    }
}

/// The 82-byte put request.
fn request(path: &str, size: usize) -> Result<Vec<u8>, WebReplError> {
    let name = path.as_bytes();
    if name.len() > NAME_MAX {
        return Err(WebReplError::LongName(path.to_owned()));
    }
    let mut r = Vec::with_capacity(82);
    r.extend_from_slice(b"WA");
    r.push(PUT_FILE);
    r.push(0);
    r.extend_from_slice(&0u64.to_le_bytes());
    r.extend_from_slice(&(size as u32).to_le_bytes());
    r.extend_from_slice(&(name.len() as u16).to_le_bytes());
    r.extend_from_slice(name);
    r.resize(82, 0);
    Ok(r)
}

/// Stops the program, writes `path` and starts it again.
pub fn deploy(
    host: &str,
    port: u16,
    password: &str,
    path: &str,
    data: &[u8],
) -> Result<(), WebReplError> {
    let mut w = WebRepl::connect(host, port, password)?;
    w.keys("\x03\x03")?;
    std::thread::sleep(Duration::from_millis(300));
    w.put_file(path, data)?;
    // The soft reset drops the connection; that is the expected end.
    let _ = w.keys("\x04");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn request_layout() {
        let r = request("main.py", 300).unwrap();
        assert_eq!(r.len(), 82);
        assert_eq!(&r[..4], b"WA\x01\x00");
        assert_eq!(&r[12..16], &300u32.to_le_bytes());
        assert_eq!(&r[16..18], &7u16.to_le_bytes());
        assert_eq!(&r[18..25], b"main.py");
        assert!(r[25..].iter().all(|&b| b == 0));
        assert!(request(&"x".repeat(65), 1).is_err());
    }

    /// A fake WebREPL server: checks what the client sends and answers like MicroPython.
    #[test]
    fn puts_a_file_like_webrepl_cli() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = Vec::new();
            let mut b = [0u8; 1];
            while !buf.ends_with(b"\r\n\r\n") {
                s.read_exact(&mut b).unwrap();
                buf.push(b[0]);
            }
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
                .unwrap();
            let frame = |s: &mut TcpStream, k: u8, d: &[u8]| {
                s.write_all(&[k, d.len() as u8]).unwrap();
                s.write_all(d).unwrap();
            };
            let read = |s: &mut TcpStream| {
                let mut h = [0u8; 2];
                s.read_exact(&mut h).unwrap();
                let mut len = h[1] as usize;
                if len == 126 {
                    let mut x = [0u8; 2];
                    s.read_exact(&mut x).unwrap();
                    len = u16::from_be_bytes(x) as usize;
                }
                let mut d = vec![0u8; len];
                s.read_exact(&mut d).unwrap();
                (h[0], d)
            };
            frame(&mut s, TEXT, b"Password: ");
            assert_eq!(read(&mut s), (BIN, b"secret\r".to_vec()));
            frame(&mut s, TEXT, b"\r\nWebREPL connected\r\n>>> ");
            assert_eq!(read(&mut s), (TEXT, b"\x03\x03".to_vec()));
            let (_, a) = read(&mut s);
            let (_, b) = read(&mut s);
            assert_eq!(a.len(), 10);
            assert_eq!(b.len(), 72);
            frame(&mut s, BIN, b"WB\x00\x00");
            let mut got = Vec::new();
            while got.len() < 1500 {
                got.extend(read(&mut s).1);
            }
            frame(&mut s, BIN, b"WB\x00\x00");
            assert_eq!(read(&mut s), (TEXT, b"\x04".to_vec()));
            got
        });
        let data = vec![b'x'; 1500];
        deploy("127.0.0.1", port, "secret", "main.py", &data).unwrap();
        assert_eq!(server.join().unwrap(), data);
    }
}
