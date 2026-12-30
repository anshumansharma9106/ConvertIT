use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Label of the main dashboard window (configured in tauri.conf.json).
pub const MAIN_WINDOW_LABEL: &str = "main";
/// Label of the temporary test window, created on demand.
pub const TEST_WINDOW_LABEL: &str = "test";

/// Show, unminimize and focus the main dashboard window.
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Open the temporary test window, or bring the existing one to the front.
///
/// The test window is frameless, transparent, always on top and hidden from the taskbar.
/// The frontend picks the test page from the window label.
pub fn show_test_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(TEST_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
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
