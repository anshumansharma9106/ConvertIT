use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::{events, settings, window, AppState};

/// State of the global shortcut, sent to the frontend.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutInfo {
    /// Canonical accelerator in Tauri syntax, for example `Control+Super+Alt+Space`.
    pub accelerator: String,
    /// Human-readable form, for example `Ctrl + Win + Alt + Space`.
    pub display: String,
    /// True when Windows accepted the shortcut and it is listening.
    pub registered: bool,
    /// Reason why registration failed, when `registered` is false.
    pub error: Option<String>,
}

/// Payload of the `shortcut-triggered` event.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutTriggered {
    pub display: String,
}

/// Register the stored shortcut at startup. Never fails: errors are reported in the state.
pub fn register_initial(app: &AppHandle, stored: &str) -> ShortcutInfo {
    let (accelerator, display) = match canonicalize(stored).or_else(|_| canonicalize(settings::DEFAULT_SHORTCUT)) {
        Ok(value) => value,
        Err(error) => {
            // The default shortcut is a constant, so this branch is not reachable in practice.
            return ShortcutInfo {
                accelerator: settings::DEFAULT_SHORTCUT.to_string(),
                display: settings::DEFAULT_SHORTCUT.to_string(),
                registered: false,
                error: Some(error),
            };
        }
    };

    match register(app, &accelerator) {
        Ok(()) => ShortcutInfo {
            accelerator,
            display,
            registered: true,
            error: None,
        },
        Err(error) => {
            eprintln!("[convertit] could not register the shortcut at startup: {error}");
            ShortcutInfo {
                accelerator,
                display,
                registered: false,
                error: Some(error),
            }
        }
    }
}

/// Replace the current shortcut with `requested`.
///
/// The old registration is removed first, so the same shortcut is never registered twice.
/// When the new shortcut fails, the previous shortcut is registered again.
pub fn apply(
    app: &AppHandle,
    current: &ShortcutInfo,
    requested: &str,
) -> Result<ShortcutInfo, String> {
    let (accelerator, display) = canonicalize(requested)?;

    // Same shortcut already active: do not register it again.
    if current.registered && current.accelerator == accelerator {
        return Ok(current.clone());
    }

    // Remove every existing registration of this app before adding the new one.
    if let Err(error) = app.global_shortcut().unregister_all() {
        eprintln!("[convertit] could not clear the old shortcut: {error}");
    }

    match register(app, &accelerator) {
        Ok(()) => Ok(ShortcutInfo {
            accelerator,
            display,
            registered: true,
            error: None,
        }),
        Err(error) => {
            if current.registered {
                if let Err(restore_error) = register(app, &current.accelerator) {
                    eprintln!("[convertit] could not restore the previous shortcut: {restore_error}");
                }
            }
            Err(error)
        }
    }
}

fn register(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let shortcut = accelerator.parse::<Shortcut>().map_err(|error| {
        eprintln!("[convertit] shortcut parse error for \"{accelerator}\": {error:?}");
        format!("The shortcut \"{}\" is not valid.", format_display(accelerator))
    })?;

    app.global_shortcut()
        .on_shortcut(shortcut, on_shortcut_pressed)
        .map_err(|error| {
            eprintln!("[convertit] shortcut registration error: {error}");
            format!(
                "Windows did not accept this shortcut. Another application may already use it. ({error})"
            )
        })
}

/// Runs on every press and release of the registered shortcut, from any application.
fn on_shortcut_pressed(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }

    if let Err(error) = window::show_test_window(app) {
        eprintln!("[convertit] could not open the test window: {error}");
    }

    let display = app
        .state::<AppState>()
        .shortcut
        .lock()
        .map(|info| info.display.clone())
        .unwrap_or_default();
    let _ = app.emit(events::SHORTCUT_TRIGGERED, ShortcutTriggered { display });
}

/// Validate and normalize an accelerator.
///
/// Accepts friendly input such as `Ctrl+Win+Alt+Space` or `Control+Super+Alt+Space`
/// and returns `(accelerator, display)`, for example
/// `("Control+Super+Alt+Space", "Ctrl + Win + Alt + Space")`.
pub fn canonicalize(raw: &str) -> Result<(String, String), String> {
    let tokens: Vec<&str> = raw
        .split('+')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return Err("The shortcut is empty.".to_string());
    }

    let (mut ctrl, mut sup, mut alt, mut shift) = (false, false, false, false);
    let mut key: Option<String> = None;

    for token in tokens {
        let lower = token.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => ctrl = true,
            "win" | "super" | "meta" | "cmd" | "command" => sup = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            _ => {
                if key.is_some() {
                    return Err(format!(
                        "The shortcut \"{raw}\" has more than one key. Use modifiers plus one key."
                    ));
                }
                key = Some(normalize_key(token)?);
            }
        }
    }

    let key = key.ok_or_else(|| "The shortcut needs a key, for example Space or K.".to_string())?;
    if !(ctrl || alt || sup) {
        return Err("Add Ctrl, Alt or Win to the shortcut.".to_string());
    }

    let mut accelerator_parts: Vec<&str> = Vec::with_capacity(5);
    let mut display_parts: Vec<String> = Vec::with_capacity(5);
    if ctrl {
        accelerator_parts.push("Control");
        display_parts.push("Ctrl".to_string());
    }
    if sup {
        accelerator_parts.push("Super");
        display_parts.push("Win".to_string());
    }
    if alt {
        accelerator_parts.push("Alt");
        display_parts.push("Alt".to_string());
    }
    if shift {
        accelerator_parts.push("Shift");
        display_parts.push("Shift".to_string());
    }
    accelerator_parts.push(&key);
    display_parts.push(key_label(&key));

    Ok((accelerator_parts.join("+"), display_parts.join(" + ")))
}

fn format_display(accelerator: &str) -> String {
    canonicalize(accelerator)
        .map(|(_, display)| display)
        .unwrap_or_else(|_| accelerator.to_string())
}

/// Map one key token to its canonical keyboard code (for example `K` -> `KeyK`).
fn normalize_key(token: &str) -> Result<String, String> {
    let lower = token.to_ascii_lowercase();

    let named = match lower.as_str() {
        "space" | "spacebar" => Some("Space"),
        "enter" | "return" => Some("Enter"),
        "esc" | "escape" => Some("Escape"),
        "tab" => Some("Tab"),
        "backspace" => Some("Backspace"),
        "delete" | "del" => Some("Delete"),
        "insert" | "ins" => Some("Insert"),
        "home" => Some("Home"),
        "end" => Some("End"),
        "pageup" | "pgup" | "page up" => Some("PageUp"),
        "pagedown" | "pgdn" | "page down" => Some("PageDown"),
        "up" | "arrowup" => Some("ArrowUp"),
        "down" | "arrowdown" => Some("ArrowDown"),
        "left" | "arrowleft" => Some("ArrowLeft"),
        "right" | "arrowright" => Some("ArrowRight"),
        "minus" | "-" => Some("Minus"),
        "equal" | "=" => Some("Equal"),
        "comma" | "," => Some("Comma"),
        "period" | "." => Some("Period"),
        "slash" | "/" => Some("Slash"),
        "backslash" | "\\" => Some("Backslash"),
        "semicolon" | ";" => Some("Semicolon"),
        "quote" | "'" => Some("Quote"),
        "backquote" | "`" => Some("Backquote"),
        "bracketleft" | "[" => Some("BracketLeft"),
        "bracketright" | "]" => Some("BracketRight"),
        _ => None,
    };
    if let Some(code) = named {
        return Ok(code.to_string());
    }

    let chars: Vec<char> = token.chars().collect();
    if chars.len() == 1 {
        let c = chars[0];
        if c.is_ascii_alphabetic() {
            return Ok(format!("Key{}", c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Ok(format!("Digit{c}"));
        }
    }

    if lower.len() == 4 && lower.starts_with("key") {
        let c = lower.as_bytes()[3] as char;
        if c.is_ascii_alphabetic() {
            return Ok(format!("Key{}", c.to_ascii_uppercase()));
        }
    }
    if lower.len() == 6 && lower.starts_with("digit") {
        let c = lower.as_bytes()[5] as char;
        if c.is_ascii_digit() {
            return Ok(format!("Digit{c}"));
        }
    }
    if let Some(number) = lower.strip_prefix('f') {
        if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(value) = number.parse::<u8>() {
                if (1..=24).contains(&value) {
                    return Ok(format!("F{value}"));
                }
            }
        }
    }

    Err(format!(
        "The key \"{token}\" is not supported. Use a letter, number, F1 to F24 or a common symbol."
    ))
}

/// Short label for a key code, used in the display form.
fn key_label(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("Key") {
        if rest.len() == 1 {
            return rest.to_string();
        }
    }
    if let Some(rest) = key.strip_prefix("Digit") {
        if rest.len() == 1 {
            return rest.to_string();
        }
    }
    let label = match key {
        "Escape" => "Esc",
        "Delete" => "Del",
        "Insert" => "Ins",
        "PageUp" => "Page Up",
        "PageDown" => "Page Down",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "Minus" => "-",
        "Equal" => "=",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Backquote" => "`",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        other => other,
    };
    label.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcut_is_canonical() {
        let (accelerator, display) = canonicalize("ctrl + win + Alt + Space").unwrap();
        assert_eq!(accelerator, "Control+Super+Alt+Space");
        assert_eq!(display, "Ctrl + Win + Alt + Space");
        assert_eq!(accelerator, settings::DEFAULT_SHORTCUT);
    }

    #[test]
    fn key_codes_are_normalized() {
        assert_eq!(
            canonicalize("Control+Shift+KeyK").unwrap().1,
            "Ctrl + Shift + K"
        );
        assert_eq!(canonicalize("Ctrl+Alt+digit1").unwrap().0, "Control+Alt+Digit1");
        assert_eq!(canonicalize("Win+F5").unwrap().1, "Win + F5");
        assert_eq!(canonicalize("Ctrl+Shift+[").unwrap().0, "Control+Shift+BracketLeft");
    }

    #[test]
    fn invalid_shortcuts_are_rejected() {
        assert!(canonicalize("").is_err());
        assert!(canonicalize("Ctrl+Shift").is_err()); // no key
        assert!(canonicalize("K").is_err()); // no modifier
        assert!(canonicalize("Shift+K").is_err()); // Shift alone is too weak
        assert!(canonicalize("Ctrl+K+J").is_err()); // two keys
        assert!(canonicalize("Ctrl+Numpad0").is_err()); // unsupported key
    }
}
