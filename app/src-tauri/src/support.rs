//! Support bundle: what to attach to an issue. The user sees every file before it is
//! saved; secrets, addresses and names are cut out ([`boardit_core::support::Scrubber`]).

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use boardit_core::profiles::ProfileStore;
use boardit_core::support::Scrubber;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::error::{UiError, UiResult};

const LOG_TAIL: u64 = 256 * 1024;

#[derive(Clone, Serialize, Deserialize)]
pub struct BundleFile {
    pub name: String,
    pub text: String,
}

fn tail(path: &Path, max: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len > max {
        let _ = f.seek(SeekFrom::Start(len - max));
    }
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let s = String::from_utf8_lossy(&buf).into_owned();
    // Start at a whole line.
    if len > max {
        s.split_once('\n').map(|x| x.1.to_owned()).unwrap_or(s)
    } else {
        s
    }
}

fn fmt_telemetry(t: &boardit_telemetry::Telemetry) -> String {
    let mut out = String::new();
    let mut line = |k: &str, v: Option<String>| {
        if let Some(v) = v {
            out.push_str(&format!("{k}: {v}\n"));
        }
    };
    line("model", t.model.clone());
    line("os", t.os.clone());
    line("kernel", t.kernel.clone());
    line("arch", t.arch.clone());
    line("uptime_h", t.uptime_s.map(|s| format!("{:.1}", s / 3600.0)));
    line("temp_c", t.temp_c.map(|x| format!("{x:.1}")));
    line(
        "throttled",
        t.throttled.as_ref().map(|x| format!("{:#x}", x.raw)),
    );
    line("cpu_mhz", t.cpu_freq_mhz.map(|x| x.to_string()));
    line("cpu_pct", t.cpu_usage_pct.map(|x| format!("{x:.0}")));
    line(
        "mem",
        t.mem_total_kb
            .zip(t.mem_available_kb)
            .map(|(a, b)| format!("{} / {} MB free", b / 1024, a / 1024)),
    );
    line(
        "disk",
        t.disk_total_kb
            .zip(t.disk_used_kb)
            .map(|(a, b)| format!("{} / {} GB used", b / 1048576, a / 1048576)),
    );
    line("wifi_dbm", t.wifi_signal_dbm.map(|x| x.to_string()));
    line("fan_rpm", t.fan_rpm.map(|x| x.to_string()));
    out
}

/// Collect the bundle's files, already cleaned.
pub async fn preview(app: &AppHandle) -> Vec<BundleFile> {
    let state = app.state::<AppState>();
    let data_dir = state.data_dir.clone();
    let settings = state.shell.get();
    let store = ProfileStore::load(&data_dir).ok();
    let profiles = store
        .as_ref()
        .map(|s| s.profiles.clone())
        .unwrap_or_default();

    let mut names: Vec<(String, &'static str)> = Vec::new();
    for p in &profiles {
        names.push((p.name.clone(), "board"));
        names.push((p.host.clone(), "host"));
        names.push((p.host.trim_end_matches(".local").to_owned(), "host"));
        names.push((p.user.clone(), "user"));
        if let Some(a) = &p.ssh_alias {
            names.push((a.clone(), "host"));
        }
    }
    for var in ["USERNAME", "USER", "COMPUTERNAME", "HOSTNAME"] {
        if let Ok(v) = std::env::var(var) {
            names.push((v, if var.contains("USER") { "user" } else { "pc" }));
        }
    }
    let m = &settings.integrations.mqtt;
    names.push((m.host.clone(), "host"));
    names.push((m.user.clone(), "user"));
    names.push((settings.integrations.telegram.chat_id.clone(), "chat"));

    // Connected boards: their state and a diagnostics run, side by side.
    let conns = state.conns.list().await;
    let mut boards = String::new();
    let mut diags = String::new();
    for (id, title, profile_id) in &conns {
        names.push((title.clone(), "board"));
        let Ok(conn) = state.conns.get(*id).await else {
            continue;
        };
        let out = tokio::time::timeout(
            Duration::from_secs(10),
            conn.session.exec(boardit_telemetry::SCRIPT),
        )
        .await;
        boards.push_str(&format!("== {title}\n"));
        match out {
            Ok(Ok(o)) => {
                let t = boardit_telemetry::parse(&o.stdout);
                if let Some(w) = &t.wifi_connection {
                    names.push((w.clone(), "wifi"));
                }
                if let Some(h) = &t.hostname {
                    names.push((h.clone(), "host"));
                }
                boards.push_str(&fmt_telemetry(&t));
            }
            _ => boards.push_str("(no answer)\n"),
        }
        boards.push('\n');
        if let Some(p) = profiles.iter().find(|p| &p.id == profile_id) {
            let opts = boardit_diag::GatherOptions {
                target: boardit_ssh::profiles::target_for_profile(p),
                policy: boardit_ssh::HostKeyPolicy::standard(&data_dir, false),
                extra_keys: vec![boardit_ssh::keygen::key_path(&data_dir)],
                try_auth: true,
            };
            if let Ok(r) =
                tokio::time::timeout(Duration::from_secs(25), boardit_diag::run(&p.name, opts))
                    .await
            {
                diags.push_str(&format!(
                    "== {}\n{}\n",
                    p.name,
                    boardit_diag::render_text(&r, true)
                ));
            }
        }
    }

    let sc = Scrubber::new(names.into_iter().filter(|(n, _)| !n.trim().is_empty()));
    let mut files = Vec::new();
    let about = format!(
        "BoardIt {}\nos: {} {}\nlanguage: {}\nsaved boards: {}\nconnected boards: {}\nagents: {}\nmqtt: {}\ntelegram: {}\n",
        app.package_info().version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        settings.language,
        profiles.len(),
        conns.len(),
        settings.agents.enabled,
        settings.integrations.mqtt.enabled,
        settings.integrations.telegram.enabled,
    );
    files.push(BundleFile {
        name: "about.txt".into(),
        text: sc.clean(&about),
    });
    if !boards.is_empty() {
        files.push(BundleFile {
            name: "boards.txt".into(),
            text: sc.clean(&boards),
        });
    }
    if !diags.is_empty() {
        files.push(BundleFile {
            name: "diagnostics.txt".into(),
            text: sc.clean(&diags),
        });
    }
    if let Ok(v) = serde_json::to_string_pretty(&settings) {
        files.push(BundleFile {
            name: "settings.json".into(),
            text: sc.clean(&v),
        });
    }
    if let Some(dir) = boardit_core::paths::log_dir() {
        let mut logs: Vec<_> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect()
            })
            .unwrap_or_default();
        logs.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        for p in logs.iter().rev().take(3) {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("log")
                .to_owned();
            files.push(BundleFile {
                name: format!("logs/{name}"),
                text: sc.clean(&tail(p, LOG_TAIL)),
            });
        }
    }
    files
}

/// Write exactly the files the user reviewed into a zip.
pub fn save(path: &Path, files: &[BundleFile]) -> UiResult<()> {
    let io = |e: std::io::Error| UiError::new("io", e.to_string());
    let f = std::fs::File::create(path).map_err(io)?;
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for file in files {
        if file.name.contains("..") || file.name.starts_with('/') || file.name.contains('\\') {
            return Err(UiError::new("bad_name", file.name.clone()));
        }
        z.start_file(file.name.as_str(), opts)
            .map_err(|e| UiError::new("zip", e.to_string()))?;
        z.write_all(file.text.as_bytes()).map_err(io)?;
    }
    z.finish().map_err(|e| UiError::new("zip", e.to_string()))?;
    Ok(())
}
