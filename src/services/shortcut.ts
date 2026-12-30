/**
 * Keyboard shortcut helpers for the shortcut recorder.
 * The backend accepts the same Tauri accelerator syntax:
 * modifiers "Control", "Super", "Alt", "Shift" plus a keyboard code such as "KeyK", "Digit1", "Space".
 */

const MODIFIER_KEY_CODES = /^(Control|Shift|Alt|Meta|OS)(Left|Right)$/;
// Lock keys, the menu key and IME/process keys are not shortcut keys. "" and "Unidentified"
// arrive from input methods (for example IME composition) and must not end the recording.
const IGNORED_KEY_CODES = new Set([
  "CapsLock",
  "NumLock",
  "ScrollLock",
  "ContextMenu",
  "Fn",
  "FnLock",
  "",
  "Unidentified",
  "Process",
]);

const SUPPORTED_KEY_CODES =
  /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Space|Enter|Escape|Tab|Backspace|Delete|Insert|Home|End|PageUp|PageDown|Arrow(Up|Down|Left|Right)|Minus|Equal|Comma|Period|Slash|Backslash|Semicolon|Quote|BracketLeft|BracketRight|Backquote)$/;

export type CaptureResult =
  | { status: "pending" }
  | { status: "cancel" }
  | { status: "ok"; accelerator: string }
  | { status: "invalid"; message: string };

/** Turn one keydown event into an accelerator, or explain why it cannot be used. */
export function acceleratorFromEvent(event: KeyboardEvent): CaptureResult {
  const { code, ctrlKey, altKey, shiftKey, metaKey } = event;

  if (MODIFIER_KEY_CODES.test(code) || IGNORED_KEY_CODES.has(code) || event.key === "Process") {
    return { status: "pending" };
  }
  if (code === "Escape" && !ctrlKey && !altKey && !shiftKey && !metaKey) {
    return { status: "cancel" };
  }
  if (!SUPPORTED_KEY_CODES.test(code)) {
    return {
      status: "invalid",
      message: "This key is not supported. Use a letter, number, F1 to F24 or a common symbol.",
    };
  }
  if (!ctrlKey && !altKey && !metaKey) {
    return { status: "invalid", message: "Add Ctrl, Alt or Win to the shortcut." };
  }

  const modifiers: string[] = [];
  if (ctrlKey) modifiers.push("Control");
  if (metaKey) modifiers.push("Super");
  if (altKey) modifiers.push("Alt");
  if (shiftKey) modifiers.push("Shift");

  return { status: "ok", accelerator: [...modifiers, code].join("+") };
}

const MODIFIER_LABELS: Record<string, string> = {
  Control: "Ctrl",
  Super: "Win",
  Alt: "Alt",
  Shift: "Shift",
};

const KEY_LABELS: Record<string, string> = {
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Escape: "Esc",
  Backspace: "Backspace",
  Delete: "Del",
  Insert: "Ins",
  Home: "Home",
  End: "End",
  PageUp: "Page Up",
  PageDown: "Page Down",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Minus: "-",
  Equal: "=",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Backquote: "`",
};

export function formatKey(code: string): string {
  if (KEY_LABELS[code]) return KEY_LABELS[code];
  if (code.startsWith("Key") && code.length === 4) return code.slice(3);
  if (code.startsWith("Digit") && code.length === 6) return code.slice(5);
  return code;
}

/** "Control+Super+Alt+Space" -> "Ctrl + Win + Alt + Space" */
export function formatAccelerator(accelerator: string): string {
  return accelerator
    .split("+")
    .map((token) => token.trim())
    .filter((token) => token.length > 0)
    .map((token) => MODIFIER_LABELS[token] ?? formatKey(token))
    .join(" + ");
}

/** "Ctrl + Win + Alt + Space" -> tokens for keycap rendering. */
export function keycapTokens(accelerator: string): string[] {
  return formatAccelerator(accelerator).split(" + ");
}
