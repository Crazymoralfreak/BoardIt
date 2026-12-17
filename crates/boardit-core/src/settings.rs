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
