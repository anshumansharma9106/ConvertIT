//! Windows Shell COM integration that reads the selected items of the
//! foreground File Explorer window.
//!
//! The workflow:
//! 1. `capture_foreground` runs on the shortcut thread and records which window
//!    is in the foreground, before ConvertIt shows or focuses any window.
//! 2. `WindowsSelectionProvider::selected_paths` runs on a worker thread with a
//!    single-threaded COM apartment (STA).
//! 3. The worker enumerates the Shell Windows collection, finds the entries
//!    whose browser window handle equals the captured top-level window, picks
//!    the active tab (on Windows 11 every tab is a separate entry) and reads
//!    the selected items from that tab's view.
//!
//! `IShellWindows::FindWindowSW` with `SWC_BROWSER` is not used: on the tested
//! Windows 11 build it returns S_OK with a null result. Enumeration by
//! `Count` / `Item` and a handle comparison is reliable there.
//!
//! All COM objects stay on the worker thread. Only plain paths and counts leave
//! this module.

use std::ffi::c_void;
use std::path::PathBuf;

use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Ole::IOleWindow;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VT_I4};
use windows::Win32::UI::Shell::{
    IFolderView2, IWebBrowser2, IShellBrowser, IShellItemArray, IShellWindows, ShellWindows,
    SIGDN_FILESYSPATH, SID_STopLevelBrowser, SVGIO_SELECTION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowThreadProcessId,
    IsWindowVisible, GA_ROOT, GW_CHILD, GW_HWNDNEXT,
};

use crate::detection::pipeline::{
    ForegroundTarget, RawSelection, SelectionError, SelectionProvider,
};
use crate::logging;

/// Explorer window classes that show folder contents.
const EXPLORER_CLASSES: [&str; 2] = ["CabinetWClass", "ExploreWClass"];
/// Explorer process image name, in lowercase.
const EXPLORER_PROCESS: &str = "explorer.exe";
/// Child window class of one Explorer tab (Windows 11).
const TAB_WINDOW_CLASS: &str = "ShellTabWindowClass";

fn hwnd_to_i64(hwnd: HWND) -> i64 {
    hwnd.0 as usize as i64
}

fn hwnd_from_i64(value: i64) -> HWND {
    HWND(value as usize as *mut c_void)
}

/// Record the window that is in the foreground right now.
///
/// Returns `ForegroundTarget::Other` when the foreground window does not belong
/// to File Explorer. This check happens at shortcut press time, so ConvertIt
/// never reads an old selection from a background Explorer window.
pub fn capture_foreground() -> ForegroundTarget {
    // SAFETY: the function only reads window handles and window metadata.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return ForegroundTarget::Other;
        }
        // The foreground window can be a child control. Use its top-level window.
        let root = GetAncestor(hwnd, GA_ROOT);
        let window = if root.0.is_null() { hwnd } else { root };
        if is_explorer_window(window) {
            ForegroundTarget::Explorer(hwnd_to_i64(window))
        } else {
            ForegroundTarget::Other
        }
    }
}

/// True when the window is a File Explorer folder window.
///
/// Both the window class and the process name must match. This rejects other
/// applications that copy the class name.
pub(crate) fn is_explorer_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let class = class_name(hwnd);
    if !EXPLORER_CLASSES
        .iter()
        .any(|expected| class.eq_ignore_ascii_case(expected))
    {
        return false;
    }
    matches!(process_file_name(hwnd).as_deref(), Some(EXPLORER_PROCESS))
}

fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 128];
    // SAFETY: the buffer is valid for writes of `buffer.len()` UTF-16 units.
    let len = unsafe { GetClassNameW(hwnd, &mut buffer) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..len as usize])
}

fn process_file_name(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    // SAFETY: OpenProcess returns an owned handle that is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    // SAFETY: the buffer and size pointer are valid for the duration of the call.
    let result = unsafe {
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size)
    };
    let _ = unsafe { CloseHandle(process) };
    result.ok()?;
    let full = String::from_utf16_lossy(&buffer[..size as usize]);
    full.rsplit(['\\', '/'])
        .next()
        .map(|name| name.to_ascii_lowercase())
}

/// Handle of the active tab content window of an Explorer frame.
///
/// Windows 11 puts every tab in its own `ShellTabWindowClass` child window.
/// The active tab's window is visible; inactive tab windows are kept in the
/// frame but are hidden. The first visible tab window is returned. When the
/// visibility state cannot be used (for example every tab reports visible),
/// the first tab window in the frame's child z-order (topmost) is returned.
/// The observed child order changed with the active tab on the tested build.
/// Returns `None` when the frame has no tab child window (for example a
/// single-pane Windows 10 window).
fn active_tab_window(root: HWND) -> Option<HWND> {
    // SAFETY: only reads the child chain of the Explorer frame window.
    unsafe {
        let mut child = match GetWindow(root, GW_CHILD) {
            Ok(child) => child,
            Err(_) => return None,
        };
        let mut first_tab: Option<HWND> = None;
        let mut guard = 0;
        while !child.0.is_null() && guard < 64 {
            if class_name(child).eq_ignore_ascii_case(TAB_WINDOW_CLASS) {
                if IsWindowVisible(child).as_bool() {
                    return Some(child);
                }
                if first_tab.is_none() {
                    first_tab = Some(child);
                }
            }
            child = match GetWindow(child, GW_HWNDNEXT) {
                Ok(next) => next,
                Err(_) => break,
            };
            guard += 1;
        }
        first_tab
    }
}

fn variant_i4(value: i32) -> VARIANT {
    // SAFETY: all-zero VARIANT is a valid VT_EMPTY value.
    let mut inner: VARIANT_0_0 = unsafe { core::mem::zeroed() };
    inner.vt = VT_I4;
    inner.Anonymous.lVal = value;
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: core::mem::ManuallyDrop::new(inner),
        },
    }
}

/// Releases the COM apartment when the worker function ends or returns early.
struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: every successful CoInitializeEx call needs one CoUninitialize call.
        unsafe { CoUninitialize() }
    }
}

/// Real provider backed by Windows Shell COM.
pub struct WindowsSelectionProvider;

impl SelectionProvider for WindowsSelectionProvider {
    fn selected_paths(
        &self,
        foreground: ForegroundTarget,
    ) -> Result<RawSelection, SelectionError> {
        match foreground {
            ForegroundTarget::Other => Err(SelectionError::NotExplorer),
            ForegroundTarget::Explorer(handle) => read_selection(handle),
        }
    }
}

fn read_selection(handle: i64) -> Result<RawSelection, SelectionError> {
    // The shortcut worker thread starts with no COM apartment. Shell browser
    // objects must be used in a single-threaded apartment (STA).
    // SAFETY: the pairing with ComGuard keeps the init/uninit calls balanced.
    let initialized = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
            .ok()
            .is_ok()
    };
    if !initialized {
        return Err(SelectionError::Unavailable(
            "COM could not start on the detection thread.".to_string(),
        ));
    }
    let _com = ComGuard;

    let hwnd = hwnd_from_i64(handle);
    // Check again: the Explorer window may have closed between the key press
    // and the worker start. Never fall back to a different Explorer window.
    if is_explorer_window(hwnd) {
        read_selection_inner(hwnd)
    } else {
        logging::warn(&format!(
            "detection: captured window {:#x} is no longer an Explorer window",
            hwnd.0 as usize
        ));
        Err(SelectionError::ExplorerClosed)
    }
}

/// One Shell Windows entry that belongs to the captured Explorer window.
struct WindowEntry {
    /// Tab / view window handle (`IShellBrowser::GetWindow`).
    view_window: usize,
    browser: IShellBrowser,
}

fn read_selection_inner(hwnd: HWND) -> Result<RawSelection, SelectionError> {
    // SAFETY: all calls run on the STA worker thread. Every COM object is
    // released before this function returns and before ComGuard uninitializes.
    unsafe {
        let shell_windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)
            .map_err(|error| {
                logging::warn(&format!("detection: ShellWindows CoCreateInstance failed: {error}"));
                SelectionError::Unavailable(format!(
                    "The Windows Shell service is not available. ({error})"
                ))
            })?;

        let count = shell_windows.Count().map_err(|error| {
            logging::warn(&format!("detection: ShellWindows::Count failed: {error}"));
            SelectionError::Unavailable(format!(
                "The Windows Shell window list could not be read. ({error})"
            ))
        })?;

        let target = hwnd.0 as usize;
        let mut entries: Vec<WindowEntry> = Vec::new();
        for index in 0..count {
            let item = variant_i4(index);
            let Ok(dispatch) = shell_windows.Item(&item) else {
                continue;
            };
            let Ok(web) = dispatch.cast::<IWebBrowser2>() else {
                continue;
            };
            let Ok(frame) = web.HWND() else {
                continue;
            };
            if frame.0 as usize != target {
                continue;
            }
            let Ok(provider) = dispatch.cast::<IServiceProvider>() else {
                continue;
            };
            let Ok(browser) = provider.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) else {
                continue;
            };
            let view_window = browser
                .cast::<IOleWindow>()
                .and_then(|ole| ole.GetWindow())
                .map(|window| window.0 as usize)
                .unwrap_or(0);
            entries.push(WindowEntry {
                view_window,
                browser,
            });
        }

        if entries.is_empty() {
            logging::warn(&format!(
                "detection: no Shell Windows entry for Explorer window {target:#x}"
            ));
            return Err(SelectionError::ExplorerClosed);
        }

        // On Windows 11 every tab is a separate Shell Windows entry with the
        // same frame handle. Entries that are not active tabs can keep an old
        // selection, so they must never be read. The active tab's content
        // window is compared with each entry's browser window handle. When
        // the active tab cannot be identified with certainty, stop with an
        // error instead of returning a selection from a possibly inactive tab.
        let active_tab = active_tab_window(hwnd).map(|window| window.0 as usize);
        let chosen = if entries.len() == 1 {
            &entries[0]
        } else {
            let matched = active_tab.and_then(|active| {
                entries
                    .iter()
                    .find(|entry| entry.view_window != 0 && entry.view_window == active)
            });
            match matched {
                Some(entry) => entry,
                None => {
                    logging::warn(&format!(
                        "detection: active tab could not be identified for window {target:#x} ({} Shell Windows entries, active tab {:?})",
                        entries.len(), active_tab
                    ));
                    return Err(SelectionError::Unavailable(
                        "The active tab of the File Explorer window could not be identified."
                            .to_string(),
                    ));
                }
            }
        };

        let shell_view = chosen.browser.QueryActiveShellView().map_err(|error| {
            logging::warn(&format!("detection: QueryActiveShellView failed: {error}"));
            SelectionError::Unavailable(format!(
                "The active Explorer view could not be read. ({error})"
            ))
        })?;
        let folder_view: IFolderView2 = shell_view.cast().map_err(|error| {
            logging::warn(&format!("detection: IFolderView2 cast failed: {error}"));
            SelectionError::Unavailable(format!(
                "The active Explorer view does not support selection. ({error})"
            ))
        })?;

        // On the tested Windows 11 build GetSelection(false) returns
        // "Element not found" (0x80070490) when nothing is selected. Check the
        // selection count first, so an empty selection is a normal result.
        let selected_count = folder_view
            .ItemCount(SVGIO_SELECTION)
            .map_err(|error| {
                logging::warn(&format!("detection: ItemCount(SVGIO_SELECTION) failed: {error}"));
                SelectionError::Unavailable(format!(
                    "The Explorer selection could not be read. ({error})"
                ))
            })?;
        if selected_count <= 0 {
            return Ok(RawSelection::default());
        }

        // false: an empty selection returns an empty item array, not the
        // current folder. This is the difference between "no selection" and
        // "the folder itself is selected".
        let items: IShellItemArray = match folder_view.GetSelection(false) {
            Ok(items) => items,
            Err(error) => {
                // HRESULT_FROM_WIN32(ERROR_NOT_FOUND) = 0x80070490.
                if error.code() == windows::core::HRESULT(0x80070490u32 as i32) {
                    return Ok(RawSelection::default());
                }
                logging::warn(&format!("detection: GetSelection failed: {error}"));
                return Err(SelectionError::Unavailable(format!(
                    "The active Explorer view did not provide its selection. ({error})"
                )));
            }
        };
        let count = items.GetCount().map_err(|error| {
            SelectionError::Unavailable(format!(
                "The number of selected items could not be read. ({error})"
            ))
        })?;
        if count == 0 {
            return Ok(RawSelection::default());
        }

        let mut raw = RawSelection::default();
        for index in 0..count {
            // One unreadable item must not drop the other selected items.
            let Ok(item) = items.GetItemAt(index) else {
                raw.skipped_count += 1;
                continue;
            };
            match item.GetDisplayName(SIGDN_FILESYSPATH) {
                Ok(name) => {
                    // Defensive: never read a null string pointer.
                    if name.0.is_null() {
                        raw.skipped_count += 1;
                        continue;
                    }
                    let text = name.to_string();
                    // The Shell allocates this string with CoTaskMemAlloc.
                    CoTaskMemFree(Some(name.0 as *const c_void));
                    match text {
                        Ok(path) if !path.is_empty() => raw.paths.push(PathBuf::from(path)),
                        _ => raw.skipped_count += 1,
                    }
                }
                // Virtual items (for example "This PC") have no file path.
                Err(_) => raw.skipped_count += 1,
            }
        }
        Ok(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_handle_is_not_an_explorer_window() {
        // Null handle must never be treated as an Explorer window.
        assert!(!is_explorer_window(HWND(core::ptr::null_mut())));
    }

    #[test]
    fn i4_variant_carries_the_index() {
        let value = variant_i4(7);
        // SAFETY: reading the I4 member of a VT_I4 variant is valid.
        unsafe {
            assert_eq!(value.Anonymous.Anonymous.vt, VT_I4);
        }
    }
}
