/** State of the global shortcut, as reported by the Rust backend. */
export interface ShortcutInfo {
  /** Canonical accelerator in Tauri syntax, for example "Control+Super+Alt+Space". */
  accelerator: string;
  /** Human-readable form, for example "Ctrl + Win + Alt + Space". */
  display: string;
  /** True when Windows accepted the shortcut and it is listening. */
  registered: boolean;
  /** Reason why registration failed, when registered is false. */
  error: string | null;
}

export interface Settings {
  /** Canonical accelerator of the configured shortcut (persisted copy). */
  shortcut: string;
  /** Hide the main window to the tray when the close button is used. */
  closeToTray: boolean;
  /** Start ConvertIt when the user signs in to Windows. */
  launchAtStartup: boolean;
}

export interface AppInfo {
  name: string;
  version: string;
  tauriVersion: string;
  os: string;
}

export interface AppStatus {
  app: AppInfo;
  shortcut: ShortcutInfo;
  settings: Settings;
  defaultShortcut: string;
}

/** Payload of the "shortcut-triggered" event. */
export interface ShortcutTriggeredPayload {
  display: string;
}

export type NavigateTarget = "settings";
