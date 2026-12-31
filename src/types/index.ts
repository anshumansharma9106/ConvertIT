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

/** Overall outcome of one file detection from File Explorer. */
export type DetectionStatus = "success" | "emptySelection" | "partialFailure" | "failed" | "noExplorer";

/** Broad file group reported by the Rust backend. */
export type FileCategory =
  | "image"
  | "pdf"
  | "document"
  | "spreadsheet"
  | "presentation"
  | "video"
  | "audio"
  | "archive"
  | "text"
  | "code"
  | "executable"
  | "folder"
  | "other";

/** One selected item from File Explorer. */
export interface SelectedFile {
  /** Full path on disk. */
  path: string;
  name: string;
  extension: string | null;
  sizeBytes: number | null;
  category: FileCategory;
  mimeType: string | null;
  isDirectory: boolean;
  available: boolean;
  problem: string | null;
}

/** Structured result of one detection request from the Rust backend. */
export interface DetectionResult {
  status: DetectionStatus;
  itemCount: number;
  availableCount: number;
  unavailableCount: number;
  skippedCount: number;
  files: SelectedFile[];
  message: string;
  error: string | null;
}
