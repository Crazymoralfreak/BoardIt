//! "Same Wi-Fi, but I can't see my board" wizard (FR 3.2): gather facts about the path
//! to a board, turn them into step-by-step checks and one precise diagnosis, and export
//! a redacted report for support.

pub mod diagnose;
pub mod gather;

pub use diagnose::{Check, CheckStatus, Diagnosis, DiagnosisKind, Facts, Report, diagnose};
pub use gather::{GatherOptions, gather};

/// Gather and interpret in one go.
pub async fn run(input: &str, opts: GatherOptions) -> Report {
    let facts = gather(input, opts).await;
    let (checks, diagnosis) = diagnose(&facts);
    Report {
        facts,
        checks,
        diagnosis,
    }
}

/// Plain-text report for the clipboard (FR 3.2.8). Secrets are redacted always;
/// with `hide_addresses`, IP and MAC addresses are masked too (NFR 5.2.4).
pub fn render_text(r: &Report, hide_addresses: bool) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "BoardIt — диагностика подключения к «{}»",
        r.facts.target
    );
    let _ = writeln!(s);
    for c in &r.checks {
        let mark = match c.status {
            CheckStatus::Ok => "✓",
            CheckStatus::Warn => "!",
            CheckStatus::Fail => "✗",
            CheckStatus::Skip => "–",
        };
        let _ = writeln!(s, "{mark} {}: {}", c.title, c.detail);
    }
    let _ = writeln!(s);
    let _ = writeln!(s, "Диагноз: {}", r.diagnosis.title);
    let _ = writeln!(s, "{}", r.diagnosis.explanation);
    for (i, sol) in r.diagnosis.solutions.iter().enumerate() {
        let _ = writeln!(s, "  {}. {sol}", i + 1);
    }
    let _ = writeln!(s, "\nBoardIt {}", env!("CARGO_PKG_VERSION"));
    let text = boardit_core::logging::redact(&s).into_owned();
    if hide_addresses {
        mask_addresses(&text)
    } else {
        text
    }
}

fn mask_addresses(text: &str) -> String {
    use std::sync::LazyLock;
    static IPV4: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\b(\d{1,3})\.(\d{1,3})\.\d{1,3}\.\d{1,3}\b").expect("regex")
    });
    static MAC: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b([0-9a-f]{2}[:-][0-9a-f]{2}[:-][0-9a-f]{2})[:-][0-9a-f]{2}[:-][0-9a-f]{2}[:-][0-9a-f]{2}\b")
            .expect("regex")
    });
    // Keep the network part and the vendor prefix: enough for support, not identifying.
    let t = IPV4.replace_all(text, "$1.$2.x.x");
    MAC.replace_all(&t, "$1:xx:xx:xx").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_ips_and_macs() {
        let t = mask_addresses("✓ 192.168.1.42 MAC 2c:cf:67:aa:bb:c2");
        assert_eq!(t, "✓ 192.168.x.x MAC 2c:cf:67:xx:xx:xx");
    }
}
