use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::detection::DetectionResult;
use crate::events;
use crate::logging;
use crate::settings::{self, Settings};
use crate::shortcut::{self, ShortcutInfo};
use crate::window;
use crate::AppState;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub tauri_version: String,
    pub os: String,
}

/// Everything the frontend needs to render the dashboard.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub app: AppInfo,
    pub shortcut: ShortcutInfo,
    pub settings: Settings,
    pub default_shortcut: String,
}

fn lock_error() -> String {
    "ConvertIt is busy. Please try again.".to_string()
}

fn build_status(app: &AppHandle) -> Result<AppStatus, String> {
    let state = app.state::<AppState>();
    let settings = state
        .settings
        .lock()
        .map_err(|_| lock_error())?
        .clone();
    let shortcut = state
        .shortcut
        .lock()
        .map_err(|_| lock_error())?
        .clone();

    Ok(AppStatus {
        app: AppInfo {
            name: app.package_info().name.clone(),
            version: app.package_info().version.to_string(),
            tauri_version: tauri::VERSION.to_string(),
            os: std::env::consts::OS.to_string(),
        },
        shortcut,
        settings,
        default_shortcut: settings::DEFAULT_SHORTCUT.to_string(),
    })
}

/// Current application status: version, shortcut state and settings.
#[tauri::command]
pub fn get_status(app: AppHandle) -> Result<AppStatus, String> {
    build_status(&app)
}

/// Register a new global shortcut and persist it.
#[tauri::command]
pub fn update_shortcut(app: AppHandle, accelerator: String) -> Result<AppStatus, String> {
    let state = app.state::<AppState>();
    let current = state.shortcut.lock().map_err(|_| lock_error())?.clone();
    let updated = shortcut::apply(&app, &current, &accelerator)?;

    // Lock both values and save first. If saving fails, put the old shortcut back.
    let save_result = (|| -> Result<(), String> {
        let mut settings_guard = state.settings.lock().map_err(|_| lock_error())?;
        let mut shortcut_guard = state.shortcut.lock().map_err(|_| lock_error())?;
        let previous = settings_guard.shortcut.clone();
        settings_guard.shortcut = updated.accelerator.clone();
        match settings::save(&app, &settings_guard) {
            Ok(()) => {
                *shortcut_guard = updated.clone();
                Ok(())
            }
            Err(error) => {
                settings_guard.shortcut = previous;
                Err(error)
            }
        }
    })();
    if let Err(error) = save_result {
        // Covers both cases: restore the old shortcut, or clear the new one when
        // the old shortcut was not registered.
        shortcut::rollback(&app, &current);
        return Err(format!("Could not save the shortcut: {error}"));
    }

    if let Err(error) = app.emit(events::SHORTCUT_CHANGED, &updated) {
        logging::warn(&format!("could not send the shortcut-changed event: {error}"));
    }

    build_status(&app)
}

/// Change to the Windows startup list. Abstracted so the rollback logic can be tested.
pub trait AutostartControl {
    fn is_enabled(&self) -> Result<bool, String>;
    fn enable(&self) -> Result<(), String>;
    fn disable(&self) -> Result<(), String>;
}

/// Real Windows startup list backed by the Tauri autostart plugin.
struct WindowsAutostart<'a> {
    app: &'a AppHandle,
}

impl AutostartControl for WindowsAutostart<'_> {
    fn is_enabled(&self) -> Result<bool, String> {
        self.app
            .autolaunch()
            .is_enabled()
            .map_err(|error| format!("Could not read the Windows startup setting. ({error})"))
    }

    fn enable(&self) -> Result<(), String> {
        self.app
            .autolaunch()
            .enable()
            .map_err(|error| format!("Could not change the Windows startup setting. ({error})"))
    }

    fn disable(&self) -> Result<(), String> {
        self.app
            .autolaunch()
            .disable()
            .map_err(|error| format!("Could not change the Windows startup setting. ({error})"))
    }
}

/// Apply the Windows startup change and save the settings as one transaction.
///
/// The settings in memory change only after the file is saved. When the save fails,
/// the Windows startup state is put back to its previous value.
pub fn apply_settings_update<A: AutostartControl>(
    current: &mut Settings,
    close_to_tray: bool,
    launch_at_startup: bool,
    autostart: &A,
    save: &dyn Fn(&Settings) -> Result<(), String>,
) -> Result<Settings, String> {
    let enabled_now = autostart.is_enabled()?;

    if launch_at_startup != enabled_now {
        if launch_at_startup {
            autostart.enable()?;
        } else {
            autostart.disable()?;
        }
    }

    let mut candidate = current.clone();
    candidate.close_to_tray = close_to_tray;
    candidate.launch_at_startup = launch_at_startup;

    if let Err(save_error) = save(&candidate) {
        let mut rollback_failed = false;
        if launch_at_startup != enabled_now {
            let revert = if enabled_now {
                autostart.enable()
            } else {
                autostart.disable()
            };
            if let Err(revert_error) = revert {
                rollback_failed = true;
                logging::error(&format!(
                    "could not restore the Windows startup setting: {revert_error}"
                ));
            }
        }

        if rollback_failed {
            return Err(format!(
                "{save_error} The Windows startup setting could not be restored. Check the startup setting again."
            ));
        }
        return Err(save_error);
    }

    *current = candidate.clone();
    Ok(candidate)
}

/// Save general settings. The startup flag is applied in Windows as well.
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    close_to_tray: bool,
    launch_at_startup: bool,
) -> Result<AppStatus, String> {
    let state = app.state::<AppState>();
    // Hold the lock during the whole transaction so two calls cannot overlap.
    let mut settings_guard = state.settings.lock().map_err(|_| lock_error())?;
    let autostart = WindowsAutostart { app: &app };
    let save = |candidate: &Settings| settings::save(&app, candidate);
    apply_settings_update(
        &mut settings_guard,
        close_to_tray,
        launch_at_startup,
        &autostart,
        &save,
    )?;
    drop(settings_guard);

    build_status(&app)
}

/// Result of the last file detection, or None before the first shortcut press.
#[tauri::command]
pub fn get_last_detection(app: AppHandle) -> Result<Option<DetectionResult>, String> {
    let state = app.state::<AppState>();
    let last = state.last_detection.lock().map_err(|_| lock_error())?;
    Ok(last.clone())
}

/// Close the temporary test window.
#[tauri::command]
pub fn close_test_window(app: AppHandle) -> Result<(), String> {
    if let Some(test_window) = app.get_webview_window(window::TEST_WINDOW_LABEL) {
        test_window
            .close()
            .map_err(|error| format!("Could not close the test window. ({error})"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// In-memory startup list that records calls and can fail selected actions.
    struct FakeAutostart {
        enabled: Cell<bool>,
        calls: RefCell<Vec<String>>,
        fail_is_enabled: Cell<bool>,
        fail_enable: Cell<bool>,
        fail_disable: Cell<bool>,
        fail_revert: Cell<bool>,
    }

    impl FakeAutostart {
        fn new(enabled: bool) -> Self {
            Self {
                enabled: Cell::new(enabled),
                calls: RefCell::new(Vec::new()),
                fail_is_enabled: Cell::new(false),
                fail_enable: Cell::new(false),
                fail_disable: Cell::new(false),
                fail_revert: Cell::new(false),
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl AutostartControl for FakeAutostart {
        fn is_enabled(&self) -> Result<bool, String> {
            if self.fail_is_enabled.get() {
                return Err("Could not read the Windows startup setting. (test)".to_string());
            }
            Ok(self.enabled.get())
        }

        fn enable(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("enable".to_string());
            if self.fail_enable.get()
                || (self.fail_revert.get() && self.enabled.get() == false && self.calls().len() > 1)
            {
                return Err("Could not change the Windows startup setting. (test)".to_string());
            }
            self.enabled.set(true);
            Ok(())
        }

        fn disable(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("disable".to_string());
            if self.fail_disable.get()
                || (self.fail_revert.get() && self.enabled.get() == true && self.calls().len() > 1)
            {
                return Err("Could not change the Windows startup setting. (test)".to_string());
            }
            self.enabled.set(false);
            Ok(())
        }
    }

    fn base_settings() -> Settings {
        Settings {
            shortcut: "Control+Super+Alt+Space".to_string(),
            close_to_tray: true,
            launch_at_startup: false,
        }
    }

    fn ok_save(_: &Settings) -> Result<(), String> {
        Ok(())
    }

    fn failing_save(_: &Settings) -> Result<(), String> {
        Err("Could not write the settings file: disk full".to_string())
    }

    #[test]
    fn saves_close_to_tray_without_touching_the_startup_list() {
        let autostart = FakeAutostart::new(false);
        let mut current = base_settings();

        let saved = apply_settings_update(&mut current, false, false, &autostart, &ok_save).unwrap();

        assert!(!saved.close_to_tray);
        assert_eq!(current, saved);
        assert!(autostart.calls().is_empty());
    }

    #[test]
    fn enables_windows_startup_and_saves() {
        let autostart = FakeAutostart::new(false);
        let mut current = base_settings();

        let saved = apply_settings_update(&mut current, true, true, &autostart, &ok_save).unwrap();

        assert!(saved.launch_at_startup);
        assert_eq!(current, saved);
        assert!(autostart.enabled.get());
        assert_eq!(autostart.calls(), vec!["enable".to_string()]);
    }

    #[test]
    fn disables_windows_startup_and_saves() {
        let autostart = FakeAutostart::new(true);
        let mut current = base_settings();
        current.launch_at_startup = true;

        let saved = apply_settings_update(&mut current, true, false, &autostart, &ok_save).unwrap();

        assert!(!saved.launch_at_startup);
        assert_eq!(current, saved);
        assert!(!autostart.enabled.get());
        assert_eq!(autostart.calls(), vec!["disable".to_string()]);
    }

    #[test]
    fn failed_save_restores_autostart_when_it_was_enabled() {
        let autostart = FakeAutostart::new(false);
        let mut current = base_settings();
        let before = current.clone();

        let result = apply_settings_update(&mut current, true, true, &autostart, &failing_save);

        assert!(result.is_err());
        assert_eq!(current, before, "memory must not change on save failure");
        assert!(!autostart.enabled.get(), "startup list must be back to the old state");
        assert_eq!(
            autostart.calls(),
            vec!["enable".to_string(), "disable".to_string()]
        );
    }

    #[test]
    fn failed_save_restores_autostart_when_it_was_disabled() {
        let autostart = FakeAutostart::new(true);
        let mut current = base_settings();
        current.launch_at_startup = true;
        let before = current.clone();

        let result = apply_settings_update(&mut current, false, false, &autostart, &failing_save);

        assert!(result.is_err());
        assert_eq!(current, before);
        assert!(autostart.enabled.get());
        assert_eq!(
            autostart.calls(),
            vec!["disable".to_string(), "enable".to_string()]
        );
    }

    #[test]
    fn failed_save_without_autostart_change_keeps_memory_and_startup_list() {
        let autostart = FakeAutostart::new(false);
        let mut current = base_settings();
        let before = current.clone();

        let result = apply_settings_update(&mut current, false, false, &autostart, &failing_save);

        assert!(result.is_err());
        assert_eq!(current, before);
        assert!(!autostart.enabled.get());
        assert!(autostart.calls().is_empty());
    }

    #[test]
    fn autostart_error_stops_before_saving_and_keeps_state() {
        let autostart = FakeAutostart::new(false);
        autostart.fail_enable.set(true);
        let mut current = base_settings();
        let before = current.clone();
        let saved = Cell::new(false);
        let save = |settings: &Settings| {
            let _ = settings;
            saved.set(true);
            Ok(())
        };

        let result = apply_settings_update(&mut current, true, true, &autostart, &save);

        assert!(result.is_err());
        assert_eq!(current, before);
        assert!(!saved.get());
    }

    #[test]
    fn read_error_stops_before_changing_anything() {
        let autostart = FakeAutostart::new(false);
        autostart.fail_is_enabled.set(true);
        let mut current = base_settings();
        let before = current.clone();

        let result = apply_settings_update(&mut current, false, true, &autostart, &ok_save);

        assert!(result.is_err());
        assert_eq!(current, before);
        assert!(autostart.calls().is_empty());
    }

    #[test]
    fn failed_save_and_failed_revert_reports_both_problems_without_changing_memory() {
        let autostart = FakeAutostart::new(false);
        autostart.fail_revert.set(true);
        let mut current = base_settings();
        let before = current.clone();

        let result = apply_settings_update(&mut current, true, true, &autostart, &failing_save);

        let message = result.expect_err("must report failure");
        assert!(message.contains("disk full"));
        assert!(message.contains("could not be restored"));
        assert_eq!(current, before);
        assert!(autostart.enabled.get(), "test setup keeps the enabled state");
    }
}
