use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

/// Canonical accelerator of the default shortcut (Tauri global-shortcut syntax).
pub const DEFAULT_SHORTCUT: &str = "Control+Super+Alt+Space";

/// Persistent user settings, stored as JSON in the app config folder.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Canonical accelerator, for example `Control+Super+Alt+Space`.
    pub shortcut: String,
    /// Hide the main window to the tray when the user closes it.
    pub close_to_tray: bool,
    /// Start ConvertIt when the user signs in to Windows.
    pub launch_at_startup: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.to_string(),
            close_to_tray: true,
            launch_at_startup: false,
        }
    }
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("settings.json"))
}

/// Load settings from disk. Missing or invalid files fall back to the defaults.
pub fn load(app: &AppHandle) -> Settings {
    let Some(path) = settings_path(app) else {
        return Settings::default();
    };
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(settings) => settings,
            Err(error) => {
                eprintln!("[convertit] settings file is invalid, using defaults: {error}");
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

/// Write settings to disk. Creates the config folder when needed.
pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path =
        settings_path(app).ok_or_else(|| "The settings folder is not available.".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create the settings folder: {error}"))?;
    }
    let text = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("Could not encode the settings: {error}"))?;
    fs::write(&path, text).map_err(|error| format!("Could not write the settings file: {error}"))
}
