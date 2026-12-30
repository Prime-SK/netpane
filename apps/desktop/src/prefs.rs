use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::theme::AppTheme;

/// Local user-interface preferences persisted in `%APPDATA%\Netpane\ui-prefs.json`
/// (strictly local to this machine; zero telemetry).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    pub dark_theme: bool,
    pub minimize_to_tray: bool,
    pub show_hardware: bool,
    pub vt_api_key: String,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            dark_theme: true,
            minimize_to_tray: true,
            show_hardware: true,
            vt_api_key: String::new(),
        }
    }
}

impl UiPrefs {
    pub fn theme(&self) -> AppTheme {
        if self.dark_theme {
            AppTheme::Dark
        } else {
            AppTheme::Light
        }
    }

    pub fn load() -> Self {
        let Some(path) = prefs_path() else {
            return Self::default();
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = prefs_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

fn prefs_path() -> Option<PathBuf> {
    ProjectDirs::from("io", "netpane", "Netpane")
        .map(|dirs| dirs.config_dir().join("ui-prefs.json"))
}
