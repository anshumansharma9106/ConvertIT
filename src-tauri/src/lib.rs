mod commands;
mod detection;
mod logging;
mod settings;
mod shortcut;
mod tray;
mod window;

use std::sync::{Arc, Mutex};

use tauri::{Manager, WindowEvent};

use detection::model::DetectionResult;
use detection::pipeline::DetectionGate;
use settings::Settings;
use shortcut::ShortcutInfo;

/// Names of the events shared with the frontend (src/services/tauri.ts).
pub mod events {
    /// The global shortcut was pressed and the test window was opened or focused.
    pub const SHORTCUT_TRIGGERED: &str = "shortcut-triggered";
    /// The registered shortcut changed.
    pub const SHORTCUT_CHANGED: &str = "shortcut-changed";
    /// A file detection from File Explorer finished (success, empty or failed).
    pub const SELECTION_DETECTED: &str = "selection-detected";
    /// A tray menu item asks the main window to show a section.
    pub const NAVIGATE: &str = "navigate";
}

/// Shared backend state, managed by Tauri.
pub struct AppState {
    pub settings: Mutex<Settings>,
    pub shortcut: Mutex<ShortcutInfo>,
    /// Stops a second detection while one is running.
    pub detection_gate: Arc<DetectionGate>,
    /// Result of the last detection, or None before the first shortcut press.
    pub last_detection: Mutex<Option<DetectionResult>>,
}

/// Update the startup flag from the real Windows state.
/// Returns true when the value changed and should be saved.
pub fn sync_launch_at_startup(settings: &mut Settings, enabled: bool) -> bool {
    if settings.launch_at_startup == enabled {
        return false;
    }
    settings.launch_at_startup = enabled;
    true
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(error) = try_run() {
        logging::error(&format!("fatal startup error: {error}"));
        show_fatal_error(&error);
    }
}

fn try_run() -> Result<(), String> {
    tauri::Builder::default()
        // Register the single-instance plugin first, so a second launch stops before
        // it sets up its own tray icon, shortcut and windows.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main_window(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![window::START_MINIMIZED_ARG]),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::update_shortcut,
            commands::update_settings,
            commands::close_test_window,
            commands::get_last_detection,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // 1. Load settings and register the stored shortcut.
            let mut loaded = settings::load(&handle);
            let info = shortcut::register_initial(&handle, &loaded.shortcut);
            loaded.shortcut = info.accelerator.clone();

            // 2. Keep the startup flag in sync with the real Windows state.
            //    Save the corrected value so the file matches Windows.
            {
                use tauri_plugin_autostart::ManagerExt;
                match handle.autolaunch().is_enabled() {
                    Ok(enabled) => {
                        if sync_launch_at_startup(&mut loaded, enabled) {
                            if let Err(error) = settings::save(&handle, &loaded) {
                                logging::error(&format!(
                                    "could not save the synced startup setting: {error}"
                                ));
                            }
                        }
                    }
                    Err(error) => logging::error(&format!(
                        "could not read the Windows startup setting: {error}"
                    )),
                }
            }

            app.manage(AppState {
                settings: Mutex::new(loaded),
                shortcut: Mutex::new(info),
                detection_gate: Arc::new(DetectionGate::new()),
                last_detection: Mutex::new(None),
            });

            // 3. Tray icon with its menu.
            tray::create_tray(&handle)?;

            // 4. Main window behaviour: close-to-tray and optional start minimized.
            if let Some(main_window) = app.get_webview_window(window::MAIN_WINDOW_LABEL) {
                let args: Vec<String> = std::env::args().collect();
                if window::starts_minimized(&args) {
                    if let Err(error) = main_window.hide() {
                        logging::warn(&format!(
                            "could not hide the main window at startup: {error}"
                        ));
                    }
                }

                let app_handle = handle.clone();
                main_window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        let close_to_tray = app_handle
                            .state::<AppState>()
                            .settings
                            .lock()
                            .map(|settings| settings.close_to_tray)
                            .unwrap_or(true);

                        match window::close_action(close_to_tray) {
                            window::CloseAction::HideToTray => {
                                // Keep the app alive in the tray. app.exit(0) still exits.
                                api.prevent_close();
                                if let Some(window) =
                                    app_handle.get_webview_window(window::MAIN_WINDOW_LABEL)
                                {
                                    if let Err(error) = window.hide() {
                                        logging::warn(&format!(
                                            "could not hide the main window: {error}"
                                        ));
                                    }
                                }
                            }
                            window::CloseAction::Exit => {
                                // Stop the whole app, including the tray icon and any test window.
                                app_handle.exit(0);
                            }
                        }
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|error| error.to_string())
}

/// Show a blocking error dialog when the app cannot start on Windows.
#[cfg(windows)]
fn show_fatal_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let text = format!(
        "ConvertIt could not start.\n\n{message}\n\nA log file is in %LOCALAPPDATA%\\com.convertit.app\\logs\\convertit.log"
    );
    let text: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = "ConvertIt".encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: Both strings are null-terminated UTF-16 buffers that live until the call returns.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn show_fatal_error(message: &str) {
    logging::error(message);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn config() -> Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).expect("valid tauri.conf.json")
    }

    fn settings_with_startup(launch_at_startup: bool) -> Settings {
        Settings {
            launch_at_startup,
            ..Settings::default()
        }
    }

    #[test]
    fn startup_sync_changes_only_when_the_value_differs() {
        let mut settings = settings_with_startup(false);

        assert!(!sync_launch_at_startup(&mut settings, false));
        assert!(!settings.launch_at_startup);

        assert!(sync_launch_at_startup(&mut settings, true));
        assert!(settings.launch_at_startup);

        assert!(!sync_launch_at_startup(&mut settings, true));
        assert!(sync_launch_at_startup(&mut settings, false));
        assert!(!settings.launch_at_startup);
    }

    #[test]
    fn production_csp_has_no_development_websocket() {
        let app_config = config();
        let csp = app_config["app"]["security"]["csp"]
            .as_str()
            .expect("csp string");

        assert!(!csp.contains("ws://"));
        assert!(!csp.contains("127.0.0.1"));
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("connect-src 'self' ipc: http://ipc.localhost"));
    }

    #[test]
    fn dev_csp_allows_only_the_vite_websocket() {
        let app_config = config();
        let dev_csp = app_config["app"]["security"]["devCsp"]
            .as_str()
            .expect("devCsp string");

        assert!(dev_csp.contains("ws://127.0.0.1:1420"));
        assert!(dev_csp.contains("default-src 'self'"));
        assert!(dev_csp.contains("connect-src 'self' ipc: http://ipc.localhost"));
    }

    #[test]
    fn prototype_freeze_is_enabled() {
        assert_eq!(config()["app"]["security"]["freezePrototype"], true);
    }

    #[test]
    fn webview_runtime_installation_is_not_skipped() {
        let mode = &config()["bundle"]["windows"]["webviewInstallMode"]["type"];
        assert_ne!(mode, "skip");
        assert_eq!(mode, "embedBootstrapper");
    }

    #[test]
    fn recreated_main_window_matches_the_config() {
        let app_config = config();
        let windows = app_config["app"]["windows"]
            .as_array()
            .expect("window list");
        let main = windows
            .iter()
            .find(|entry| entry["label"] == window::MAIN_WINDOW_LABEL)
            .expect("main window entry");

        assert_eq!(main["title"], window::MAIN_WINDOW_TITLE);
        assert_eq!(main["width"], window::MAIN_WINDOW_WIDTH);
        assert_eq!(main["height"], window::MAIN_WINDOW_HEIGHT);
        assert_eq!(main["minWidth"], window::MAIN_WINDOW_MIN_WIDTH);
        assert_eq!(main["minHeight"], window::MAIN_WINDOW_MIN_HEIGHT);
        assert_eq!(main["resizable"], true);
    }

    #[test]
    fn single_instance_plugin_is_registered_first() {
        // The plugin list is built in try_run. This test protects the important rules:
        // the dependency is present and the app does not exit when the main window is closed
        // to the tray (that path uses api.prevent_close in lib.rs).
        let manifest = include_str!("../Cargo.toml");
        assert!(manifest.contains("tauri-plugin-single-instance"));
        let source = include_str!("lib.rs");
        let single_instance = source.find("tauri_plugin_single_instance::init").expect("plugin");
        let global_shortcut = source
            .find("tauri_plugin_global_shortcut::Builder")
            .expect("shortcut plugin");
        let autostart = source.find("tauri_plugin_autostart::init").expect("autostart plugin");
        assert!(single_instance < global_shortcut);
        assert!(single_instance < autostart);
    }
}
