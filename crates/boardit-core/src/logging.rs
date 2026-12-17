//! Logging: `tracing` to stderr and to a daily-rotated file, both passed through a
//! redaction filter so passwords, Wi-Fi PSKs and private keys never reach a log (NFR 5.2.3).
//!
//! Redaction is a safety net, not a licence to log secrets: code must still avoid it.

use std::borrow::Cow;
use std::io::{self, Write};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{EnvFilter, fmt};

const REDACTED: &str = "[REDACTED]";

static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----")
        .expect("valid regex")
});

/// `password=..`, `psk: ..`, `"passphrase":".."`, `token = ..` and similar.
static KEY_VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?P<key>"?\b(?:password|passwd|passphrase|psk|secret|token|api[_-]?key|private[_-]?key)"?\s*[:=]\s*)(?P<value>"[^"]*"|'[^']*'|[^\s,;}]+)"#,
    )
    .expect("valid regex")
});

/// Replace secrets in `input` with `[REDACTED]`. Returns the input unchanged when nothing matched.
pub fn redact(input: &str) -> Cow<'_, str> {
    let step1 = PRIVATE_KEY.replace_all(input, REDACTED);
    match KEY_VALUE.replace_all(&step1, format!("${{key}}{REDACTED}").as_str()) {
        Cow::Borrowed(_) => step1,
        Cow::Owned(s) => Cow::Owned(s),
    }
}

/// Wraps any `MakeWriter` so every formatted event is redacted before it is written.
#[derive(Clone)]
pub struct RedactingMakeWriter<M>(pub M);

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for RedactingMakeWriter<M> {
    type Writer = RedactingWriter<M::Writer>;
    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter(self.0.make_writer())
    }
}

pub struct RedactingWriter<W>(W);

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        self.0.write_all(redact(&text).as_bytes())?;
        // Report the whole input as consumed: the redacted output may differ in length.
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Keep it alive for the life of the program: dropping it flushes and stops file logging.
pub struct LogGuard {
    _file: Option<WorkerGuard>,
}

/// Install the global subscriber. Level comes from `RUST_LOG` (e.g. `boardit=trace`),
/// else `default_level` (e.g. `info`). With `log_dir`, also writes `<log_dir>/<file_prefix>.YYYY-MM-DD.log`
/// and keeps the last 7 files. Call once, at startup.
pub fn init(file_prefix: &str, log_dir: Option<&Path>, default_level: &str) -> LogGuard {
    let filter =
        || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level));

    let stderr_layer = fmt::layer()
        .with_writer(RedactingMakeWriter(io::stderr))
        .with_filter(filter());

    let (file_layer, file_guard) = match log_dir.and_then(|dir| open_rolling(dir, file_prefix)) {
        Some(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            let layer = fmt::layer()
                .with_ansi(false)
                .with_writer(RedactingMakeWriter(writer))
                .with_filter(filter());
            (Some(layer), Some(guard))
        }
        None => (None, None),
    };

    // `try_init` so tests and embedders that already set a subscriber don't panic.
    let _ = tracing_subscriber::registry()
        .with(stderr_layer)
        .with(file_layer)
        .try_init();

    LogGuard { _file: file_guard }
}

fn open_rolling(dir: &Path, prefix: &str) -> Option<RollingFileAppender> {
    // The appender prunes old files on start and complains if the directory is missing.
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!(
            "file logging disabled: cannot create {}: {e}",
            dir.display()
        );
        return None;
    }
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(prefix)
        .filename_suffix("log")
        .max_log_files(7)
        .build(dir)
        .map_err(|e| eprintln!("file logging disabled: {e}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_key_value_forms() {
        let cases = [
            (
                "connect password=hunter2 host=pi",
                "connect password=[REDACTED] host=pi",
            ),
            ("psk: \"my wifi pass\"", "psk: [REDACTED]"),
            (
                r#"{"passphrase":"x y","ssid":"Home"}"#,
                r#"{"passphrase":[REDACTED],"ssid":"Home"}"#,
            ),
            ("API_KEY = abc123;", "API_KEY = [REDACTED];"),
            ("token='t0k'", "token=[REDACTED]"),
        ];
        for (input, expected) in cases {
            assert_eq!(redact(input), expected, "input: {input}");
        }
    }

    #[test]
    fn redacts_private_key_blocks() {
        let input = "key:\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaA\n-----END OPENSSH PRIVATE KEY-----\nok";
        assert_eq!(redact(input), "key:\n[REDACTED]\nok");
    }

    #[test]
    fn leaves_normal_text_borrowed() {
        let input = "found pi-field-01 at 192.168.1.42 via mdns";
        assert!(matches!(redact(input), Cow::Borrowed(_)));
    }

    #[test]
    fn writer_redacts_before_writing() {
        let mut out = Vec::new();
        {
            let mut w = RedactingWriter(&mut out);
            w.write_all(b"login password=secret\n").unwrap();
        }
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "login password=[REDACTED]\n"
        );
    }
}
