//! Crashes in an ESP's serial log: the panic reason and the backtrace addresses, so the
//! monitor can mark them and (with the program's ELF and addr2line) name the functions.

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crash {
    /// "Guru Meditation Error: Core  1 panic'ed (LoadProhibited)…" or the abort line.
    pub reason: String,
    /// Program counters, innermost first.
    pub addresses: Vec<u32>,
}

/// Every crash in `log` (a monitor buffer).
pub fn find(log: &str) -> Vec<Crash> {
    let mut out = Vec::new();
    let mut reason: Option<String> = None;
    for line in log.lines() {
        let l = line.trim();
        if l.starts_with("Guru Meditation Error")
            || l.starts_with("abort() was called")
            || l.contains("panic'ed")
            || l.starts_with("***ERROR*** A stack overflow")
        {
            reason = Some(l.to_owned());
        }
        if let Some(rest) = l.strip_prefix("Backtrace:") {
            let addresses = rest
                .split_whitespace()
                .filter_map(|pair| {
                    let pc = pair.split(':').next()?;
                    u32::from_str_radix(pc.trim_start_matches("0x"), 16).ok()
                })
                .filter(|&a| a != 0)
                .collect();
            out.push(Crash {
                reason: reason.take().unwrap_or_else(|| "Backtrace".into()),
                addresses,
            });
        }
    }
    out
}

/// Command line that names the functions with the toolchain's addr2line.
pub fn addr2line_args(elf: &str, addresses: &[u32]) -> Vec<String> {
    let mut v = vec!["-pfiaC".to_owned(), "-e".to_owned(), elf.to_owned()];
    v.extend(addresses.iter().map(|a| format!("0x{a:08x}")));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_backtraces() {
        let log = "I (300) app: hi\r\n\
Guru Meditation Error: Core  1 panic'ed (LoadProhibited). Exception was unhandled.\r\n\
Core  1 register dump:\r\n\
PC      : 0x400d1d2e  PS      : 0x00060630\r\n\
\r\n\
Backtrace: 0x400d1d2b:0x3ffb1f80 0x400d3d4a:0x3ffb1fa0 0x4008d8d6:0x3ffb1fc0\r\n\
\r\nRebooting...\r\n";
        let c = find(log);
        assert_eq!(c.len(), 1);
        assert!(c[0].reason.contains("LoadProhibited"));
        assert_eq!(c[0].addresses, vec![0x400d1d2b, 0x400d3d4a, 0x4008d8d6]);
        let args = addr2line_args("fw.elf", &c[0].addresses);
        assert_eq!(args[3], "0x400d1d2b");
        assert!(find("nothing here\n").is_empty());
    }
}
