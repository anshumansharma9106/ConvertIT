import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppStatus, DetectionResult, NavigateTarget, ShortcutInfo, ShortcutTriggeredPayload } from "../types";

/** Event names. They must match the constants in src-tauri/src/lib.rs. */
const EVENTS = {
  shortcutTriggered: "shortcut-triggered",
  shortcutChanged: "shortcut-changed",
  navigate: "navigate",
  selectionDetected: "selection-detected",
} as const;

export function getStatus(): Promise<AppStatus> {
  return invoke<AppStatus>("get_status");
}

/** Register a new global shortcut. Rejects with a readable message on failure. */
export function updateShortcut(accelerator: string): Promise<AppStatus> {
  return invoke<AppStatus>("update_shortcut", { accelerator });
}

/** Save general settings and apply the startup flag in Windows. */
export function updateSettings(closeToTray: boolean, launchAtStartup: boolean): Promise<AppStatus> {
  return invoke<AppStatus>("update_settings", { closeToTray, launchAtStartup });
}

/** Close the temporary test window. */
export function closeTestWindow(): Promise<void> {
  return invoke<void>("close_test_window");
}

/** Result of the last file detection, or null before the first shortcut press. */
export function getLastDetection(): Promise<DetectionResult | null> {
  return invoke<DetectionResult | null>("get_last_detection");
}

/** Fires when a file detection from File Explorer finishes. */
export function onSelectionDetected(callback: (result: DetectionResult) => void): Promise<UnlistenFn> {
  return listen<DetectionResult>(EVENTS.selectionDetected, (event) => callback(event.payload));
}

/** Fires each time the global shortcut opens the test window. */
export function onShortcutTriggered(callback: (payload: ShortcutTriggeredPayload) => void): Promise<UnlistenFn> {
  return listen<ShortcutTriggeredPayload>(EVENTS.shortcutTriggered, (event) => callback(event.payload));
}

/** Fires when the shortcut is changed from any window. */
export function onShortcutChanged(callback: (info: ShortcutInfo) => void): Promise<UnlistenFn> {
  return listen<ShortcutInfo>(EVENTS.shortcutChanged, (event) => callback(event.payload));
}

/** Fires when the tray menu asks the main window to show a section. */
export function onNavigate(callback: (target: NavigateTarget) => void): Promise<UnlistenFn> {
  return listen<NavigateTarget>(EVENTS.navigate, (event) => callback(event.payload));
}
