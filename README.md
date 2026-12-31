# ConvertIt

ConvertIt is an offline-first file utility for Windows 11. It runs in the system tray, listens for a global keyboard shortcut, and opens from any application.

The app is in Phase 2. Phase 1 is the desktop foundation: tray app, global shortcut, test window, settings and startup behaviour. Phase 2 adds selected-file detection from Windows File Explorer. File conversion features do not exist yet.

## Current features (Phase 1)

- Global shortcut to open the test window from any application. Default: `Ctrl + Win + Alt + Space`.
- Test window that shows the active shortcut. It is frameless, transparent and always on top. Phase 3 replaces it with the radial menu.
- Record a new shortcut in the settings, or reset to the default. ConvertIt validates the shortcut and checks that Windows accepts it.
- System tray icon with **Open ConvertIt**, **Settings** and **Exit ConvertIt**. Left click opens the dashboard.
- Close-to-tray option. When it is on, the close button hides the window and the app keeps running in the tray. When it is off, the close button stops the app.
- Optional start at Windows sign-in. The app starts hidden in the tray with `--minimized`.
- Single-instance guard. A second launch shows and focuses the running app.
- Settings stored locally as JSON.
- No network calls, no telemetry, no accounts, no uploads.

## Phase 2: Explorer selected-file detection

When File Explorer is the foreground window and you press the shortcut, ConvertIt reads the items that are selected in the active Explorer window and shows them in a temporary **File detection** card on the dashboard and as one short line in the test window.

- Uses Windows Shell COM in Rust (`IShellWindows` enumeration, the active tab's `IFolderView2` view, `IShellItemArray`). No UI automation, no clipboard changes, no key simulation.
- Detection runs on a worker thread with its own single-threaded COM apartment. Window handles and COM objects never leave Rust.
- Reads only the Explorer window that was in the foreground at shortcut press time. With another app in front, the result is `noExplorer` and no old selection is shown.
- Supports single files, multi-selection, folders, Windows 11 tabs (only the active tab is read) and large selections. Selected items without a file path (for example "This PC") are counted as skipped.
- The active tab is the visible `ShellTabWindowClass` child of the Explorer frame (z-order as fallback). If several tabs exist and the active tab cannot be matched with certainty, the result is `failed` instead of a stale selection from an inactive tab.
- A worker panic or failure gives a `failed` result; an old successful result is never kept. The dashboard card shows the first 100 items of very large selections and a note with the total.
- Paths are validated in Rust and read with metadata only. Files are never modified. No network calls.
- This card is a temporary test interface. The radial menu and conversion operations come in later phases.

See [`docs/PHASE2.md`](docs/PHASE2.md) for the technical design, error table, limits, review fixes and the manual test procedure.

## Project architecture

```
.
├── index.html                 HTML entry point
├── package.json               Frontend scripts and dependencies
├── vite.config.ts             Vite config (127.0.0.1:1420)
├── src/                       React + TypeScript frontend
│   ├── pages/                 Dashboard and TestWindow pages
│   ├── components/            UI components
│   ├── hooks/                 Status loading and shortcut recorder hooks
│   ├── services/              Tauri bridge, shortcut parsing, error text
│   └── types/                 Shared TypeScript types
└── src-tauri/                 Rust backend (Tauri 2)
    ├── tauri.conf.json        App config, CSP, NSIS bundle config
    ├── capabilities/          Tauri permissions for the windows
    └── src/
        ├── main.rs            Windows GUI entry point
        ├── lib.rs             App setup, plugins, window lifecycle
        ├── commands.rs        Tauri commands and settings transaction
        ├── shortcut.rs        Global shortcut registration and rollback
        ├── settings.rs        Atomic settings file load and save
        ├── window.rs          Main window and test window management
        ├── tray.rs            Tray icon and menu
        ├── logging.rs         Local log file for errors and warnings
        └── detection/         Phase 2 selected-file detection
            ├── mod.rs         Worker thread, gate, result store, event emit
            ├── model.rs       Result model, categories, MIME table, path checks
            ├── pipeline.rs    Foreground target, provider trait, gate logic
            └── explorer.rs    Windows Shell COM access (Windows only)
```

How the parts work together:

- The frontend calls Rust commands through Tauri `invoke`: `get_status`, `update_shortcut`, `update_settings`, `close_test_window`, `get_last_detection`.
- Rust sends events to the frontend: `shortcut-triggered`, `shortcut-changed`, `navigate`, `selection-detected`.
- On each shortcut press, Rust records the foreground window before showing the test window, then reads the Explorer selection on a worker thread and emits `selection-detected`.
- Shortcut and startup changes are transactions. If saving settings fails, ConvertIt rolls back the change.
- Settings are written to a temporary file and then renamed over `settings.json`, so a crash does not leave a partial file.
- Fatal startup errors are written to the log file and shown in a Windows message box.

## Requirements

- Windows 11 (64-bit)
- Node.js 20 or newer and npm
- Rust stable with Cargo (1.77.2 or newer)
- Tauri 2 prerequisites for Windows: Microsoft C++ Build Tools and the WebView2 Runtime. Windows 11 includes WebView2 by default.
- No global Tauri CLI is needed. The project uses the local `@tauri-apps/cli` package.

## Development setup

```bash
npm install
npm run tauri dev
```

`npm run tauri dev` starts the Vite dev server on `http://127.0.0.1:1420` and the Tauri app. If `cargo` is not on your `PATH`, add it first on Git Bash:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
npm run tauri dev
```

Useful frontend-only commands:

```bash
npm run dev       # Vite dev server only
npm run test      # Frontend unit tests (Vitest)
```

Useful Rust commands (run in `src-tauri/`):

```bash
cargo check
cargo test --lib
```

## Build instructions

```bash
export PATH="$HOME/.cargo/bin:$PATH"
npm run tauri build
```

The NSIS installer is written to:

```
src-tauri/target/release/bundle/nsis/ConvertIt_0.1.0_x64-setup.exe
```

The installer uses `currentUser` mode, so it does not need administrator rights. It embeds the WebView2 bootstrapper and checks for the WebView2 Runtime during install. On Windows 11 the runtime is usually already present, so the installer does not need the internet. If the runtime is missing, the bootstrapper downloads it from Microsoft during install. The installed app itself never needs the internet.

## Default shortcut

`Ctrl + Win + Alt + Space` (canonical form: `Control+Super+Alt+Space`).

You can record a different shortcut on the dashboard. The shortcut needs Ctrl, Alt or Win plus one key: a letter, a number, F1 to F24, or a common symbol.

## Settings location

```
%APPDATA%\com.convertit.app\settings.json
```

The file contains:

- `shortcut`: the saved accelerator
- `closeToTray`: hide the window to the tray on close
- `launchAtStartup`: start with Windows

Startup registration uses the Windows current-user `Run` registry entry, managed by `tauri-plugin-autostart`.

## Logs

```
%LOCALAPPDATA%\com.convertit.app\logs\convertit.log
```

ConvertIt writes startup errors, shortcut registration problems and rollback failures here. The log rotates to `convertit.log.old` when it passes 1 MB.

## Privacy and offline-first approach

- ConvertIt does not upload files. It does not use a backend server, a database or cloud services.
- There is no telemetry, analytics or crash reporting.
- The frontend makes no network requests. The Content Security Policy blocks connections except Tauri's local IPC. The development WebSocket exception exists only in `devCsp` and is not in the production policy.
- All settings and logs stay on the local computer.
- The installer can download the WebView2 Runtime from Microsoft only when the runtime is missing. This is the only possible network use, and it happens only at install time on machines without WebView2.

## Security notes

- Production Content Security Policy allows only local assets and Tauri IPC.
- `freezePrototype` is enabled in `tauri.conf.json` to harden the WebView.
- Tauri capabilities are minimal: `core:default` and window dragging for the `main` and `test` windows. No shell, filesystem or HTTP plugin permissions are granted.

## Tests

Backend tests (Rust):

- Shortcut parsing, validation and canonical form.
- Shortcut replace and rollback, including the case where the previous shortcut was not registered.
- Settings save, load, invalid file fallback and atomic replacement.
- Settings and Windows startup transaction, including rollback on save failure.
- Startup flag sync, window close decisions, and config rules (CSP split, prototype freeze, WebView2 mode).
- Detection model: categories, MIME table, file and folder inspection, missing file, path validation, status cases, duplicate removal, camelCase JSON, Unicode names, UNC paths, very long paths, files without extension.
- Detection pipeline with a fake provider: other-app foreground, closed window, Shell error, empty selection, single file, mixed files, folder, deleted file, two windows, no fallback, repeated presses, gate release on panic, panicking provider gives `failed`, gate release after a failed attempt.

Frontend tests (Vitest):

- Shortcut capture from keyboard events, including modifier rules, Escape rules, ignored keys and unsupported keys.
- Accelerator formatting and keycap tokens.
- Byte size formatting used by the detection card.

Run all checks:

```bash
npx tsc --noEmit
npm run test
npm run build
cd src-tauri
cargo check
cargo test --lib
```

## Roadmap

- **Phase 1:** desktop foundation. Tray app, global shortcut, test window, settings, startup and reliability fixes. Complete.
- **Phase 2 (current):** Windows Explorer selected-file detection. Implemented, reviewed (Phase 2.1) and tested on Windows 10/11. Conversion operations are not implemented yet.
- **Phase 3:** planned. The radial menu replaces the test window and the detection card. Not implemented yet.

## Repository status

- App identifier: `com.convertit.app`
- Product name: `ConvertIt`
- Version: `0.1.0`
