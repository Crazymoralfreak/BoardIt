//! MQTT (with Home Assistant discovery) and a Telegram bot of the user's own.
//! Both are off by default; passwords and tokens live in the system credential store.
//!
//! Every connected board's telemetry sample goes through [`board_sample`]: it is kept as the
//! latest value for `/status` and published to MQTT when that is on. Alerts go to Telegram
//! through [`alert`].

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use boardit_core::history::Sample;
use boardit_core::settings::Integrations;
use rumqttc::{AsyncClient, Event, LastWill, MqttOptions, Packet, QoS};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::shell::text::text;

const KEY_SERVICE: &str = "BoardIt";
pub const MQTT_PASSWORD: &str = "mqtt-password";
pub const TELEGRAM_TOKEN: &str = "telegram-bot-token";

struct Mq {
    key: String,
    client: AsyncClient,
    prefix: String,
    discovery: bool,
    announced: HashSet<String>,
    task: tauri::async_runtime::JoinHandle<()>,
}

struct Tg {
    key: String,
    task: tauri::async_runtime::JoinHandle<()>,
}

static MQ: Mutex<Option<Mq>> = Mutex::new(None);
static TG: Mutex<Option<Tg>> = Mutex::new(None);
/// Board slug → (name, latest sample).
static LATEST: Mutex<Option<HashMap<String, (String, Sample)>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

// ---------- secrets ----------

fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEY_SERVICE, name).map_err(|e| e.to_string())
}

pub fn secret(name: &str) -> Option<String> {
    entry(name)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.is_empty())
}

pub fn set_secret(name: &str, value: &str) -> Result<(), String> {
    if name != MQTT_PASSWORD && name != TELEGRAM_TOKEN {
        return Err("unknown secret".into());
    }
    let e = entry(name)?;
    if value.trim().is_empty() {
        match e.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    } else {
        e.set_password(value.trim()).map_err(|e| e.to_string())
    }
}

/// A topic-safe name for a board.
pub fn slug(s: &str) -> String {
    let v: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let v = v.trim_matches('_').to_owned();
    if v.is_empty() { "board".into() } else { v }
}

// ---------- start / stop from settings ----------

/// Start, restart or stop the integrations to match the settings.
pub fn apply(app: &AppHandle, s: &Integrations) {
    apply_mqtt(s);
    apply_telegram(app, s);
}

fn apply_mqtt(s: &Integrations) {
    let m = &s.mqtt;
    let pass = secret(MQTT_PASSWORD).unwrap_or_default();
    let key = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        m.enabled,
        m.host,
        m.port,
        m.user,
        m.prefix,
        m.discovery,
        pass.len()
    );
    let mut slot = lock(&MQ);
    if slot.as_ref().is_some_and(|q| q.key == key) {
        return;
    }
    if let Some(old) = slot.take() {
        old.task.abort();
        let c = old.client;
        tauri::async_runtime::spawn(async move {
            let _ = c.disconnect().await;
        });
    }
    if !m.enabled || m.host.is_empty() {
        return;
    }
    let (client, task) = connect(&m.host, m.port, &m.user, &pass, &m.prefix);
    *slot = Some(Mq {
        key,
        client,
        prefix: m.prefix.clone(),
        discovery: m.discovery,
        announced: HashSet::new(),
        task,
    });
}

fn options(host: &str, port: u16, user: &str, pass: &str, prefix: &str) -> MqttOptions {
    let id: u32 = rand::random();
    let mut o = MqttOptions::new(format!("boardit-{id:08x}"), host, port);
    o.set_keep_alive(Duration::from_secs(30));
    if !user.is_empty() {
        o.set_credentials(user, pass);
    }
    o.set_last_will(LastWill::new(
        format!("{prefix}/bridge/status"),
        "offline",
        QoS::AtLeastOnce,
        true,
    ));
    o
}

fn connect(
    host: &str,
    port: u16,
    user: &str,
    pass: &str,
    prefix: &str,
) -> (AsyncClient, tauri::async_runtime::JoinHandle<()>) {
    let (client, mut events) = AsyncClient::new(options(host, port, user, pass, prefix), 64);
    let c = client.clone();
    let status = format!("{prefix}/bridge/status");
    let task = tauri::async_runtime::spawn(async move {
        loop {
            match events.poll().await {
                Ok(Event::Incoming(Packet::ConnAck(_))) => {
                    tracing::info!("mqtt connected");
                    let _ = c
                        .publish(status.clone(), QoS::AtLeastOnce, true, "online")
                        .await;
                    // Boards are announced again after a reconnect (the broker may have restarted).
                    if let Some(q) = lock(&MQ).as_mut() {
                        q.announced.clear();
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!("mqtt: {e}");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    });
    (client, task)
}

/// Connect once with the given settings and report whether the broker accepted us.
pub async fn test_mqtt(s: &Integrations) -> Result<String, String> {
    let m = &s.mqtt;
    if m.host.is_empty() {
        return Err("no broker address".into());
    }
    let pass = secret(MQTT_PASSWORD).unwrap_or_default();
    let (client, mut events) =
        AsyncClient::new(options(&m.host, m.port, &m.user, &pass, &m.prefix), 8);
    let res = tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            match events.poll().await {
                Ok(Event::Incoming(Packet::ConnAck(a))) => {
                    return if a.code == rumqttc::ConnectReturnCode::Success {
                        Ok(format!("{}:{}", m.host, m.port))
                    } else {
                        Err(format!("{:?}", a.code))
                    };
                }
                Ok(_) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    })
    .await
    .unwrap_or_else(|_| Err("timed out".into()));
    let _ = client.disconnect().await;
    res
}

fn discovery(prefix: &str, slug: &str, name: &str) -> Vec<(String, Value)> {
    let device = json!({
        "identifiers": [format!("boardit_{slug}")],
        "name": name,
        "manufacturer": "Raspberry Pi",
        "via_device": "boardit",
    });
    let state = format!("{prefix}/{slug}/state");
    let avail = format!("{prefix}/{slug}/status");
    let sensor = |key: &str, title: &str, unit: Option<&str>, class: Option<&str>| {
        let mut v = json!({
            "name": title,
            "unique_id": format!("boardit_{slug}_{key}"),
            "object_id": format!("{slug}_{key}"),
            "state_topic": state,
            "availability_topic": avail,
            "value_template": format!("{{{{ value_json.{key} }}}}"),
            "device": device,
            "state_class": "measurement",
        });
        if let Some(u) = unit {
            v["unit_of_measurement"] = u.into();
        }
        if let Some(c) = class {
            v["device_class"] = c.into();
        }
        (
            format!("homeassistant/sensor/boardit_{slug}/{key}/config"),
            v,
        )
    };
    let binary = |key: &str, title: &str| {
        (
            format!("homeassistant/binary_sensor/boardit_{slug}/{key}/config"),
            json!({
                "name": title,
                "unique_id": format!("boardit_{slug}_{key}"),
                "object_id": format!("{slug}_{key}"),
                "state_topic": state,
                "availability_topic": avail,
                "value_template": format!("{{{{ 'ON' if value_json.{key} else 'OFF' }}}}"),
                "device_class": "problem",
                "device": device,
            }),
        )
    };
    vec![
        sensor("temp", "CPU temperature", Some("°C"), Some("temperature")),
        sensor("cpu", "CPU load", Some("%"), None),
        sensor("mem", "Memory used", Some("%"), None),
        sensor("freq", "CPU frequency", Some("MHz"), Some("frequency")),
        binary("uv", "Under-voltage"),
        binary("thr", "Throttled"),
    ]
}

/// A telemetry sample of a connected board.
pub fn board_sample(board: &str, name: &str, s: &Sample) {
    let slug = slug(board);
    lock(&LATEST)
        .get_or_insert_with(HashMap::new)
        .insert(slug.clone(), (name.to_owned(), s.clone()));
    let mut slot = lock(&MQ);
    let Some(q) = slot.as_mut() else { return };
    let mut out: Vec<(String, Vec<u8>, bool)> = Vec::new();
    if q.announced.insert(slug.clone()) {
        if q.discovery {
            for (topic, v) in discovery(&q.prefix, &slug, name) {
                out.push((topic, v.to_string().into_bytes(), true));
            }
        }
        out.push((
            format!("{}/{slug}/status", q.prefix),
            b"online".to_vec(),
            true,
        ));
    }
    let state = json!({
        "name": name, "temp": s.temp, "cpu": s.cpu, "mem": s.mem, "freq": s.freq,
        "uv": s.uv, "thr": s.thr, "t": s.t,
    });
    out.push((
        format!("{}/{slug}/state", q.prefix),
        state.to_string().into_bytes(),
        false,
    ));
    let c = q.client.clone();
    drop(slot);
    tauri::async_runtime::spawn(async move {
        for (topic, payload, retain) in out {
            let _ = c.publish(topic, QoS::AtMostOnce, retain, payload).await;
        }
    });
}

/// The board is no longer connected.
pub fn board_gone(board: &str) {
    let slug = slug(board);
    if let Some(m) = lock(&LATEST).as_mut() {
        m.remove(&slug);
    }
    let mut slot = lock(&MQ);
    let Some(q) = slot.as_mut() else { return };
    q.announced.remove(&slug);
    let (c, topic) = (q.client.clone(), format!("{}/{slug}/status", q.prefix));
    drop(slot);
    tauri::async_runtime::spawn(async move {
        let _ = c.publish(topic, QoS::AtLeastOnce, true, "offline").await;
    });
}

// ---------- Telegram ----------

fn tg_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(45))
        .build()
        .expect("http client")
}

async fn tg(c: &reqwest::Client, token: &str, method: &str, body: Value) -> Result<Value, String> {
    let r = c
        .post(format!("https://api.telegram.org/bot{token}/{method}"))
        .json(&body)
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    let v: Value = r.json().await.map_err(|e| e.without_url().to_string())?;
    if v["ok"].as_bool() == Some(true) {
        Ok(v["result"].clone())
    } else {
        Err(v["description"]
            .as_str()
            .unwrap_or("telegram error")
            .to_owned())
    }
}

fn apply_telegram(app: &AppHandle, s: &Integrations) {
    let t = &s.telegram;
    let token = secret(TELEGRAM_TOKEN).unwrap_or_default();
    let key = format!("{}|{}|{}", t.enabled, t.chat_id, token.len());
    let mut slot = lock(&TG);
    if slot.as_ref().is_some_and(|x| x.key == key) {
        return;
    }
    if let Some(old) = slot.take() {
        old.task.abort();
    }
    if !t.enabled || token.is_empty() {
        return;
    }
    let app = app.clone();
    let task = tauri::async_runtime::spawn(async move { poll(app, token).await });
    *slot = Some(Tg { key, task });
}

async fn poll(app: AppHandle, token: String) {
    let c = tg_client();
    let mut offset: i64 = 0;
    loop {
        let res = tg(
            &c,
            &token,
            "getUpdates",
            json!({"offset": offset, "timeout": 30, "allowed_updates": ["message"]}),
        )
        .await;
        let updates = match res {
            Ok(Value::Array(u)) => u,
            Ok(_) => continue,
            Err(e) => {
                tracing::warn!("telegram: {e}");
                tokio::time::sleep(Duration::from_secs(15)).await;
                continue;
            }
        };
        for u in updates {
            offset = offset.max(u["update_id"].as_i64().unwrap_or(0) + 1);
            let chat = u["message"]["chat"]["id"].as_i64();
            let text_in = u["message"]["text"].as_str().unwrap_or("").to_owned();
            let Some(chat) = chat else { continue };
            let allowed = app
                .state::<AppState>()
                .shell
                .get()
                .integrations
                .telegram
                .chat_id;
            let reply = if allowed.is_empty() {
                // Setup: tell the user which id to paste into BoardIt, do nothing else.
                Some(say(
                    &app,
                    "native.tg.notAllowed",
                    &[("chat", &chat.to_string())],
                ))
            } else if allowed != chat.to_string() {
                None
            } else {
                Some(command(&app, &text_in).await)
            };
            if let Some(r) = reply {
                let _ = tg(
                    &c,
                    &token,
                    "sendMessage",
                    json!({"chat_id": chat, "text": r}),
                )
                .await;
            }
        }
    }
}

fn say(app: &AppHandle, key: &str, params: &[(&str, &str)]) -> String {
    let lang = app.state::<AppState>().shell.language();
    text(lang, key, params)
}

fn status_text(app: &AppHandle) -> String {
    let latest = lock(&LATEST).clone().unwrap_or_default();
    if latest.is_empty() {
        return say(app, "native.tg.noBoards", &[]);
    }
    let mut v: Vec<_> = latest.into_values().collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v.iter()
        .map(|(name, s)| {
            let f = |x: Option<f32>, u: &str| {
                x.map(|x| format!("{x:.0}{u}"))
                    .unwrap_or_else(|| "—".into())
            };
            let mut line = format!(
                "{name}: {} · CPU {} · RAM {}",
                f(s.temp, "°C"),
                f(s.cpu, "%"),
                f(s.mem, "%")
            );
            if s.uv {
                line.push_str(" · ⚡");
            }
            if s.thr {
                line.push_str(" · 🐢");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Answer one command from the allowed chat.
pub(crate) async fn command(app: &AppHandle, input: &str) -> String {
    let mut parts = input.trim().splitn(2, char::is_whitespace);
    let cmd = parts
        .next()
        .unwrap_or("")
        .split('@')
        .next()
        .unwrap_or("")
        .to_lowercase();
    let arg = parts.next().unwrap_or("").trim().to_owned();
    match cmd.as_str() {
        "/status" | "/boards" => status_text(app),
        "/reboot" => reboot(app, &arg).await,
        _ => say(app, "native.tg.help", &[]),
    }
}

async fn reboot(app: &AppHandle, name: &str) -> String {
    let state = app.state::<AppState>();
    if !state.shell.get().integrations.telegram.allow_reboot {
        return say(app, "native.tg.rebootOff", &[]);
    }
    let conns = state.conns.list().await;
    let Some((id, title, _)) = conns
        .into_iter()
        .find(|(_, t, p)| !name.is_empty() && (t.eq_ignore_ascii_case(name) || p == name))
    else {
        return say(app, "native.tg.noSuchBoard", &[("name", name)]);
    };
    let summary = say(app, "native.tg.rebootSummary", &[("name", &title)]);
    if !crate::agents::confirm(app, "Telegram", "reboot", &title, &summary).await {
        return say(app, "native.tg.declined", &[]);
    }
    let Ok(conn) = state.conns.get(id).await else {
        return say(app, "native.tg.noSuchBoard", &[("name", &title)]);
    };
    conn.closing
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let out = conn
        .session
        .exec("sudo -n systemctl reboot 2>&1 || echo NEEDPASS")
        .await;
    match out {
        Ok(o) if o.stdout.contains("NEEDPASS") => {
            conn.closing
                .store(false, std::sync::atomic::Ordering::Relaxed);
            say(app, "native.tg.needSudo", &[("name", &title)])
        }
        _ => say(app, "native.tg.rebooting", &[("name", &title)]),
    }
}

/// Forward a board alert to Telegram when the user asked for it.
pub fn alert(app: &AppHandle, title: &str, body: &str) {
    let t = app.state::<AppState>().shell.get().integrations.telegram;
    if !t.enabled || !t.alerts || t.chat_id.is_empty() {
        return;
    }
    let Some(token) = secret(TELEGRAM_TOKEN) else {
        return;
    };
    let msg = format!("{title}\n{body}");
    tauri::async_runtime::spawn(async move {
        let _ = tg(
            &tg_client(),
            &token,
            "sendMessage",
            json!({"chat_id": t.chat_id, "text": msg}),
        )
        .await;
    });
}

/// Check the bot token and send a test message to the chat (when one is set).
pub async fn test_telegram(app: &AppHandle) -> Result<String, String> {
    let token = secret(TELEGRAM_TOKEN).ok_or("no bot token")?;
    let c = tg_client();
    let me = tg(&c, &token, "getMe", json!({})).await?;
    let bot = me["username"].as_str().unwrap_or("bot").to_owned();
    let chat = app
        .state::<AppState>()
        .shell
        .get()
        .integrations
        .telegram
        .chat_id;
    if !chat.is_empty() {
        tg(
            &c,
            &token,
            "sendMessage",
            json!({"chat_id": chat, "text": say(app, "native.tg.test", &[])}),
        )
        .await?;
    }
    Ok(format!("@{bot}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_topic_safe() {
        assert_eq!(slug("Garden Pi #2"), "garden_pi__2");
        assert_eq!(slug("///"), "board");
        assert_eq!(slug("p-1a2b"), "p_1a2b");
    }

    #[test]
    fn discovery_has_device_and_templates() {
        let d = discovery("boardit", "garden", "Garden");
        assert_eq!(d.len(), 6);
        let (topic, temp) = &d[0];
        assert_eq!(topic, "homeassistant/sensor/boardit_garden/temp/config");
        assert_eq!(temp["state_topic"], "boardit/garden/state");
        assert_eq!(temp["value_template"], "{{ value_json.temp }}");
        assert_eq!(temp["device"]["identifiers"][0], "boardit_garden");
        assert!(d[4].0.starts_with("homeassistant/binary_sensor/"));
    }
}
