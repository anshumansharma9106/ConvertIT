# ConvertIt Phase 2: Windows Explorer selected-file detection

This document describes the Phase 2 selected-file detection system: the
technical approach, the Windows APIs, the data flow, error handling, known
limitations and the manual test procedure.

Phase 2 covers **selected-file detection only**. Conversion operations and the
radial menu are not part of Phase 2. The existing Phase 1 test window and
dashboard are unchanged, except that the dashboard now has a temporary
**File detection** card and the test window shows one short detection line.

## 1. Goal

When the user selects files in Windows File Explorer and presses the ConvertIt
global shortcut, ConvertIt must:

1. Find the File Explorer window that is in the foreground.
2. Read the items that are selected in that window.
3. Validate the paths and read file information.
4. Send a structured result to the React frontend.
5. Show the result in the temporary file detection interface.

A global shortcut event from Windows only says that a key combination was
pressed. It does not carry Explorer's selected files. A separate Windows-native
mechanism is needed to read them. ConvertIt implements that mechanism in Rust.

## 2. Approaches considered

| Approach | How it works | Strengths | Weaknesses | Decision |
| --- | --- | --- | --- | --- |
| Windows Shell COM (`IShellWindows` and the Explorer view interfaces) | Finds the shell browser for the foreground window handle, gets the active view and asks it for its selected shell items. | Returns the real selection directly, including multiple items, folders and the active Windows 11 tab. Fast (milliseconds). No UI focus change. Works on Windows 10 and 11. No extra process or permissions. | COM apartment rules must be respected. A few unsafe calls are needed. Only works for real File Explorer windows. | **Chosen** |
| Windows UI Automation (UIA) | Walks the Explorer accessibility tree and reads the `Selection` pattern of list items. | Works for some non-Explorer lists. | Slow on large folders, can miss items that are not realized, depends on Explorer's UI layout and language, virtualized lists limit results, focus changes can disturb the user. | Not used. Could be a fallback later, but it is not reliable enough as the primary path. |
| Clipboard (`Ctrl+C` simulation and clipboard parse) | Sends copy to Explorer and reads the clipboard file list. | Simple for files. | Changes the user's clipboard, changes selection/focus behavior, racy with the clipboard, and does not handle empty selections or folders cleanly. | Rejected |
| Shell verb / command-line drop handlers | Starts a helper through a context-menu verb. | No window inspection. | Needs registry changes and a user context-menu click; not driven by a global shortcut. | Rejected |
| Keyboard input to Explorer (copy path) | Sends keys to Explorer and reads the clipboard. | Works in many views. | Intrusive, locale and keyboard-layout dependent, and modifies clipboard and focus. | Rejected |

Shell COM is the only approach that gives the exact selected items of the exact
foreground Explorer window without touching the clipboard, sending input or
depending on the Explorer UI layout.

## 3. Windows APIs used

The implementation uses the official Microsoft `windows` crate (version 0.62,
the same major version already present in the Tauri dependency tree). No
custom vtable code and no shell commands are used.

| API | Purpose |
| --- | --- |
| `GetForegroundWindow`, `GetAncestor(GA_ROOT)` | Record the top-level foreground window at the moment the shortcut is pressed. |
| `GetClassNameW` | Check that the window class is `CabinetWClass` (or the older `ExploreWClass`). |
| `GetWindowThreadProcessId`, `OpenProcess`, `QueryFullProcessImageNameW` | Check that the window belongs to `explorer.exe`, so a different app with a copied window class is rejected. |
| `CoInitializeEx(COINIT_APARTMENTTHREADED \| COINIT_DISABLE_OLE1DDE)`, `CoUninitialize` | Start and stop a single-threaded COM apartment on the detection worker thread. |
| `CoCreateInstance(ShellWindows)` → `IShellWindows` | Open the Shell window collection. |
| `IShellWindows::Count`, `IShellWindows::Item(VT_I4 index)` → `IDispatch` → `IWebBrowser2::HWND` | Enumerate the Shell Windows entries and compare each browser window handle with the captured foreground window. `FindWindowSW(SWC_BROWSER)` is not used (see below). |
| `IDispatch` → `IServiceProvider::QueryService(SID_StopLevelBrowser)` → `IShellBrowser` → `IOleWindow::GetWindow` | Get the top-level browser and its tab content window handle for each matching entry. |
| `GetWindow(GW_CHILD)` / `GetWindow(GW_HWNDNEXT)`, `IsWindowVisible` and `GetClassNameW` | Find the active tab: the visible `ShellTabWindowClass` child of the Explorer frame (fallback: the first one in child z-order). Only that tab's entry is read. |
| `IShellBrowser::QueryActiveShellView` → `IShellView` → `IFolderView2` | Get the view of the chosen tab. |
| `IFolderView::ItemCount(SVGIO_SELECTION)` | Check the selection count first. `GetSelection(false)` returns `0x80070490` (Element not found) for an empty selection on Windows 11, so a count of 0 is returned as `emptySelection` directly. |
| `IFolderView2::GetSelection(false)` → `IShellItemArray` | Get the selected items. `false` makes an empty selection return an empty array instead of the current folder. |
| `IShellItemArray::GetCount`, `GetItemAt` → `IShellItem::GetDisplayName(SIGDN_FILESYSPATH)` | Read the full file-system path of each selected item. Strings are freed with `CoTaskMemFree`. |
| `std::fs::metadata` | Read size and directory status and check that the path still exists. Metadata read only; nothing is written. |

### Why `FindWindowSW` is not used

On the tested Windows 11 build (24H2/25H2 class, `explorer.exe` with tabs),
`IShellWindows::FindWindowSW` with `SWC_BROWSER` (1) or `SWC_EXPLORER` (0)
returns `S_OK` with a **null** result for a valid Explorer window handle (the
converted error text is "The operation completed successfully (0x00000000)").
With `SWFO_NEEDDISPATCH` it fails with `0x800706F4`. `SWC_DESKTOP` (8) works,
but returns the desktop. For that reason ConvertIt enumerates `IShellWindows`
(`Count` / `Item`) and compares `IWebBrowser2::HWND` with the captured
top-level window handle. This is reliable on Windows 10 and Windows 11.

### Windows 11 tabs

On Windows 11 one Explorer window with several tabs appears as several
`IShellWindows` entries with the **same** `IWebBrowser2::HWND`. Each tab is a
`ShellTabWindowClass` child window of the frame. The inactive tab keeps its own
selection, so reading the wrong entry would return an old selection from
another tab. The active tab window is the visible `ShellTabWindowClass` child of
the frame. If no tab child reports visible, the first one in the frame's child
z-order is used (both signals matched on the tested build). Its handle matches
`IShellBrowser::GetWindow` of exactly one entry. ConvertIt reads only that
entry. When the frame has one entry, that entry is used. When several entries
exist and the active tab cannot be matched with certainty, detection returns
`failed` ("The active tab of the File Explorer window could not be identified.")
instead of reading a possibly inactive tab with an old selection.

## 4. Architecture and data flow

```
User presses global shortcut (File Explorer is active)
        │
        ▼
tauri-plugin-global-shortcut callback (main thread)
        │
        ├─ 1. detection::capture_foreground()
        │       GetForegroundWindow → top-level window
        │       class check + explorer.exe check
        │       result: ForegroundTarget::Explorer(handle) or ForegroundTarget::Other
        │       (runs BEFORE the test window takes focus)
        │
        ├─ 2. window::show_test_window()            (existing Phase 1 behavior)
        ├─ 3. emit "shortcut-triggered"             (existing Phase 1 behavior)
        │
        └─ 4. detection::start_detection(app, foreground)
                │
                │  DetectionGate: an atomic flag. If a detection is already
                │  running, this press is ignored (no overlapping work).
                │
                ▼
        worker thread "convertit-detect" (never the UI thread)
                │
                ├─ CoInitializeEx (STA)
                ├─ explorer::WindowsSelectionProvider
                │       IShellWindows Count/Item → match IWebBrowser2::HWND
                │       → active tab window (first ShellTabWindowClass child)
                │       → IShellBrowser → QueryActiveShellView → IFolderView2
                │       → ItemCount(SVGIO_SELECTION) == 0 ? empty
                │       → GetSelection(false) → IShellItemArray
                │       → IShellItem::GetDisplayName(SIGDN_FILESYSPATH)
                │       → RawSelection { paths, skipped_count }
                ├─ CoUninitialize (RAII guard)
                │
                ├─ pipeline::detect() → model::assemble()
                │       validate path → fs::metadata → SelectedFile list
                │       status: success / emptySelection / partialFailure /
                │               failed / noExplorer
                │
                ├─ store result in AppState.last_detection
                └─ emit "selection-detected" with DetectionResult
                        │
                        ▼
React (Dashboard card + test window line)
        - useFileDetection() loads get_last_detection on mount
        - listens for "selection-detected"
        - DetectionCard renders status, count, names, paths, sizes,
          types, categories, folder/file flag and error text
```

### Module layout

```
src-tauri/src/detection/
├── mod.rs        Module wiring, worker thread, gate, event emit, test helpers
├── model.rs      DetectionResult, SelectedFile, categories, MIME table,
│                 path validation, result assembly (no Windows code)
├── pipeline.rs   ForegroundTarget, SelectionError, SelectionProvider trait,
│                 detect(), DetectionGate + unit tests with a fake provider
└── explorer.rs   Windows-only: foreground capture, window checks, Shell COM
```

The unit-testable part (`model.rs`, `pipeline.rs`) has no Windows calls. The
Windows COM part is behind the `SelectionProvider` trait. The real provider is
only compiled on Windows (`#[cfg(windows)]`).

## 5. Selection retrieval process

1. **Capture.** At shortcut press time, before ConvertIt shows or focuses any
   window, the callback records the foreground window handle. Only a top-level
   `CabinetWClass` / `ExploreWClass` window owned by `explorer.exe` is accepted.
   Any other window (a browser, a text editor, ConvertIt itself) becomes
   `ForegroundTarget::Other`. No Explorer window is read in that case, so a
   stale selection from a background Explorer window is never returned.
2. **Worker thread.** Detection runs on a new worker thread, not on the UI
   thread. The thread starts a single-threaded COM apartment (STA). Shell
   browser objects are used only on this thread and are released before
   `CoUninitialize`. No COM pointer or window handle leaves Rust.
3. **Exact window lookup.** The worker enumerates `IShellWindows`
   (`Count`, `Item(index)`) and keeps only entries whose
   `IWebBrowser2::HWND` equals the captured top-level window handle. If no
   entry matches (the window closed or changed), the result is `failed`; there
   is no fallback to another Explorer window.
4. **Active tab and view.** On Windows 11 each matching entry is one tab. The
   active tab's content window is the visible `ShellTabWindowClass` child of
   the frame (fallback: first in child z-order); ConvertIt compares it with
   `IShellBrowser::GetWindow` of each entry and picks the matching one. If the
   match fails while several entries exist, the result is `failed`; the code
   never falls back to an arbitrary entry. The browser gives
   `QueryActiveShellView`, cast to `IFolderView2`.
5. **Selected items.** `IFolderView::ItemCount(SVGIO_SELECTION)` is checked
   first: on Windows 11, `GetSelection(false)` returns `0x80070490` (Element
   not found) when nothing is selected, so a count of 0 is reported as
   `emptySelection` directly. Otherwise `IFolderView2::GetSelection(false)`
   returns an `IShellItemArray`. An item without a file-system path (a virtual
   item such as "This PC") increments `skippedCount` instead of producing a
   wrong path.
6. **Paths.** Each item's `SIGDN_FILESYSPATH` display name is the full path on
   disk. The string is copied to a Rust `PathBuf` and freed with
   `CoTaskMemFree`.
7. **Validation and file information.** Every path must be an absolute path
   without NUL characters. `std::fs::metadata` reads the size and directory
   flag. Symbolic links are followed; a broken link is reported as missing.
   Nothing is written and no file content is read. Category and MIME type come
   from the lowercase extension.
8. **Result.** Duplicate paths (case-insensitive) are removed. The result
   status is:
   - `success`: at least one item, all readable.
   - `emptySelection`: Explorer is active, nothing is selected.
   - `partialFailure`: some items are readable, some are not (deleted,
     inaccessible, invalid path, or an item without a path).
   - `failed`: the selection could not be read at all (window closed, COM
     error, only virtual items).
   - `noExplorer`: the foreground window is not File Explorer.
9. **Delivery.** The result is stored in `AppState.last_detection` and sent to
   all windows as the `selection-detected` event. `get_last_detection` returns
   the stored result when a window opens later. Repeated shortcut presses while
   a detection is running are ignored by the `DetectionGate`; the gate is
   released by an RAII permit, so a failure or panic cannot leave it stuck.

## 6. Data model

```rust
pub struct DetectionResult {
    pub status: DetectionStatus,   // success | emptySelection | partialFailure | failed | noExplorer
    pub item_count: usize,
    pub available_count: usize,
    pub unavailable_count: usize,
    pub skipped_count: usize,
    pub files: Vec<SelectedFile>,
    pub message: String,           // short status text
    pub error: Option<String>,     // details for failed / partial results
}

pub struct SelectedFile {
    pub path: String,              // full path on disk
    pub name: String,              // file or folder name
    pub extension: Option<String>, // lowercase, without the dot
    pub size_bytes: Option<u64>,   // files only; None for folders and unreadable items
    pub category: FileCategory,    // image, pdf, document, spreadsheet, presentation,
                                   // video, audio, archive, text, code, executable,
                                   // folder, other
    pub mime_type: Option<String>, // from a small built-in table
    pub is_directory: bool,
    pub available: bool,           // false when validation or metadata failed
    pub problem: Option<String>,   // reason when available is false
}
```

The JSON uses camelCase keys (`itemCount`, `sizeBytes`, `isDirectory`, ...)
to match the existing frontend conventions. No handles, COM objects or memory
addresses are part of the model.

## 7. Shortcut integration and Phase 1 features

- `src-tauri/src/shortcut.rs` keeps all existing shortcut registration,
  customization, reset and rollback logic. The only change in the shortcut
  callback is: capture the foreground window, then start a detection after the
  existing test window and `shortcut-triggered` event steps.
- Shortcut customization and reset are unchanged and still use the same
  commands and rollback behavior.
- The tray icon, tray menu, close-to-tray and autostart logic are unchanged.
- The main window still opens on the first shortcut press (through the test
  window) and the file detection result shows on the dashboard and as one line
  in the test window.
- The new Tauri command is `get_last_detection`. The new event is
  `selection-detected`. No existing command or event changed.

## 8. Error handling

| Situation | Status | User-facing text |
| --- | --- | --- |
| Foreground window is not Explorer (another app, desktop, ConvertIt) | `noExplorer` | "No File Explorer window is active. Open File Explorer, select files, then press the shortcut." |
| Explorer window is open, no items selected | `emptySelection` | "File Explorer is open, but no files are selected." |
| Selected file was deleted or moved before reading | `partialFailure` (or `failed` if it was the only item) | Item problem: "The file no longer exists." |
| Access denied | `partialFailure` / `failed` | Item problem: "Access is denied." |
| Selected item has no file path (virtual item) | counted in `skippedCount`; `partialFailure` or `failed` | "N selected item(s) had no file path on disk." |
| Explorer closed or changed during retrieval | `failed` | "File Explorer closed or changed before the selection could be read." |
| COM / Shell error | `failed` | "Windows could not read the Explorer selection. ..." |
| Several Shell Windows entries for one frame and no clear active tab | `failed` | "The active tab of the File Explorer window could not be identified." |
| Item has no display name (null pointer from the Shell) | counted in `skippedCount` | Same as a virtual item |
| Invalid path (relative, NUL) | item `available: false` | "The path is not a full file path." |
| Shortcut pressed while a detection is running | ignored (previous result stays) | Log warning only; no duplicate work |

Errors are also written to the local log file when they are fatal to the
request (`logging::error` / `logging::warn`).

## 9. Security and privacy

- All work is local. There are no network calls, no telemetry, no uploads and
  no backend.
- No new Tauri permissions or plugins were added. Detection is triggered only
  by the global shortcut callback in Rust, not by the frontend.
- The frontend cannot pass file paths to the detection flow. The frontend only
  receives the structured result.
- Paths are validated in Rust (absolute path, no NUL). Only metadata is read.
  No file is modified or overwritten. No commands or shell execution are used.
- The app still runs as the current user without administrator rights.
- The global shortcut only reads the selection when File Explorer itself is the
  foreground window, and only that window's active view.
- The `windows` crate adds the official Microsoft bindings for the COM and
  window APIs. It is compiled only for Windows targets.

## 10. Automated tests

Rust unit tests (no Explorer or COM needed, run with `cargo test --lib` in
`src-tauri/`):

- `detection::model::tests`: category and MIME tables, file information, folder
  detection, missing file, deleted file, relative/NUL path rejection, empty
  selection, single file, multiple mixed files, folder + file mix, partial
  failure, skipped items, only-virtual items, duplicate removal, camelCase JSON.
- `detection::pipeline::tests` (fake `SelectionProvider`): shortcut from another
  application returns `noExplorer` and no stale selection, Explorer closing
  during detection, Shell error, empty selection, one file, multiple mixed
  files, folder, deleted file, multiple Explorer windows (only the requested
  window handle is read), a window that disappeared does not fall back,
  repeated shortcut presses are ignored by the gate, gate release on worker
  panic.
- `detection::pipeline::tests` additions: a panicking provider gives `failed`
  (never an old success), the gate releases after a failed attempt.
- `detection::explorer::tests`: null window handle is rejected, the `VT_I4`
  variant carries its index. No real COM call is made in automated tests.
- `detection::model::tests` additions: Unicode file and folder names, UNC path
  validation, very long missing path (more than 1000 characters), file without
  an extension.
- `src/services/format.test.ts` additions: rounding of large sizes and rollover
  to terabytes.

### Phase 2.1 review fixes

A code review of Phase 2 found these items and fixed them:

1. **Inactive-tab fallback.** When an Explorer frame had several Shell Windows
   entries (tabs) and the active tab child did not match any entry, the code
   used `entries[0]`. An inactive tab can keep an old selection. The code now
   also prefers the visible tab child window and returns `failed` when no
   entry matches with certainty, so a stale selection is never returned.
2. **Null display-name pointer.** `IShellItem::GetDisplayName` now checks the
   returned pointer for null before converting and freeing it.
3. **Worker panic.** `pipeline::detect` catches a panic from the provider and
   returns `failed` ("File detection stopped with an internal error.") instead
   of leaving the last successful result in place. Note: the release profile
   uses `panic = "abort"`, so in a release build a panic ends the process; the
   catch applies to debug and test builds.
4. **Large selection rendering.** The dashboard card now shows at most 100
   items and adds "Showing the first 100 of N items." for larger selections, so
   the UI stays responsive.
5. **Listener state after unmount.** The `shortcut-changed` handler in the test
   window and the `shortcut-triggered` handler on the dashboard now ignore
   events after unmount.

Other review results (no change needed): COM init/uninit is paired through an
RAII guard and COM objects are released before `CoUninitialize`; the worker
thread owns a cloned `AppHandle` and the gate permit, so dropping the thread
handle is safe and the gate stays closed until the worker ends; the Shell-allocated path string is
always freed with `CoTaskMemFree`; handles never leave Rust; relative and NUL
paths are rejected; only metadata is read; the frontend has no command that
accepts a file path; detection state is updated for every finished detection,
including failures.

Frontend unit tests (Vitest, `npm run test`):

- `src/services/format.test.ts`: byte size formatting used by the detection card.
- Existing `src/services/shortcut.test.ts` tests stay in place.

These tests do **not** prove real Explorer compatibility. Real Explorer
interaction is verified with the manual procedure below. A fake provider test
covers the pipeline behavior; the manual procedure covers Windows itself.

## 11. Manual testing procedure

Use a Windows 10 or Windows 11 computer with a normal desktop session. Prepare
a test folder with a few files of different types and a subfolder, for example:

```
%TEMP%\convertit-phase2-test\
├── photo.png
├── document.pdf
├── report.docx
├── notes.txt
├── archive.zip
├── subfolder\
└── (optional) 40 small files for a large-selection test
```

1. Build and start ConvertIt (`npm run tauri build`, then run the installed app
   or `src-tauri/target/release/convertit.exe`). Close any existing ConvertIt
   instance first.
2. **Single file.** Open the test folder in File Explorer. Click `photo.png`.
   Press the ConvertIt shortcut (default `Ctrl + Win + Alt + Space`).
   Expected: the File detection card shows status **Success**, selected files
   **1**, name `photo.png`, full path, size about 2.4 MB, type **Image**,
   extension `.png`, MIME `image/png`, and "File". The test window shows
   "1 item: photo.png".
3. **Multiple files.** Select `photo.png`, `document.pdf` and `report.docx`
   (Ctrl+click or Shift+click). Press the shortcut.
   Expected: status **Success**, selected files **3**, each item shows its own
   name, path, size and category (Image, PDF, Document).
4. **Mixed folder and file.** Select `subfolder` and `notes.txt`. Press the
   shortcut.
   Expected: status **Success**, `subfolder` shows "Folder", type **Folder**,
   size "—"; `notes.txt` shows "File", type **Text**, size in bytes.
5. **Empty selection.** Click an empty area of the folder so nothing is
   selected. Press the shortcut.
   Expected: status **Empty selection**, selected files **0**, the empty
   selection message is shown.
6. **Another application is active.** Click a different window (for example
   Notepad or a browser) while Explorer still has files selected in the
   background. Press the shortcut.
   Expected: status **No Explorer window**, selected files **0**, and the
   previous Explorer selection is **not** shown.
7. **Multiple Explorer windows.** Open two Explorer windows on two different
   folders with different selections. Make window B active (click its title
   bar) and press the shortcut.
   Expected: the result contains the selection of window B only. Repeat with
   window A active and check that only window A's selection is returned.
8. **Windows 11 tabs.** Open one Explorer window with two tabs on different
   folders with different selections. Select files in tab 1, switch to tab 2
   and select different files, then press the shortcut.
   Expected: the result contains the selection of the active tab (tab 2) only.
   Treat this as a Windows 11 test; Windows 10 Explorer has no tabs.
9. **Deleted file.** Select a file in Explorer, then delete it with Shift+Delete
   and confirm. Press the shortcut before the view refreshes, or use a second
   Explorer window where the file is already deleted.
   Expected: status **Partial failure** (or **Failed** when it was the only
   item) with "The file no longer exists." and the other selected items still
   listed.
10. **Large selection.** Select 40 or more files (Ctrl+A) and press the
    shortcut. Expected: all items are listed and the UI stays responsive while
    the result is built.
11. **Files on another drive or a network path.** Repeat test 3 with files on a
    second drive if available, and with a mapped network folder if available.
    Expected: same behavior; an unreachable network file shows an unreadable
    item instead of crashing.
12. **Explorer closing during retrieval.** With a large selection, press the
    shortcut and immediately close the Explorer window. Expected: a meaningful
    error (no crash, no wrong selection from another window).
13. **Repeated shortcut presses.** Press the shortcut several times quickly.
    Expected: no crash and no duplicate work. A press during a running
    detection is ignored; a later press starts a new detection.
14. **Existing Phase 1 behavior.** Check the tray icon and menu, close-to-tray,
    start at Windows sign-in, shortcut recording and shortcut reset on the
    dashboard, and single-instance behavior. All should still work.

Document the Windows version, build and results of each step in the delivery
report when testing on a new machine.

### Test record (this machine)

Environment: Microsoft Windows, version 10.0.26300 (DisplayVersion 26H2,
ProductName string "Windows 10 Home Single Language"; Explorer has Windows 11
tabs), 64-bit. Release build made with `npm run tauri build`; the app was
launched with a remote-debugging WebView2 port and results were read back with
`get_last_detection` and the dashboard UI.

| Step | What was done | Result |
| --- | --- | --- |
| Empty selection | New Explorer window, nothing selected, shortcut pressed | `emptySelection`, 0 items |
| Single file | `photo.png` selected | `success`, 1 item, 2,500,000 bytes, category image, `image/png` |
| Multiple files | `photo.png`, `document.pdf`, `report.docx` (Ctrl+click) | `success`, 3 items, categories image / pdf / document, own sizes and MIME types |
| Folder + files | `subfolder`, `notes.txt`, `report.docx` | `success`, 3 items; `subfolder` is a folder with no size, the two files have sizes |
| Non-Explorer foreground | ConvertIt itself in front, Explorer had a selection in the background | `noExplorer`, 0 items, no old selection |
| Two Explorer windows | Window C (no selection) brought to front while window A had a selection | `emptySelection` from window C only |
| Windows 11 tabs | One window, two tabs `tab-a` and `tab-b`, different files selected in each tab | Result followed the active tab in both directions (`alpha.txt` then `beta.txt`), never the inactive tab |
| Large selection | Ctrl+A in the test folder (48 items, later 49) | `success`, all items listed, folders marked, UI stayed responsive, test-window line "49 items: subfolder, tab-a, tab-b +46 more" |
| Repeated shortcut presses | Shortcut pressed twice in a row | No crash; latest result correct |
| Dashboard and test window UI | Checked window tree and screenshot | Card shows Success, selected count, per-item path / type / size, footer "Phase 2 Explorer detection"; test window shows the summary line |
| Deleted file (step 9) | Selected two files, deleted one from outside Explorer, pressed the shortcut | Not reproduced live: Explorer refreshed and cleared the selection, so the result was `emptySelection`. The `partialFailure` path is covered by unit tests only. |
| Explorer closing during retrieval (step 12) | Not run live | Not verified on this machine |
| Another drive / network path (step 11) | Not run live | Not verified on this machine |
| Phase 1 regression (step 14) | Shortcut registration, tray and app startup were observed active (status card: Shortcut active / Registration Active / System tray Running); full shortcut recording, reset and autostart flows were not re-run in that round | Partly verified |

The log file contained no warning or error from the new detection runs (the only
warning present was from the earlier `FindWindowSW` experiment before the final
build).

### Test record, Phase 2.1 review round (same machine, new release build)

Build with the review fixes; the app was started with a WebView2 remote
debugging port and results were read with `get_last_detection`, the dashboard
DOM and desktop screenshots.

| Check | What was done | Result |
| --- | --- | --- |
| Basic detection after fixes | Selected `alpha.txt` in an Explorer window and pressed the shortcut | `success`, 1 item, `C:\\...\\c\\alpha.txt`, 1 byte, `text/plain` |
| Large selection | Ctrl+A on 150 files, then shortcut | `success`, 150 items, 150 available; dashboard showed 100 rows and the note "Showing the first 100 of 150 items." |
| Windows 11 tabs | Not re-run after the active-tab change (visible tab child preferred, z-order fallback) | Not re-run live in this round; the earlier round verified two tabs in both directions with the z-order method. The new check keeps the same result when all tab windows report visible. |
| Another drive | Opened `D:\\convertit-p21`, selected `second.csv`, pressed the shortcut | `success`, path `D:\\convertit-p21\\second.csv`, 12 bytes, category spreadsheet, `text/csv` |
| Multiple shortcut presses | Five shortcut presses 60 ms apart while Explorer had 150 files selected | No crash, no overlapping work. Because the always-on-top test window takes focus after the first press, the later presses saw a non-Explorer foreground and the last result was `noExplorer` (correct for that foreground; it overwrote the earlier success). |
| Non-Explorer foreground | Shortcut pressed while another application (and earlier while the test window) was in front, with Explorer selection in the background | `noExplorer`, 0 items, no old selection |
| Explorer closing during detection | Ctrl+A on 150 files, shortcut, then clicked the Explorer close button in the same input batch | Detection finished first (`success`, 150 items) before the window closed. The close-during-read race was not hit live; `ExplorerClosed` is covered by unit tests only. |
| Explorer restart | Killed and restarted `explorer.exe` while ConvertIt kept running; opened a new folder, selected `notes.txt`, pressed the shortcut | ConvertIt stayed alive; new window handle detected `notes.txt` correctly (`success`, 5 bytes). No stale handle problem. |
| Deleted file | Not repeated; same Explorer refresh limitation as above | Not verified live (unit tests only) |
| Inaccessible file (permission denied) | Tried `icacls /deny` on a test file and its folder for the current user; `fs::metadata` and `stat` still succeeded because the user is the owner and has traverse privilege | Not reproduced live. "Access is denied." is covered by the error-mapping code and unit tests only. |
| Network location | No accessible SMB share was available without administrator rights | Not verified live. UNC path validation is covered by a unit test. |
| Shortcut customization | `update_shortcut` with `Ctrl+Shift+K` via the real app command | Registered (`Control+Shift+KeyK`, registered true), `settings.json` updated. An invalid shortcut (`Ctrl+Shift`) was rejected with the readable error. |
| Shortcut reset | `update_shortcut` with the default accelerator | Back to `Control+Super+Alt+Space`, registered true, `settings.json` updated. |
| Autostart | `update_settings` with `launchAtStartup: true`, then `false` | The Windows `Run` key entry `ConvertIt` was created, then removed. `settings.json` matched. State restored to off. |
| Close-to-tray | Closed the main window with Alt+F4 while close-to-tray was on | Main window hidden, ConvertIt process still running, test window still shown. |
| Reopen + single instance | Started a second `convertit.exe` while the main window was hidden | Second process exited (code 0); the running instance showed its main window again. |
| Tray menu click | Not done in this round; the tray icon was observed as running in the status card | Not verified live this round |

No new warning or error was written to the log during these runs.

## 12. Known limitations

- Only File Explorer folder windows (`CabinetWClass`, `ExploreWClass`) are
  supported. The Desktop, "This PC" as a root view of the desktop, Open/Save
  dialogs, and third-party file managers are not supported and return
  `noExplorer`.
- Virtual items without a file-system path (for example "This PC",
  "Recycle Bin" contents in some views, libraries, or search results that are
  not backed by a path) are counted in `skippedCount` and do not appear with a
  path.
- Symbolic links and junctions are followed through `metadata`. A broken link
  is reported as "The file no longer exists."
- Windows 10 and Windows 11 are supported. Tabs exist only in Windows 11
  Explorer. Windows 8.1 and older are not supported.
- Active tab on Windows 11 is found from the visible `ShellTabWindowClass`
  child of the frame, with child z-order as a fallback. This is based on the
  tested build; a future Explorer change could break it. If several Shell
  Windows entries exist and no tab child matches an entry, detection returns
  `failed`; it does not read an arbitrary tab.
- Closing an Explorer window or restarting Explorer in the few milliseconds
  while a detection runs was not reproduced live; detection finished before the
  close click landed. The `ExplorerClosed` path is covered by unit tests.
- An access-denied file could not be produced live with a non-admin test
  account (the owner can still read metadata). Network shares were not
  available for a live UNC test.
- If a selected file is deleted outside Explorer, Explorer usually refreshes
  and clears its selection first, so ConvertIt then reports `emptySelection`.
  A stale selection that still holds a missing path gives `partialFailure`.
- `IShellWindows::FindWindowSW(SWC_BROWSER)` is not usable on the tested build
  (returns S_OK with a null result), so the window is found by enumeration.
- The MIME table is a small built-in list for common file types. Other
  extensions show no MIME type (category "Other").
- The frontend card is a temporary test interface. It shows the last detection
  only. It does not perform file operations.
- No conversion operations are implemented in Phase 2.

## 13. Next milestone

Phase 3 (proposed): replace the temporary test window and detection card with
the radial menu and wire the detected files into the first real file
operations. Before that, the selection model is ready for operation filtering
by `category`, `extension` and `isDirectory`.
