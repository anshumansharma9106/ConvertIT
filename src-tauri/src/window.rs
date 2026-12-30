use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::logging;

/// Label of the main dashboard window (configured in tauri.conf.json).
pub const MAIN_WINDOW_LABEL: &str = "main";
/// Label of the temporary test window, created on demand.
pub const TEST_WINDOW_LABEL: &str = "test";
/// Argument that the autostart entry passes on Windows: start hidden in the tray.
pub const START_MINIMIZED_ARG: &str = "--minimized";

// Kept in sync with the main window entry in tauri.conf.json.
// A test in lib.rs checks that these values match the config file.
pub(crate) const MAIN_WINDOW_TITLE: &str = "ConvertIt";
pub(crate) const MAIN_WINDOW_WIDTH: f64 = 1080.0;
pub(crate) const MAIN_WINDOW_HEIGHT: f64 = 760.0;
pub(crate) const MAIN_WINDOW_MIN_WIDTH: f64 = 860.0;
pub(crate) const MAIN_WINDOW_MIN_HEIGHT: f64 = 640.0;

/// What the close button on the main window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// Keep the app running in the tray and hide the window.
    HideToTray,
    /// Stop the app and remove the tray icon and any test window.
    Exit,
}

/// Decide what the close button does, based on the close-to-tray setting.
pub fn close_action(close_to_tray: bool) -> CloseAction {
    if close_to_tray {
        CloseAction::HideToTray
    } else {
        CloseAction::Exit
    }
}

/// True when the process was started by the Windows startup entry with the hidden argument.
pub fn starts_minimized(args: &[String]) -> bool {
    args.iter().any(|arg| arg == START_MINIMIZED_ARG)
}

/// Show, unminimize and focus the main dashboard window.
/// Recreates the window when it no longer exists, so tray items and the
/// single-instance callback always work.
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        show_and_focus(&window);
        return;
    }

    match build_main_window(app) {
        Ok(window) => show_and_focus(&window),
        Err(error) => logging::error(&format!("could not recreate the main window: {error}")),
    }
}

fn show_and_focus(window: &WebviewWindow) {
    if let Err(error) = window.unminimize() {
        logging::warn(&format!("could not unminimize the main window: {error}"));
    }
    if let Err(error) = window.show() {
        logging::warn(&format!("could not show the main window: {error}"));
    }
    if let Err(error) = window.set_focus() {
        logging::warn(&format!("could not focus the main window: {error}"));
    }
}

fn build_main_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, WebviewUrl::App("index.html".into()))
        .title(MAIN_WINDOW_TITLE)
        .inner_size(MAIN_WINDOW_WIDTH, MAIN_WINDOW_HEIGHT)
        .min_inner_size(MAIN_WINDOW_MIN_WIDTH, MAIN_WINDOW_MIN_HEIGHT)
        .resizable(true)
        .center()
        .build()
        .map_err(|error| error.to_string())
}

/// Open the temporary test window, or bring the existing one to the front.
///
/// The test window is frameless, transparent, always on top and hidden from the taskbar.
/// The frontend picks the test page from the window label.
pub fn show_test_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(TEST_WINDOW_LABEL) {
        if let Err(error) = window.unminimize() {
            logging::warn(&format!("could not unminimize the test window: {error}"));
        }
        if let Err(error) = window.show() {
            logging::warn(&format!("could not show the test window: {error}"));
        }
        if let Err(error) = window.set_focus() {
            logging::warn(&format!("could not focus the test window: {error}"));
        }
        return Ok(());
    }

    WebviewWindowBuilder::new(app, TEST_WINDOW_LABEL, WebviewUrl::App("index.html".into()))
        .title("ConvertIt Test")
        .inner_size(460.0, 230.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .center()
        .focused(true)
        .build()
        .map(|_| ())
        .map_err(|error| format!("Could not open the test window: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_action_follows_the_close_to_tray_setting() {
        assert_eq!(close_action(true), CloseAction::HideToTray);
        assert_eq!(close_action(false), CloseAction::Exit);
    }

    #[test]
    fn starts_minimized_detects_only_the_exact_argument() {
        let with_flag = vec!["convertit.exe".to_string(), "--minimized".to_string()];
        let without_flag = vec!["convertit.exe".to_string()];
        let partial = vec!["convertit.exe".to_string(), "--minimized=true".to_string()];

        assert!(starts_minimized(&with_flag));
        assert!(!starts_minimized(&without_flag));
        assert!(!starts_minimized(&partial));
    }
}
