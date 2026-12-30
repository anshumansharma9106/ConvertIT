# ConvertIt

ConvertIt is an offline-first file utility for Windows 11. It runs in the system tray, listens for a global keyboard shortcut, and opens from any application.

The app is in Phase 1. Phase 1 is the desktop foundation: tray app, global shortcut, test window, settings and startup behaviour. File conversion features do not exist yet.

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
        └── logging.rs         Local log file for errors and warnings
```

How the parts work together:

- The frontend calls Rust commands through Tauri `invoke`: `get_status`, `update_shortcut`, `update_settings`, `close_test_window`.
- Rust sends events to the frontend: `shortcut-triggered`, `shortcut-changed`, `navigate`.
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

Frontend tests (Vitest):

- Shortcut capture from keyboard events, including modifier rules, Escape rules, ignored keys and unsupported keys.
- Accelerator formatting and keycap tokens.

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

- **Phase 1 (current):** desktop foundation. Tray app, global shortcut, test window, settings, startup and reliability fixes. Complete.
- **Phase 2:** planned. File selection and file operations are not implemented yet.
- **Phase 3:** planned. The radial menu and File Explorer integration replace the test window. Not implemented yet.

Nothing in Phase 2 or later exists in this repository today.

## Repository status

- App identifier: `com.convertit.app`
- Product name: `ConvertIt`
- Version: `0.1.0`
