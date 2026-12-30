import { useCallback, useEffect, useState } from "react";
import { acceleratorFromEvent } from "../services/shortcut";

interface ShortcutRecorderOptions {
  /** Called with a valid accelerator when the user presses a supported combination. */
  onCapture: (accelerator: string) => void;
  /** Called when the user presses Esc without modifiers. */
  onCancel: () => void;
}

/**
 * Listen for the next key combination while `active` is true.
 * Escape cancels. A modifier key alone keeps the recorder waiting.
 */
export function useShortcutRecorder({ onCapture, onCancel }: ShortcutRecorderOptions, active: boolean) {
  const [candidate, setCandidate] = useState<string | null>(null);
  const [hint, setHint] = useState<string | null>(null);

  const reset = useCallback(() => {
    setCandidate(null);
    setHint(null);
  }, []);

  useEffect(() => {
    if (!active) return;

    // Once a valid combination is captured, extra events (for example key releases or IME
    // events) must not replace the guidance for the captured combination.
    let captured = false;

    const handleKeyDown = (event: KeyboardEvent) => {
      // Keep the keystroke away from the page while recording.
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat) return;

      const result = acceleratorFromEvent(event);
      switch (result.status) {
        case "pending":
          if (!captured) setHint("Hold Ctrl, Alt or Win, then press another key.");
          break;
        case "cancel":
          reset();
          onCancel();
          break;
        case "invalid":
          if (!captured) setHint(result.message);
          break;
        case "ok":
          captured = true;
          setCandidate(result.accelerator);
          setHint(null);
          onCapture(result.accelerator);
          break;
      }
    };

    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [active, onCancel, onCapture, reset]);

  return { candidate, hint, reset };
}
