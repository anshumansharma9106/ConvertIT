use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::logging;

/// Canonical accelerator of the default shortcut (Tauri global-shortcut syntax).
pub const DEFAULT_SHORTCUT: &str = "Control+Super+Alt+Space";

/// Persistent user settings, stored as JSON in the app config folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

/// Load settings from a file. Missing or invalid files fall back to the defaults.
fn load_from(path: &Path) -> Settings {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(settings) => settings,
            Err(error) => {
                logging::warn(&format!(
                    "settings file is invalid, using defaults: {error}"
                ));
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

/// Write settings to a file without leaving a partial file on failure.
///
/// The new content goes to a temporary file in the same folder first. Only after
/// the data is flushed does it replace the real file with a rename.
fn save_to(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create the settings folder: {error}"))?;
    }

    let text = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("Could not encode the settings: {error}"))?;

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("settings.json");
    let temp_path = path.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));

    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp_path)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(format!("Could not write the settings file: {error}"));
    }

    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!("Could not replace the settings file: {error}"));
    }

    Ok(())
}

/// Load settings from disk. Missing or invalid files fall back to the defaults.
pub fn load(app: &AppHandle) -> Settings {
    match settings_path(app) {
        Some(path) => load_from(&path),
        None => Settings::default(),
    }
}

/// Write settings to disk. Creates the config folder when needed.
pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path =
        settings_path(app).ok_or_else(|| "The settings folder is not available.".to_string())?;
    save_to(&path, settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Small temporary folder that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let id = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "convertit-settings-test-{name}-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn settings_file(&self) -> PathBuf {
            self.0.join("settings.json")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample() -> Settings {
        Settings {
            shortcut: "Control+Shift+KeyK".to_string(),
            close_to_tray: false,
            launch_at_startup: true,
        }
    }

    fn temp_files(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .expect("read temp folder")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp"))
            .collect()
    }

    #[test]
    fn missing_file_loads_defaults() {
        let dir = TempDir::new("missing");
        assert_eq!(load_from(&dir.settings_file()), Settings::default());
    }

    #[test]
    fn save_and_load_roundtrip_preserves_all_values() {
        let dir = TempDir::new("roundtrip");
        let path = dir.settings_file();
        let settings = sample();

        save_to(&path, &settings).expect("save settings");

        assert_eq!(load_from(&path), settings);
        assert!(temp_files(dir.path()).is_empty());
    }

    #[test]
    fn save_creates_missing_parent_folders() {
        let dir = TempDir::new("nested");
        let path = dir.path().join("deep").join("folder").join("settings.json");
        let settings = sample();

        save_to(&path, &settings).expect("save into new folder");

        assert_eq!(load_from(&path), settings);
    }

    #[test]
    fn save_replaces_an_existing_file_without_leaving_temp_files() {
        let dir = TempDir::new("replace");
        let path = dir.settings_file();

        save_to(&path, &Settings::default()).expect("first save");
        save_to(&path, &sample()).expect("second save");

        assert_eq!(load_from(&path), sample());
        assert!(temp_files(dir.path()).is_empty());
    }

    #[test]
    fn invalid_json_falls_back_to_defaults() {
        let dir = TempDir::new("invalid");
        let path = dir.settings_file();
        fs::write(&path, "{ this is not json").expect("write invalid file");

        assert_eq!(load_from(&path), Settings::default());
    }

    #[test]
    fn partial_json_uses_defaults_for_missing_fields() {
        let dir = TempDir::new("partial");
        let path = dir.settings_file();
        fs::write(&path, r#"{ "closeToTray": false }"#).expect("write partial file");

        let loaded = load_from(&path);
        assert!(!loaded.close_to_tray);
        assert_eq!(loaded.shortcut, DEFAULT_SHORTCUT);
        assert!(!loaded.launch_at_startup);
    }

    #[test]
    fn a_corrupt_file_is_replaced_by_the_next_save() {
        let dir = TempDir::new("corrupt");
        let path = dir.settings_file();
        fs::write(&path, "not json").expect("write corrupt file");

        save_to(&path, &sample()).expect("save over corrupt file");

        assert_eq!(load_from(&path), sample());
    }

    #[test]
    fn failed_replace_removes_the_temp_file_and_keeps_the_target() {
        let dir = TempDir::new("failed-replace");
        // The target is a folder, so the rename onto it fails.
        let target = dir.path().join("settings.json");
        fs::create_dir_all(target.join("keep")).expect("create target folder");

        let result = save_to(&target, &sample());

        assert!(result.is_err());
        assert!(target.is_dir());
        assert!(temp_files(dir.path()).is_empty());
    }
}
