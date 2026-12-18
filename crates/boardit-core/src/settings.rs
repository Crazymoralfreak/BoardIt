//! Application settings shared by the window, the tray and the command line.
//! Stored as `settings.json` in the data folder; see [`crate::store`].

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::store;

/// Version of `settings.json`.
pub const SETTINGS_VERSION: u32 = 1;

/// The smallest size of the main window, in logical pixels.
pub const MIN_WINDOW_WIDTH: u32 = 760;
pub const MIN_WINDOW_HEIGHT: u32 = 480;
const MAX_WINDOW_SIDE: u32 = 16_000;

/// Interface zoom, in percent.
pub const MIN_UI_SCALE: u16 = 70;
pub const MAX_UI_SCALE: u16 = 200;
pub const UI_SCALE_STEP: u16 = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// Follow the theme of the operating system.
    #[default]
    System,
    Light,
    Dark,
}

/// The colour of selected and primary things in the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Accent {
    /// The colour of BoardIt.
    #[default]
    Raspberry,
    Emerald,
    Blue,
    Violet,
    Amber,
    Graphite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Interface language code (`ru`, `en`); empty follows the operating system.
    pub language: String,
    pub theme: Theme,
    pub accent: Accent,
    /// Interface zoom in percent, 100 is the natural size.
    pub ui_scale: u16,
    /// Closing the main window leaves BoardIt running in the tray.
    pub close_to_tray: bool,
    /// Start without showing the main window.
    pub start_minimized: bool,
    pub autostart: bool,
    pub check_updates: bool,
    pub update_channel: UpdateChannel,
    /// Version whose "What's new" page the user has seen.
    pub seen_version: String,
    /// Newer version the user chose to skip; it is not offered again.
    pub skipped_version: String,
    /// The main window has a size the user chose.
    pub window_remembered: bool,
    /// Client width and height, in logical pixels.
    pub window_width: u32,
    pub window_height: u32,
    /// Top-left of the window, in logical pixels.
    pub window_x: i32,
    pub window_y: i32,
    pub window_maximized: bool,
    /// What AI agents (MCP clients) may do with the boards.
    pub agents: Agents,
    /// Notifications about connected boards.
    pub alerts: Alerts,
    /// The built-in AI assistant: any OpenAI-compatible server (Ollama, LM Studio…).
    pub assistant: Assistant,
    /// Terminals run inside tmux on the board, so commands survive a dropped connection.
    pub terminal_tmux: bool,
    /// Local HTTP API for GPIO from code on this computer (127.0.0.1 only, with a token).
    pub gpio_api: bool,
    pub gpio_api_port: u16,
    pub integrations: Integrations,
    /// The list of nearby devices shows every host that answers, not only boards.
    pub discover_all_hosts: bool,
}

/// Where the built-in assistant sends its requests. The API key is kept in the
/// system credential store, never in this file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Assistant {
    /// Base URL ending in `/v1`, e.g. `http://localhost:11434/v1`.
    pub base_url: String,
    pub model: String,
}

impl Default for Assistant {
    fn default() -> Self {
        Assistant {
            base_url: "http://localhost:11434/v1".into(),
            model: String::new(),
        }
    }
}

/// Publishing telemetry to an MQTT broker (with Home Assistant discovery).
/// The password is kept in the system credential store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mqtt {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Topics are `<prefix>/<board>/state` and `<prefix>/<board>/status`.
    pub prefix: String,
    /// Announce sensors to Home Assistant (`homeassistant/...`).
    pub discovery: bool,
}

impl Default for Mqtt {
    fn default() -> Self {
        Mqtt {
            enabled: false,
            host: String::new(),
            port: 1883,
            user: String::new(),
            prefix: "boardit".into(),
            discovery: true,
        }
    }
}

/// A Telegram bot of the user's own: alerts and a few commands.
/// The bot token is kept in the system credential store.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Telegram {
    pub enabled: bool,
    /// The only chat the bot answers; empty until the user pastes it.
    pub chat_id: String,
    /// Send board alerts (overheating, under-voltage, offline) to the chat.
    pub alerts: bool,
    /// Allow `/reboot <board>`; each one is still confirmed in the BoardIt window.
    pub allow_reboot: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Integrations {
    pub mqtt: Mqtt,
    pub telegram: Telegram,
}

/// When BoardIt notifies about a connected board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Alerts {
    pub enabled: bool,
    /// Notify at or above this CPU temperature, °C.
    pub temp_c: u8,
    pub under_voltage: bool,
    /// The connection dropped without the user closing it.
    pub offline: bool,
}

impl Default for Alerts {
    fn default() -> Self {
        Alerts {
            enabled: true,
            temp_c: 80,
            under_voltage: true,
            offline: true,
        }
    }
}

/// Access for AI agents that start `BoardIt mcp`. Everything is off until the user turns it on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Agents {
    pub enabled: bool,
    /// Profile ids an agent may use; empty means every saved board.
    pub boards: Vec<String>,
    /// Run shell commands on a board (each one confirmed in the window).
    pub allow_commands: bool,
    /// Write and delete files on a board (each one confirmed in the window).
    pub allow_file_write: bool,
    /// Drive GPIO outputs (each one confirmed in the window, strict safety rules apply).
    pub allow_gpio_write: bool,
}

impl Agents {
    pub fn board_allowed(&self, profile_id: &str) -> bool {
        self.boards.is_empty() || self.boards.iter().any(|b| b == profile_id)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: String::new(),
            theme: Theme::System,
            accent: Accent::Raspberry,
            ui_scale: 100,
            close_to_tray: false,
            start_minimized: false,
            autostart: false,
            check_updates: true,
            update_channel: UpdateChannel::Stable,
            seen_version: String::new(),
            skipped_version: String::new(),
            window_remembered: false,
            window_width: 0,
            window_height: 0,
            window_x: 0,
            window_y: 0,
            window_maximized: false,
            agents: Agents::default(),
            alerts: Alerts::default(),
            assistant: Assistant::default(),
            terminal_tmux: true,
            gpio_api: false,
            gpio_api_port: 8765,
            integrations: Integrations::default(),
            discover_all_hosts: false,
        }
    }
}

/// Where the settings file lives in the data folder.
pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

impl Settings {
    /// Reads the settings; a damaged file is set aside and defaults are used.
    pub fn load(data_dir: &Path) -> Self {
        let mut settings: Self = store::load_or_default(
            &settings_path(data_dir),
            SETTINGS_VERSION,
            store::no_migration,
        );
        settings.normalize();
        settings
    }

    pub fn save(&self, data_dir: &Path) -> store::Result<()> {
        store::save_json(&settings_path(data_dir), SETTINGS_VERSION, self)
    }

    /// Brings values typed by hand into their valid ranges.
    pub fn normalize(&mut self) {
        self.language = self.language.trim().to_ascii_lowercase();
        if !matches!(self.language.as_str(), "" | "ru" | "en") {
            self.language.clear();
        }
        if self.window_remembered {
            self.window_width = self.window_width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_SIDE);
            self.window_height = self.window_height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_SIDE);
        }
        self.ui_scale = self.ui_scale.clamp(MIN_UI_SCALE, MAX_UI_SCALE);
        self.alerts.temp_c = self.alerts.temp_c.clamp(50, 90);
        self.assistant.base_url = self
            .assistant
            .base_url
            .trim()
            .trim_end_matches('/')
            .to_owned();
        self.assistant.model = self.assistant.model.trim().to_owned();
        let m = &mut self.integrations.mqtt;
        m.host = m.host.trim().to_owned();
        m.user = m.user.trim().to_owned();
        m.prefix = m.prefix.trim().trim_matches('/').to_owned();
        if m.prefix.is_empty() {
            m.prefix = "boardit".into();
        }
        if m.port == 0 {
            m.port = 1883;
        }
        self.integrations.telegram.chat_id = self.integrations.telegram.chat_id.trim().to_owned();
        if self.gpio_api_port < 1024 {
            self.gpio_api_port = 8765;
        }
    }

    /// The next zoom step up or down from the current one.
    pub fn step_scale(&self, up: bool) -> u16 {
        let current = self.ui_scale;
        let stepped = if up {
            current.saturating_add(UI_SCALE_STEP)
        } else {
            current.saturating_sub(UI_SCALE_STEP)
        };
        // Snap to the grid of steps so 95 + 10 gives 100, not 105.
        let snapped = (stepped + UI_SCALE_STEP / 2) / UI_SCALE_STEP * UI_SCALE_STEP;
        snapped.clamp(MIN_UI_SCALE, MAX_UI_SCALE)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::store::test_dir;

    #[test]
    fn round_trip_and_defaults() {
        let dir = test_dir("settings-rt");
        assert_eq!(Settings::load(&dir), Settings::default());
        let settings = Settings {
            language: "ru".into(),
            theme: Theme::Dark,
            accent: Accent::Violet,
            ui_scale: 125,
            update_channel: UpdateChannel::Beta,
            ..Settings::default()
        };
        settings.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), settings);
        let text = fs::read_to_string(settings_path(&dir)).unwrap();
        assert!(text.contains(r#""uiScale": 125"#), "{text}");
        assert!(text.contains(r#""accent": "violet""#), "{text}");
    }

    #[test]
    fn older_file_gets_defaults_and_values_are_clamped() {
        let dir = test_dir("settings-old");
        fs::write(
            settings_path(&dir),
            r#"{"version":1,"data":{"language":" EN ","uiScale":900,"unknown":true}}"#,
        )
        .unwrap();
        let settings = Settings::load(&dir);
        assert_eq!(settings.language, "en");
        assert_eq!(settings.ui_scale, MAX_UI_SCALE);
        assert!(settings.check_updates);

        let mut odd = Settings {
            language: "xx".into(),
            window_remembered: true,
            window_width: 10,
            ..Settings::default()
        };
        odd.normalize();
        assert_eq!(odd.language, "");
        assert_eq!(odd.window_width, MIN_WINDOW_WIDTH);
    }

    #[test]
    fn damaged_file_falls_back_and_is_kept() {
        let dir = test_dir("settings-bad");
        fs::write(settings_path(&dir), "{ broken").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        assert!(dir.join("settings.json.bad").exists());
    }

    #[test]
    fn zoom_steps_snap_and_stop_at_limits() {
        let mut s = Settings {
            ui_scale: 95,
            ..Settings::default()
        };
        assert_eq!(s.step_scale(true), 110);
        s.ui_scale = 100;
        assert_eq!(s.step_scale(true), 110);
        assert_eq!(s.step_scale(false), 90);
        s.ui_scale = MAX_UI_SCALE;
        assert_eq!(s.step_scale(true), MAX_UI_SCALE);
        s.ui_scale = MIN_UI_SCALE;
        assert_eq!(s.step_scale(false), MIN_UI_SCALE);
    }
}
