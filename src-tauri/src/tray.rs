use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter};

use crate::{events, window};

const TRAY_ID: &str = "convertit-tray";
const MENU_OPEN: &str = "open";
const MENU_SETTINGS: &str = "settings";
const MENU_EXIT: &str = "exit";

/// Create the ConvertIt system tray icon and its menu.
///
/// Left click opens the dashboard. The menu contains Open ConvertIt, Settings and Exit ConvertIt.
pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Open ConvertIt", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, MENU_SETTINGS, "Settings", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let exit = MenuItem::with_id(app, MENU_EXIT, "Exit ConvertIt", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &settings, &separator, &exit])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("ConvertIt")
        .menu(&menu)
        // Left click opens the app; the menu opens on right click.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            MENU_OPEN => window::show_main_window(app),
            MENU_SETTINGS => {
                window::show_main_window(app);
                let _ = app.emit(events::NAVIGATE, "settings");
            }
            MENU_EXIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
