//! The MicroPython raw REPL: Ctrl-A enters it, code ends with Ctrl-D, the board answers
//! `OK`, the output, `\x04`, the error text, `\x04` and the `>` prompt. Globals stay
//! between calls, which file writes use to keep a file open across chunks.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ReplError {
    #[error("MicroPython не отвечает: на плате нет MicroPython или занята другая программа")]
    NoRepl,
    #[error("плата не ответила вовремя")]
    Timeout,
    #[error("ошибка порта: {0}")]
    Io(String),
    #[error("{0}")]
    Python(String),
}

impl From<std::io::Error> for ReplError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

pub struct Repl<P: Read + Write> {
    port: P,
    raw: bool,
    /// Bytes read past the last pattern: one read may carry `OK` and the output after it.
    pending: Vec<u8>,
}

impl<P: Read + Write> Repl<P> {
    pub fn new(port: P) -> Self {
        Self {
            port,
            raw: false,
            pending: Vec::new(),
        }
    }

    pub fn into_inner(self) -> P {
        self.port
    }

    /// Read up to and including `pat`; what follows it stays for the next read.
    fn read_until(&mut self, pat: &[u8], timeout: Duration) -> Result<Vec<u8>, ReplError> {
        let start = Instant::now();
        let mut buf = std::mem::take(&mut self.pending);
        let mut b = [0u8; 256];
        loop {
            if let Some(pos) = buf.windows(pat.len()).position(|w| w == pat) {
                self.pending = buf.split_off(pos + pat.len());
                return Ok(buf);
            }
            if start.elapsed() > timeout {
                self.pending = buf;
                return Err(ReplError::Timeout);
            }
            match self.port.read(&mut b) {
                Ok(0) => {}
                Ok(n) => buf.extend_from_slice(&b[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Stop whatever runs (Ctrl-C twice) and enter the raw REPL.
    pub fn enter(&mut self) -> Result<(), ReplError> {
        self.port.write_all(b"\r\x03\x03")?;
        std::thread::sleep(Duration::from_millis(100));
        // Whatever the program printed before is not ours.
        self.pending.clear();
        let mut b = [0u8; 256];
        for _ in 0..64 {
            if !matches!(self.port.read(&mut b), Ok(n) if n > 0) {
                break;
            }
        }
        self.port.write_all(b"\r\x01")?;
        self.read_until(b"raw REPL; CTRL-B to exit\r\n>", Duration::from_secs(3))
            .map_err(|_| ReplError::NoRepl)?;
        self.raw = true;
        Ok(())
    }

    /// Back to the friendly REPL (`>>>`).
    pub fn exit(&mut self) -> Result<(), ReplError> {
        if self.raw {
            self.port.write_all(b"\r\x02")?;
            self.raw = false;
        }
        Ok(())
    }

    /// Run `code`; a Python exception comes back as [`ReplError::Python`].
    pub fn exec(&mut self, code: &str, timeout: Duration) -> Result<Output, ReplError> {
        if !self.raw {
            self.enter()?;
        }
        for chunk in code.as_bytes().chunks(256) {
            self.port.write_all(chunk)?;
            std::thread::sleep(Duration::from_millis(5));
        }
        self.port.write_all(b"\x04")?;
        let ok = self.read_until(b"OK", Duration::from_secs(3))?;
        if !ok.ends_with(b"OK") {
            return Err(ReplError::NoRepl);
        }
        let out = self.read_until(b"\x04", timeout)?;
        let err = self.read_until(b"\x04", timeout)?;
        let _ = self.read_until(b">", Duration::from_secs(2));
        let o = Output {
            stdout: String::from_utf8_lossy(&out[..out.len() - 1]).into_owned(),
            stderr: String::from_utf8_lossy(&err[..err.len() - 1]).into_owned(),
        };
        if o.stderr.trim().is_empty() {
            Ok(o)
        } else {
            Err(ReplError::Python(o.stderr.trim().to_owned()))
        }
    }
}

/// A Python string literal for `s` (paths and text from the user).
pub fn py_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// Code that prints one `name|kind|size` line per entry of `path` (kind `d` or `f`).
pub fn list_code(path: &str) -> String {
    format!(
        "import os\nfor e in os.ilistdir({p}):\n print('%s|%s|%d' % (e[0], 'd' if e[1] & 0x4000 else 'f', e[3] if len(e) > 3 else 0))\n",
        p = py_str(path)
    )
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
}

pub fn parse_list(stdout: &str) -> Vec<Entry> {
    let mut v: Vec<Entry> = stdout
        .lines()
        .filter_map(|l| {
            let mut it = l.trim_end().rsplitn(3, '|');
            let size = it.next()?.parse().ok()?;
            let kind = it.next()?;
            let name = it.next()?.to_owned();
            Some(Entry {
                name,
                dir: kind == "d",
                size,
            })
        })
        .collect();
    v.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.cmp(&b.name)));
    v
}

/// Code that prints the file as base64 lines.
pub fn read_code(path: &str) -> String {
    format!(
        "import ubinascii\nwith open({p}, 'rb') as f:\n while True:\n  b = f.read(384)\n  if not b:\n   break\n  print(ubinascii.b2a_base64(b).decode().strip())\n",
        p = py_str(path)
    )
}

/// Run a file write as several calls: open, base64 chunks, close.
pub fn write_steps(path: &str, data: &[u8]) -> Vec<String> {
    let mut steps = vec![format!(
        "import ubinascii\n_bf = open({}, 'wb')\n",
        py_str(path)
    )];
    for chunk in data.chunks(512) {
        steps.push(format!(
            "_bf.write(ubinascii.a2b_base64('{}'))\n",
            base64(chunk)
        ));
    }
    steps.push("_bf.close()\ndel _bf\n".into());
    steps
}

pub fn remove_code(path: &str, dir: bool) -> String {
    format!(
        "import os\nos.{}({})\n",
        if dir { "rmdir" } else { "remove" },
        py_str(path)
    )
}

pub fn mkdir_code(path: &str) -> String {
    format!("import os\nos.mkdir({})\n", py_str(path))
}

/// What the board is: `sys.platform` and `os.uname().machine`, one per line.
pub const IDENTIFY: &str =
    "import sys, os\nprint(sys.platform)\nprint(os.uname().machine)\nprint(os.uname().release)\n";

/// Decode the lines [`read_code`] printed.
pub fn decode_read(stdout: &str) -> Vec<u8> {
    stdout.lines().flat_map(|l| unbase64(l.trim())).collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn unbase64(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match B64.iter().position(|&x| x == c) {
            Some(v) => v as u32,
            None => continue, // '=' and whitespace
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A fake board: answers what a MicroPython raw REPL sends.
    struct Fake {
        rx: VecDeque<u8>,
        sent: Vec<u8>,
        reply: Vec<u8>,
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(self.rx.len()).min(7);
            if n == 0 {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            for b in buf.iter_mut().take(n) {
                *b = self.rx.pop_front().unwrap();
            }
            Ok(n)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.sent.extend_from_slice(buf);
            if buf == b"\r\x01" {
                self.rx.extend(b"\r\nraw REPL; CTRL-B to exit\r\n>");
            }
            if buf == b"\x04" {
                self.rx.extend(self.reply.iter().copied());
            }
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn fake(reply: &[u8]) -> Repl<Fake> {
        Repl::new(Fake {
            rx: VecDeque::new(),
            sent: Vec::new(),
            reply: reply.to_vec(),
        })
    }

    #[test]
    fn runs_code() {
        let mut r = fake(b"OKhello\r\n\x04\x04>");
        let o = r.exec("print('hello')", Duration::from_secs(1)).unwrap();
        assert_eq!(o.stdout, "hello\r\n");
        let sent = r.into_inner().sent;
        assert!(sent.windows(14).any(|w| w == b"print('hello')"));
    }

    #[test]
    fn python_errors() {
        let mut r = fake(b"OK\x04Traceback...\r\nNameError: x\r\n\x04>");
        let e = r.exec("x", Duration::from_secs(1)).unwrap_err();
        assert!(matches!(e, ReplError::Python(t) if t.contains("NameError")));
    }

    #[test]
    fn no_micropython() {
        // Nothing answers Ctrl-A: a board without MicroPython.
        let mut silent = Repl::new(Silent);
        assert_eq!(silent.enter(), Err(ReplError::NoRepl));
    }

    struct Silent;
    impl Read for Silent {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::TimedOut.into())
        }
    }
    impl Write for Silent {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn quoting() {
        assert_eq!(py_str("a'b\\c\n"), r"'a\'b\\c\n'");
        assert_eq!(py_str("\x01"), r"'\x01'");
        assert_eq!(py_str("файл.py"), "'файл.py'");
    }

    #[test]
    fn listing() {
        let l = parse_list("main.py|f|120\r\nlib|d|0\r\nboot.py|f|42\r\nbroken line\r\n");
        assert_eq!(l.len(), 3);
        assert!(l[0].dir && l[0].name == "lib");
        assert_eq!(l[1].name, "boot.py");
        let odd = parse_list("a|b.py|f|9\r\n");
        assert_eq!(odd[0].name, "a|b.py");
    }

    #[test]
    fn base64_round_trip() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"hello world\x00\xff"] {
            assert_eq!(unbase64(&base64(data)), data);
        }
        assert_eq!(base64(b"hello"), "aGVsbG8=");
        let steps = write_steps("/x.py", &[0u8; 1100]);
        assert_eq!(steps.len(), 2 + 3);
        assert_eq!(decode_read("aGVs\r\nbG8=\r\n"), b"hello");
    }
}
