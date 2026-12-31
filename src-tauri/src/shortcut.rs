use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::{events, logging, settings, window, AppState};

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

/// The operating system shortcut list, as used by the backend.
/// Abstracted so the replace and rollback logic can be tested without Windows.
pub trait Registry {
    /// Remove every shortcut registration of this app.
    fn unregister_all(&self) -> Result<(), String>;
    /// Register one canonical accelerator.
    fn register(&self, accelerator: &str) -> Result<(), String>;
}

/// Real registry backed by the Tauri global-shortcut plugin.
struct TauriRegistry<'a> {
    app: &'a AppHandle,
}

impl Registry for TauriRegistry<'_> {
    fn unregister_all(&self) -> Result<(), String> {
        self.app
            .global_shortcut()
            .unregister_all()
            .map_err(|error| error.to_string())
    }

    fn register(&self, accelerator: &str) -> Result<(), String> {
        let shortcut = accelerator.parse::<Shortcut>().map_err(|error| {
            logging::warn(&format!(
                "shortcut parse error for \"{accelerator}\": {error:?}"
            ));
            format!("The shortcut \"{}\" is not valid.", format_display(accelerator))
        })?;

        self.app
            .global_shortcut()
            .on_shortcut(shortcut, on_shortcut_pressed)
            .map_err(|error| {
                logging::warn(&format!("shortcut registration error: {error}"));
                format!(
                    "Windows did not accept this shortcut. Another application may already use it. ({error})"
                )
            })
    }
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

    let registry = TauriRegistry { app };
    match registry.register(&accelerator) {
        Ok(()) => ShortcutInfo {
            accelerator,
            display,
            registered: true,
            error: None,
        },
        Err(error) => {
            logging::error(&format!(
                "could not register the shortcut at startup: {error}"
            ));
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
    let registry = TauriRegistry { app };
    apply_with(&registry, current, requested)
}

fn apply_with<R: Registry>(
    registry: &R,
    current: &ShortcutInfo,
    requested: &str,
) -> Result<ShortcutInfo, String> {
    let (accelerator, display) = canonicalize(requested)?;

    // Same shortcut already active: do not register it again.
    if current.registered && current.accelerator == accelerator {
        return Ok(current.clone());
    }

    // Remove every existing registration of this app before adding the new one.
    if let Err(error) = registry.unregister_all() {
        logging::warn(&format!("could not clear the old shortcut: {error}"));
    }

    match registry.register(&accelerator) {
        Ok(()) => Ok(ShortcutInfo {
            accelerator,
            display,
            registered: true,
            error: None,
        }),
        Err(error) => {
            if current.registered {
                if let Err(restore_error) = registry.register(&current.accelerator) {
                    logging::error(&format!(
                        "could not restore the previous shortcut: {restore_error}"
                    ));
                }
            }
            Err(error)
        }
    }
}

/// Undo a shortcut change after the settings could not be saved.
///
/// Always clear the new shortcut first. Then restore the previous shortcut when it
/// was registered before. When it was not registered, leave the list empty.
pub fn rollback_after_save_failure<R: Registry>(registry: &R, current: &ShortcutInfo) {
    if let Err(error) = registry.unregister_all() {
        logging::warn(&format!("could not clear the new shortcut: {error}"));
    }
    if current.registered {
        if let Err(error) = registry.register(&current.accelerator) {
            logging::error(&format!(
                "could not restore the previous shortcut: {error}"
            ));
        }
    }
}

/// Undo a shortcut change on the real operating system shortcut list.
pub fn rollback(app: &AppHandle, current: &ShortcutInfo) {
    let registry = TauriRegistry { app };
    rollback_after_save_failure(&registry, current);
}

/// Runs on every press and release of the registered shortcut, from any application.
fn on_shortcut_pressed(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }

    // Record the foreground window first, before the test window takes focus.
    // This keeps the Explorer window the user was working in.
    let foreground = crate::detection::capture_foreground();

    if let Err(error) = window::show_test_window(app) {
        logging::error(&format!("could not open the test window: {error}"));
    }

    let display = app
        .state::<AppState>()
        .shortcut
        .lock()
        .map(|info| info.display.clone())
        .unwrap_or_default();
    if let Err(error) = app.emit(events::SHORTCUT_TRIGGERED, ShortcutTriggered { display }) {
        logging::warn(&format!("could not send the shortcut-triggered event: {error}"));
    }

    // Read the Explorer selection on a worker thread, not on the UI thread.
    if !crate::detection::start_detection(app, foreground) {
        logging::warn("a detection is already running; the shortcut press was ignored");
    }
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
    use std::cell::{Cell, RefCell};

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
    fn modifiers_are_put_in_a_fixed_order() {
        assert_eq!(
            canonicalize("Shift+Alt+Super+Control+K").unwrap(),
            ("Control+Super+Alt+Shift+KeyK".to_string(), "Ctrl + Win + Alt + Shift + K".to_string())
        );
        assert_eq!(canonicalize("Meta+Option+Esc").unwrap().0, "Super+Alt+Escape");
        assert_eq!(canonicalize("Ctrl+Esc").unwrap().1, "Ctrl + Esc");
    }

    #[test]
    fn symbols_and_function_keys_are_accepted() {
        assert_eq!(canonicalize("Ctrl+\\").unwrap().0, "Control+Backslash");
        assert_eq!(canonicalize("Alt+F1").unwrap().0, "Alt+F1");
        assert_eq!(canonicalize("Alt+F24").unwrap().0, "Alt+F24");
        assert_eq!(canonicalize("Ctrl+pgup").unwrap().0, "Control+PageUp");
        assert_eq!(canonicalize("Ctrl+ArrowLeft").unwrap().1, "Ctrl + Left");
    }

    #[test]
    fn invalid_shortcuts_are_rejected() {
        assert!(canonicalize("").is_err());
        assert!(canonicalize("Ctrl+Shift").is_err()); // no key
        assert!(canonicalize("K").is_err()); // no modifier
        assert!(canonicalize("Shift+K").is_err()); // Shift alone is too weak
        assert!(canonicalize("Ctrl+K+J").is_err()); // two keys
        assert!(canonicalize("Ctrl+Numpad0").is_err()); // unsupported key
        assert!(canonicalize("Ctrl+F0").is_err()); // out of range
        assert!(canonicalize("Ctrl+F25").is_err()); // out of range
        assert!(canonicalize("Ctrl+Spacebar").is_ok());
        assert!(canonicalize("Ctrl+Escape").is_ok());
    }

    /// In-memory shortcut list that records calls and can fail selected registers.
    struct FakeRegistry {
        calls: RefCell<Vec<String>>,
        registered: RefCell<Vec<String>>,
        fail_register: RefCell<Vec<String>>,
        fail_unregister_all: Cell<bool>,
    }

    impl FakeRegistry {
        fn new() -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                registered: RefCell::new(Vec::new()),
                fail_register: RefCell::new(Vec::new()),
                fail_unregister_all: Cell::new(false),
            }
        }

        fn with_registered(accelerator: &str) -> Self {
            let registry = Self::new();
            registry.registered.borrow_mut().push(accelerator.to_string());
            registry
        }

        fn fail_register(&self, accelerator: &str) {
            self.fail_register.borrow_mut().push(accelerator.to_string());
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }

        fn registered(&self) -> Vec<String> {
            self.registered.borrow().clone()
        }
    }

    impl Registry for FakeRegistry {
        fn unregister_all(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("unregister_all".to_string());
            if self.fail_unregister_all.get() {
                return Err("clear failed".to_string());
            }
            self.registered.borrow_mut().clear();
            Ok(())
        }

        fn register(&self, accelerator: &str) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("register:{accelerator}"));
            if self.fail_register.borrow().iter().any(|item| item == accelerator) {
                return Err(format!("register failed: {accelerator}"));
            }
            self.registered.borrow_mut().push(accelerator.to_string());
            Ok(())
        }
    }

    fn info(accelerator: &str, registered: bool) -> ShortcutInfo {
        let (accelerator, display) = canonicalize(accelerator).unwrap();
        ShortcutInfo {
            accelerator,
            display,
            registered,
            error: if registered {
                None
            } else {
                Some("not active".to_string())
            },
        }
    }

    const OLD: &str = "Control+Super+Alt+Space";
    const NEW: &str = "Control+Shift+KeyK";

    #[test]
    fn apply_registers_the_new_shortcut_after_clearing_the_old_one() {
        let registry = FakeRegistry::with_registered(OLD);
        let current = info(OLD, true);

        let updated = apply_with(&registry, &current, "ctrl+shift+k").unwrap();

        assert_eq!(updated.accelerator, NEW);
        assert_eq!(updated.display, "Ctrl + Shift + K");
        assert!(updated.registered);
        assert_eq!(registry.registered(), vec![NEW.to_string()]);
        assert_eq!(
            registry.calls(),
            vec!["unregister_all".to_string(), format!("register:{NEW}")]
        );
    }

    #[test]
    fn apply_skips_a_shortcut_that_is_already_active() {
        let registry = FakeRegistry::with_registered(OLD);
        let current = info(OLD, true);

        let result = apply_with(&registry, &current, "Ctrl+Win+Alt+Space").unwrap();

        assert_eq!(result.accelerator, OLD);
        assert!(registry.calls().is_empty());
        assert_eq!(registry.registered(), vec![OLD.to_string()]);
    }

    #[test]
    fn apply_retries_when_the_same_shortcut_was_not_registered() {
        let registry = FakeRegistry::new();
        let current = info(OLD, false);

        let result = apply_with(&registry, &current, OLD).unwrap();

        assert!(result.registered);
        assert_eq!(registry.registered(), vec![OLD.to_string()]);
    }

    #[test]
    fn apply_restores_the_previous_shortcut_when_the_new_one_fails() {
        let registry = FakeRegistry::with_registered(OLD);
        registry.fail_register(NEW);
        let current = info(OLD, true);

        let result = apply_with(&registry, &current, NEW);

        assert!(result.is_err());
        assert_eq!(registry.registered(), vec![OLD.to_string()]);
        assert_eq!(
            registry.calls(),
            vec![
                "unregister_all".to_string(),
                format!("register:{NEW}"),
                format!("register:{OLD}"),
            ]
        );
    }

    #[test]
    fn apply_leaves_the_shortcut_list_empty_when_the_previous_one_was_not_registered() {
        let registry = FakeRegistry::new();
        registry.fail_register(NEW);
        let current = info(OLD, false);

        let result = apply_with(&registry, &current, NEW);

        assert!(result.is_err());
        assert!(registry.registered().is_empty());
    }

    #[test]
    fn apply_still_registers_when_clearing_the_old_list_fails() {
        let registry = FakeRegistry::new();
        registry.fail_unregister_all.set(true);
        let current = info(OLD, false);

        let result = apply_with(&registry, &current, NEW).unwrap();

        assert_eq!(result.accelerator, NEW);
        assert_eq!(registry.registered(), vec![NEW.to_string()]);
    }

    #[test]
    fn apply_rejects_an_invalid_shortcut_without_touching_the_registry() {
        let registry = FakeRegistry::with_registered(OLD);
        let current = info(OLD, true);

        assert!(apply_with(&registry, &current, "Ctrl+Shift").is_err());
        assert!(registry.calls().is_empty());
        assert_eq!(registry.registered(), vec![OLD.to_string()]);
    }

    #[test]
    fn rollback_restores_a_previous_shortcut_that_was_registered() {
        let registry = FakeRegistry::with_registered(NEW);
        let current = info(OLD, true);

        rollback_after_save_failure(&registry, &current);

        assert_eq!(registry.registered(), vec![OLD.to_string()]);
        assert_eq!(
            registry.calls(),
            vec!["unregister_all".to_string(), format!("register:{OLD}")]
        );
    }

    #[test]
    fn rollback_clears_the_new_shortcut_when_the_previous_one_was_not_registered() {
        let registry = FakeRegistry::with_registered(NEW);
        let current = info(OLD, false);

        rollback_after_save_failure(&registry, &current);

        assert!(registry.registered().is_empty());
        assert_eq!(registry.calls(), vec!["unregister_all".to_string()]);
    }
}
