//! Board telemetry over plain SSH (Tier 0): one shell script, one round trip, parsed here.
//! Parsing is pure so it is tested on output captured from real boards (`tests/fixtures`).

use std::collections::HashMap;

use serde::Serialize;

/// POSIX sh script printing `@section` markers followed by raw values.
pub const SCRIPT: &str = include_str!("script.sh");

/// Decoded `vcgencmd get_throttled` (FR 4.4.3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Throttled {
    pub raw: u32,
    pub under_voltage_now: bool,
    pub freq_capped_now: bool,
    pub throttled_now: bool,
    pub soft_temp_limit_now: bool,
    pub under_voltage_occurred: bool,
    pub freq_capped_occurred: bool,
    pub throttled_occurred: bool,
    pub soft_temp_limit_occurred: bool,
}

impl Throttled {
    pub fn from_bits(raw: u32) -> Self {
        let bit = |n: u32| raw & (1 << n) != 0;
        Self {
            raw,
            under_voltage_now: bit(0),
            freq_capped_now: bit(1),
            throttled_now: bit(2),
            soft_temp_limit_now: bit(3),
            under_voltage_occurred: bit(16),
            freq_capped_occurred: bit(17),
            throttled_occurred: bit(18),
            soft_temp_limit_occurred: bit(19),
        }
    }

    /// Something worth a warning on the card (power supply or cooling).
    pub fn has_problem(&self) -> bool {
        self.raw != 0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Telemetry {
    pub model: Option<String>,
    pub os: Option<String>,
    pub kernel: Option<String>,
    pub arch: Option<String>,
    pub hostname: Option<String>,
    pub uptime_s: Option<f64>,
    pub temp_c: Option<f32>,
    pub throttled: Option<Throttled>,
    pub cpu_freq_mhz: Option<u32>,
    pub cpu_count: Option<u32>,
    /// Busy share over the 0.5 s sample, 0–100.
    pub cpu_usage_pct: Option<f32>,
    pub load: Option<[f32; 3]>,
    pub mem_total_kb: Option<u64>,
    pub mem_available_kb: Option<u64>,
    pub swap_total_kb: Option<u64>,
    pub swap_free_kb: Option<u64>,
    pub disk_total_kb: Option<u64>,
    pub disk_used_kb: Option<u64>,
    pub wifi_signal_dbm: Option<i32>,
    pub wifi_link_quality: Option<u32>,
    pub wifi_connection: Option<String>,
    pub ip_addresses: Vec<String>,
    pub fan_rpm: Option<u32>,
}

fn sections(output: &str) -> HashMap<&str, Vec<&str>> {
    let mut map: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut current = None;
    for line in output.lines() {
        if let Some(name) = line.strip_prefix('@') {
            current = Some(name.trim());
            map.entry(name.trim()).or_default();
        } else if let Some(name) = current {
            let l = line.trim();
            if !l.is_empty() {
                map.entry(name).or_default().push(l);
            }
        }
    }
    map
}

/// `cpu  user nice system idle iowait irq softirq steal ...` → (busy, total)
fn cpu_times(line: &str) -> Option<(u64, u64)> {
    let v: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|x| x.parse().ok())
        .collect();
    if v.len() < 4 {
        return None;
    }
    let total: u64 = v.iter().take(8).sum();
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    Some((total - idle, total))
}

fn kb_field(lines: &[&str], key: &str) -> Option<u64> {
    lines
        .iter()
        .find_map(|l| l.strip_prefix(key))
        .and_then(|rest| rest.trim_start_matches(':').split_whitespace().next())
        .and_then(|n| n.parse().ok())
}

pub fn parse(output: &str) -> Telemetry {
    let s = sections(output);
    let first = |k: &str| s.get(k).and_then(|v| v.first()).map(|x| x.to_string());
    let mut t = Telemetry {
        model: first("model"),
        os: first("os"),
        kernel: first("kernel"),
        arch: first("arch"),
        hostname: first("hostname"),
        uptime_s: first("uptime").and_then(|v| v.parse().ok()),
        temp_c: first("temp")
            .and_then(|v| v.parse::<f32>().ok())
            .map(|m| m / 1000.0),
        throttled: first("throttled")
            .and_then(|v| v.split('=').nth(1).map(str::to_owned))
            .and_then(|hex| u32::from_str_radix(hex.trim_start_matches("0x"), 16).ok())
            .map(Throttled::from_bits),
        cpu_freq_mhz: first("freq")
            .and_then(|v| v.parse::<u32>().ok())
            .map(|khz| khz / 1000),
        cpu_count: first("ncpu").and_then(|v| v.parse().ok()),
        wifi_connection: first("ssid"),
        fan_rpm: first("fan").and_then(|v| v.parse().ok()),
        ..Default::default()
    };
    if let Some(l) = first("load") {
        let v: Vec<f32> = l
            .split_whitespace()
            .take(3)
            .filter_map(|x| x.parse().ok())
            .collect();
        if let [a, b, c] = v[..] {
            t.load = Some([a, b, c]);
        }
    }
    if let (Some((b1, t1)), Some((b2, t2))) = (
        first("stat1").as_deref().and_then(cpu_times),
        first("stat2").as_deref().and_then(cpu_times),
    ) && t2 > t1
    {
        t.cpu_usage_pct = Some(((b2 - b1) as f32 / (t2 - t1) as f32 * 100.0).clamp(0.0, 100.0));
    }
    if let Some(mem) = s.get("mem") {
        t.mem_total_kb = kb_field(mem, "MemTotal");
        t.mem_available_kb = kb_field(mem, "MemAvailable");
        t.swap_total_kb = kb_field(mem, "SwapTotal");
        t.swap_free_kb = kb_field(mem, "SwapFree");
    }
    if let Some(d) = first("disk") {
        let v: Vec<&str> = d.split_whitespace().collect();
        if v.len() >= 4 {
            t.disk_total_kb = v[1].parse().ok();
            t.disk_used_kb = v[2].parse().ok();
        }
    }
    if let Some(w) = first("wifi") {
        // ` wlan0: 0000   64.  -46.  -256 ...`: link quality, signal level (dBm).
        let v: Vec<&str> = w.split_whitespace().collect();
        if v.len() >= 4 {
            t.wifi_link_quality = v[2].trim_end_matches('.').parse().ok();
            t.wifi_signal_dbm = v[3].trim_end_matches('.').parse().ok();
        }
    }
    if let Some(ips) = first("ip") {
        t.ip_addresses = ips.split_whitespace().map(str::to_owned).collect();
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_pi5_output() {
        let t = parse(include_str!("../tests/fixtures/pi5-trixie.txt"));
        assert_eq!(t.model.as_deref(), Some("Raspberry Pi 5 Model B Rev 1.1"));
        assert_eq!(t.os.as_deref(), Some("Debian GNU/Linux 13 (trixie)"));
        assert_eq!(t.arch.as_deref(), Some("aarch64"));
        assert_eq!(t.hostname.as_deref(), Some("raspberrypi"));
        assert!(t.uptime_s.unwrap() > 0.0);
        let temp = t.temp_c.unwrap();
        assert!((20.0..90.0).contains(&temp), "{temp}");
        assert_eq!(t.throttled, Some(Throttled::from_bits(0)));
        assert_eq!(t.cpu_count, Some(4));
        assert!(t.cpu_freq_mhz.unwrap() >= 600);
        let cpu = t.cpu_usage_pct.unwrap();
        assert!((0.0..=100.0).contains(&cpu));
        assert_eq!(t.mem_total_kb, Some(8252352));
        assert!(t.mem_available_kb.unwrap() < t.mem_total_kb.unwrap());
        assert!(t.disk_used_kb.unwrap() < t.disk_total_kb.unwrap());
        assert!(t.wifi_signal_dbm.unwrap() < 0);
        assert_eq!(t.wifi_connection.as_deref(), Some("HomeNet"));
        assert_eq!(t.ip_addresses[0], "192.168.1.50");
        assert!(t.fan_rpm.is_some());
    }

    #[test]
    fn decodes_throttle_flags() {
        // 0x50005: under-voltage now + throttled now, and both occurred since boot.
        let t = Throttled::from_bits(0x50005);
        assert!(t.under_voltage_now && t.throttled_now && !t.freq_capped_now);
        assert!(t.under_voltage_occurred && t.throttled_occurred);
        assert!(t.has_problem());
        assert!(!Throttled::from_bits(0).has_problem());
    }

    #[test]
    fn missing_sections_are_none() {
        let t = parse("@model\n@temp\n@end\n");
        assert_eq!(t.model, None);
        assert_eq!(t.temp_c, None);
        assert!(t.ip_addresses.is_empty());
    }

    #[test]
    fn cpu_usage_from_two_samples() {
        let out =
            "@stat1\ncpu  100 0 100 800 0 0 0 0 0 0\n@stat2\ncpu  150 0 150 900 0 0 0 0 0 0\n";
        assert_eq!(parse(out).cpu_usage_pct, Some(50.0));
    }
}
