//! While a board is connected: keep its telemetry history and raise alerts
//! (overheating, under-voltage, the board dropped off).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use boardit_core::history::{self, Sample};
use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::conn::Conn;

const EVERY: Duration = Duration::from_secs(10);

pub fn sample(t: &boardit_telemetry::Telemetry) -> Sample {
    let th = t.throttled.as_ref();
    Sample {
        t: history::now_s(),
        temp: t.temp_c,
        cpu: t.cpu_usage_pct,
        mem: match (t.mem_total_kb, t.mem_available_kb) {
            (Some(total), Some(avail)) if total > 0 => {
                Some((total.saturating_sub(avail)) as f32 * 100.0 / total as f32)
            }
            _ => None,
        },
        freq: t.cpu_freq_mhz,
        uv: th.is_some_and(|x| x.under_voltage_now),
        thr: th.is_some_and(|x| x.throttled_now || x.freq_capped_now),
    }
}

/// A system notification, also sent to Telegram when the user turned that on.
fn alert(app: &AppHandle, title_key: &str, body_key: &str, params: &[(&str, &str)]) {
    crate::notify::send_key(app, title_key, body_key, params);
    let lang = app.state::<AppState>().shell.language();
    crate::integrations::alert(
        app,
        &crate::shell::text::text(lang, title_key, params),
        &crate::shell::text::text(lang, body_key, params),
    );
}

pub fn spawn(app: AppHandle, conn: Arc<Conn>, profile_id: String, name: String) {
    let weak = Arc::downgrade(&conn);
    drop(conn);
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let file = history::file(&state.data_dir, &profile_id);
        let board = if profile_id.is_empty() {
            name.clone()
        } else {
            profile_id.clone()
        };
        let mut hot = false;
        let mut low = false;
        loop {
            tokio::time::sleep(EVERY).await;
            let Some(conn) = weak.upgrade() else {
                crate::integrations::board_gone(&board);
                break;
            };
            if conn.session.is_closed() {
                let alerts = state.shell.get().alerts;
                if alerts.enabled && alerts.offline && !conn.closing.load(Ordering::Relaxed) {
                    alert(
                        &app,
                        "native.notify.offlineTitle",
                        "native.notify.offlineText",
                        &[("name", &name)],
                    );
                }
                crate::integrations::board_gone(&board);
                break;
            }
            let out = match tokio::time::timeout(
                Duration::from_secs(8),
                conn.session.exec(boardit_telemetry::SCRIPT),
            )
            .await
            {
                Ok(Ok(o)) => o,
                _ => continue,
            };
            drop(conn);
            let t = boardit_telemetry::parse(&out.stdout);
            let s = sample(&t);
            crate::integrations::board_sample(&board, &name, &s);
            if !profile_id.is_empty()
                && let Err(e) = history::append(&file, &s)
            {
                tracing::warn!(error = %e, "history");
            }
            let alerts = state.shell.get().alerts;
            if !alerts.enabled {
                continue;
            }
            if let Some(temp) = s.temp {
                let limit = f32::from(alerts.temp_c);
                if !hot && temp >= limit {
                    hot = true;
                    let v = format!("{temp:.0}");
                    alert(
                        &app,
                        "native.notify.hotTitle",
                        "native.notify.hotText",
                        &[("name", &name), ("temp", &v)],
                    );
                } else if hot && temp < limit - 5.0 {
                    hot = false;
                }
            }
            if alerts.under_voltage && s.uv && !low {
                alert(
                    &app,
                    "native.notify.uvTitle",
                    "native.notify.uvText",
                    &[("name", &name)],
                );
            }
            low = s.uv;
        }
    });
}
