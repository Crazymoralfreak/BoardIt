//! Telemetry history per board: compact samples in a JSON-lines file, last 24 h kept.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const KEEP_S: u64 = 24 * 3600;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// Unix time, seconds.
    pub t: u64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub temp: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub cpu: Option<f32>,
    /// Memory in use, percent.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub mem: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub freq: Option<u32>,
    /// Under-voltage right now.
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub uv: bool,
    /// Throttled or frequency-capped right now.
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub thr: bool,
}

pub fn file(data_dir: &Path, profile_id: &str) -> PathBuf {
    let safe: String = profile_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    data_dir.join("history").join(format!("{safe}.jsonl"))
}

pub fn now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Append one sample; about once an hour the file is cut to the last 24 h.
pub fn append(path: &Path, s: &Sample) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(s).unwrap_or_default())?;
    if s.t % 3600 < 10 || f.metadata().map(|m| m.len() > 8 << 20).unwrap_or(false) {
        drop(f);
        prune(path, s.t.saturating_sub(KEEP_S))?;
    }
    Ok(())
}

fn prune(path: &Path, since: u64) -> std::io::Result<()> {
    let keep = read(path, since);
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    for s in &keep {
        writeln!(f, "{}", serde_json::to_string(s).unwrap_or_default())?;
    }
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)
}

/// Samples newer than `since` (unix s), oldest first. Broken lines are skipped.
pub fn read(path: &Path, since: u64) -> Vec<Sample> {
    let Ok(f) = fs::File::open(path) else {
        return Vec::new();
    };
    BufReader::new(f)
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str::<Sample>(&l).ok())
        .filter(|s| s.t >= since)
        .collect()
}

/// At most `points` samples: averages of equal time buckets (flags OR-ed).
pub fn downsample(samples: &[Sample], points: usize) -> Vec<Sample> {
    if samples.len() <= points || points == 0 {
        return samples.to_vec();
    }
    let (first, last) = (samples[0].t, samples[samples.len() - 1].t);
    let step = ((last - first) / points as u64).max(1);
    let mut out: Vec<Sample> = Vec::new();
    let mut i = 0;
    while i < samples.len() {
        let start = samples[i].t;
        let mut j = i;
        while j < samples.len() && samples[j].t < start + step {
            j += 1;
        }
        let b = &samples[i..j];
        let avg = |f: fn(&Sample) -> Option<f32>| {
            let v: Vec<f32> = b.iter().filter_map(f).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32)
        };
        out.push(Sample {
            t: b[b.len() / 2].t,
            temp: avg(|s| s.temp),
            cpu: avg(|s| s.cpu),
            mem: avg(|s| s.mem),
            freq: b.iter().filter_map(|s| s.freq).min(),
            uv: b.iter().any(|s| s.uv),
            thr: b.iter().any(|s| s.thr),
        });
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_read_prune_and_downsample() {
        let dir = std::env::temp_dir().join(format!("boardit-hist-{}", std::process::id()));
        let p = file(&dir, "p/1");
        assert!(p.ends_with("p_1.jsonl"));
        for t in 0..100u64 {
            let s = Sample {
                t: 1_000_000 + t * 10,
                temp: Some(40.0 + t as f32 / 10.0),
                uv: t == 50,
                ..Default::default()
            };
            append(&p, &s).unwrap();
        }
        std::fs::OpenOptions::new()
            .append(true)
            .open(&p)
            .unwrap()
            .write_all(b"garbage\n")
            .unwrap();
        let all = read(&p, 0);
        assert_eq!(all.len(), 100);
        assert_eq!(read(&p, 1_000_500).len(), 50);
        let d = downsample(&all, 10);
        assert!(d.len() <= 11 && d.len() >= 9, "{}", d.len());
        assert!(d.iter().any(|s| s.uv));
        prune(&p, 1_000_900).unwrap();
        assert_eq!(read(&p, 0).len(), 10);
        let _ = std::fs::remove_dir_all(dir);
    }
}
