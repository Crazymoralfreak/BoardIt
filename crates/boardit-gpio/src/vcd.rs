//! Value Change Dump of a logic capture, readable by PulseView and GTKWave.

use std::collections::BTreeMap;
use std::fmt::Write;

/// `initial`: level of each captured line at the start; `events`: (time in ns
/// from the board's monotonic clock, line, level), sorted by time.
pub fn export(initial: &BTreeMap<u8, u8>, events: &[(u64, u8, u8)], start_ns: u64) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "$version BoardIt $end");
    let _ = writeln!(out, "$timescale 1ns $end");
    let _ = writeln!(out, "$scope module header $end");
    let ids: BTreeMap<u8, String> = initial.keys().map(|&p| (p, ident(p))).collect();
    for (pin, id) in &ids {
        let _ = writeln!(out, "$var wire 1 {id} GPIO{pin} $end");
    }
    let _ = writeln!(out, "$upscope $end");
    let _ = writeln!(out, "$enddefinitions $end");
    let _ = writeln!(out, "#0");
    let _ = writeln!(out, "$dumpvars");
    for (pin, level) in initial {
        let _ = writeln!(out, "{}{}", level.min(&1), ids[pin]);
    }
    let _ = writeln!(out, "$end");
    let mut last = None;
    for &(t, pin, level) in events {
        let Some(id) = ids.get(&pin) else { continue };
        let rel = t.saturating_sub(start_ns);
        if last != Some(rel) {
            let _ = writeln!(out, "#{rel}");
            last = Some(rel);
        }
        let _ = writeln!(out, "{}{id}", level.min(1));
    }
    out
}

/// Short printable identifier for a line (`!`, `"`, …).
fn ident(pin: u8) -> String {
    ((b'!' + pin) as char).to_string()
}

/// Frequency (Hz) and duty (%) of a periodic signal from its edges, if it has
/// at least two full periods.
pub fn measure(events: &[(u64, u8)]) -> Option<(f64, f64)> {
    let rises: Vec<u64> = events.iter().filter(|e| e.1 == 1).map(|e| e.0).collect();
    if rises.len() < 3 {
        return None;
    }
    let period = (rises[rises.len() - 1] - rises[0]) as f64 / (rises.len() - 1) as f64;
    if period <= 0.0 {
        return None;
    }
    let mut high = 0u64;
    let mut count = 0u64;
    for w in events.windows(2) {
        if w[0].1 == 1 && w[1].1 == 0 {
            high += w[1].0 - w[0].0;
            count += 1;
        }
    }
    let duty = if count > 0 {
        (high as f64 / count as f64) / period * 100.0
    } else {
        0.0
    };
    Some((1e9 / period, duty))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_valid_dump() {
        let initial = BTreeMap::from([(17u8, 0u8), (27, 1)]);
        let events = [(1_000u64, 17u8, 1u8), (1_000, 27, 0), (2_500, 17, 0)];
        let vcd = export(&initial, &events, 500);
        assert!(vcd.contains("$var wire 1 2 GPIO17 $end"));
        assert!(vcd.contains("#500\n12\n0<"));
        assert!(vcd.contains("#2000\n02"));
        assert!(vcd.contains("$dumpvars\n02\n1<\n$end"));
    }

    #[test]
    fn measures_a_square_wave() {
        // 1 kHz, 25 % duty: high 250 µs, period 1 ms.
        let mut ev = Vec::new();
        for i in 0..5u64 {
            ev.push((i * 1_000_000, 1u8));
            ev.push((i * 1_000_000 + 250_000, 0u8));
        }
        let (f, d) = measure(&ev).unwrap();
        assert!((f - 1000.0).abs() < 0.01, "{f}");
        assert!((d - 25.0).abs() < 0.01, "{d}");
        assert!(measure(&ev[..3]).is_none());
    }
}
