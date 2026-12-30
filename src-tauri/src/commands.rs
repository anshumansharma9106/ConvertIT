use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::events;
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

    // Persist first. If saving fails, put the old shortcut back.
    let save_result = {
        let mut settings_guard = state.settings.lock().map_err(|_| lock_error())?;
        let previous = settings_guard.shortcut.clone();
        settings_guard.shortcut = updated.accelerator.clone();
        match settings::save(&app, &settings_guard) {
            Ok(()) => Ok(()),
            Err(error) => {
                settings_guard.shortcut = previous;
                Err(error)
            }
        }
    };
    if let Err(error) = save_result {
        if current.registered {
            let _ = shortcut::apply(&app, &updated, &current.accelerator);
        }
        return Err(format!("Could not save the shortcut: {error}"));
    }

    *state.shortcut.lock().map_err(|_| lock_error())? = updated.clone();
    let _ = app.emit(events::SHORTCUT_CHANGED, &updated);

    build_status(&app)
}

/// Save general settings. The startup flag is applied in Windows as well.
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    close_to_tray: bool,
    launch_at_startup: bool,
) -> Result<AppStatus, String> {
    let autolaunch = app.autolaunch();
    let enabled_now = autolaunch
        .is_enabled()
        .map_err(|error| format!("Could not read the Windows startup setting. ({error})"))?;

    if launch_at_startup != enabled_now {
        let result = if launch_at_startup {
            autolaunch.enable()
        } else {
            autolaunch.disable()
        };
        result.map_err(|error| format!("Could not change the Windows startup setting. ({error})"))?;
    }

    {
        let state = app.state::<AppState>();
        let mut settings_guard = state.settings.lock().map_err(|_| lock_error())?;
        settings_guard.close_to_tray = close_to_tray;
        settings_guard.launch_at_startup = launch_at_startup;
        settings::save(&app, &settings_guard)?;
    }

    build_status(&app)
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
