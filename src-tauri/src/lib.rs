mod commands;
mod settings;
mod shortcut;
mod tray;
mod window;

use std::sync::Mutex;

use tauri::{Manager, WindowEvent};

use settings::Settings;
use shortcut::ShortcutInfo;

/// Names of the events shared with the frontend (src/services/tauri.ts).
pub mod events {
    /// The global shortcut was pressed and the test window was opened or focused.
    pub const SHORTCUT_TRIGGERED: &str = "shortcut-triggered";
    /// The registered shortcut changed.
    pub const SHORTCUT_CHANGED: &str = "shortcut-changed";
    /// A tray menu item asks the main window to show a section.
    pub const NAVIGATE: &str = "navigate";
}

/// Shared backend state, managed by Tauri.
pub struct AppState {
    pub settings: Mutex<Settings>,
    pub shortcut: Mutex<ShortcutInfo>,
}

/// Argument that the autostart entry passes on Windows: start hidden in the tray.
const START_MINIMIZED_ARG: &str = "--minimized";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![START_MINIMIZED_ARG]),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::update_shortcut,
            commands::update_settings,
            commands::close_test_window,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // 1. Load settings and register the stored shortcut.
            let mut loaded = settings::load(&handle);
            let info = shortcut::register_initial(&handle, &loaded.shortcut);
            loaded.shortcut = info.accelerator.clone();

            // 2. Keep the startup flag in sync with the real Windows state.
            {
                use tauri_plugin_autostart::ManagerExt;
                if let Ok(enabled) = handle.autolaunch().is_enabled() {
                    loaded.launch_at_startup = enabled;
                }
            }

            app.manage(AppState {
                settings: Mutex::new(loaded),
                shortcut: Mutex::new(info),
            });

            // 3. Tray icon with its menu.
            tray::create_tray(&handle)?;

            // 4. Main window behaviour: close-to-tray and optional start minimized.
            if let Some(main_window) = app.get_webview_window(window::MAIN_WINDOW_LABEL) {
                if std::env::args().any(|arg| arg == START_MINIMIZED_ARG) {
                    let _ = main_window.hide();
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

                        if close_to_tray {
                            // Keep the app alive in the tray. app.exit(0) still exits.
                            api.prevent_close();
                            if let Some(window) =
                                app_handle.get_webview_window(window::MAIN_WINDOW_LABEL)
                            {
                                let _ = window.hide();
                            }
                        }
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running ConvertIt");
}
