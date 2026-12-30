import { describe, expect, it } from "vitest";
import {
  acceleratorFromEvent,
  formatAccelerator,
  formatKey,
  keycapTokens,
  type CaptureResult,
} from "./shortcut";

type KeyOptions = {
  code?: string;
  key?: string;
  ctrlKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
  metaKey?: boolean;
};

function press(options: KeyOptions): CaptureResult {
  const event = {
    code: "KeyK",
    key: "k",
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...options,
  } as KeyboardEvent;
  return acceleratorFromEvent(event);
}

describe("acceleratorFromEvent", () => {
  it("builds a canonical accelerator with modifiers in a fixed order", () => {
    expect(press({ code: "KeyK", ctrlKey: true, shiftKey: true })).toEqual({
      status: "ok",
      accelerator: "Control+Shift+KeyK",
    });
    expect(press({ code: "Digit1", ctrlKey: true, altKey: true })).toEqual({
      status: "ok",
      accelerator: "Control+Alt+Digit1",
    });
  });

  it("maps the Windows key (metaKey) to Super", () => {
    expect(press({ code: "Space", metaKey: true, altKey: true })).toEqual({
      status: "ok",
      accelerator: "Super+Alt+Space",
    });
  });

  it("uses the keyboard code, not the typed character", () => {
    // Shift+1 gives "!" as key, but the code is still Digit1.
    expect(press({ code: "Digit1", key: "!", ctrlKey: true, shiftKey: true })).toEqual({
      status: "ok",
      accelerator: "Control+Shift+Digit1",
    });
  });

  it("accepts function keys and common symbols", () => {
    expect(press({ code: "F5", altKey: true })).toEqual({
      status: "ok",
      accelerator: "Alt+F5",
    });
    expect(press({ code: "BracketLeft", ctrlKey: true, shiftKey: true })).toEqual({
      status: "ok",
      accelerator: "Control+Shift+BracketLeft",
    });
  });

  it("cancels on Escape without modifiers", () => {
    expect(press({ code: "Escape", key: "Escape" })).toEqual({ status: "cancel" });
  });

  it("accepts modified Escape, matching the backend", () => {
    expect(press({ code: "Escape", key: "Escape", ctrlKey: true })).toEqual({
      status: "ok",
      accelerator: "Control+Escape",
    });
    expect(press({ code: "Escape", key: "Escape", altKey: true })).toEqual({
      status: "ok",
      accelerator: "Alt+Escape",
    });
  });

  it("rejects Shift+Escape because Shift alone is too weak", () => {
    const result = press({ code: "Escape", key: "Escape", shiftKey: true });
    expect(result.status).toBe("invalid");
  });

  it("keeps waiting while only modifier keys are held", () => {
    expect(press({ code: "ControlLeft", key: "Control", ctrlKey: true })).toEqual({
      status: "pending",
    });
    expect(press({ code: "MetaLeft", key: "Meta", metaKey: true })).toEqual({
      status: "pending",
    });
  });

  it("ignores lock keys, IME and process keys", () => {
    for (const code of ["CapsLock", "NumLock", "ContextMenu", "", "Unidentified", "Process"]) {
      expect(press({ code, key: "" })).toEqual({ status: "pending" });
    }
    expect(press({ code: "KeyK", key: "Process" })).toEqual({ status: "pending" });
  });

  it("rejects a key without Ctrl, Alt or Win", () => {
    const result = press({});
    expect(result).toEqual({
      status: "invalid",
      message: "Add Ctrl, Alt or Win to the shortcut.",
    });
  });

  it("rejects Shift plus a key without a strong modifier", () => {
    expect(press({ shiftKey: true }).status).toBe("invalid");
  });

  it("rejects unsupported keys", () => {
    const result = press({ code: "Numpad0", ctrlKey: true });
    expect(result.status).toBe("invalid");
  });

  it("accepts every supported letter, digit and function key range", () => {
    expect(press({ code: "KeyZ", ctrlKey: true }).status).toBe("ok");
    expect(press({ code: "Digit0", ctrlKey: true }).status).toBe("ok");
    expect(press({ code: "F1", ctrlKey: true }).status).toBe("ok");
    expect(press({ code: "F24", ctrlKey: true }).status).toBe("ok");
    expect(press({ code: "F25", ctrlKey: true }).status).toBe("invalid");
  });
});

describe("formatting", () => {
  it("formats the default accelerator", () => {
    expect(formatAccelerator("Control+Super+Alt+Space")).toBe("Ctrl + Win + Alt + Space");
  });

  it("formats key codes for the keycaps", () => {
    expect(formatKey("KeyK")).toBe("K");
    expect(formatKey("Digit7")).toBe("7");
    expect(formatKey("PageDown")).toBe("Page Down");
    expect(formatKey("Escape")).toBe("Esc");
    expect(formatKey("UnknownCode")).toBe("UnknownCode");
  });

  it("splits an accelerator into keycap tokens", () => {
    expect(keycapTokens("Control+Shift+BracketLeft")).toEqual(["Ctrl", "Shift", "["]);
  });

  it("trims spaces and drops empty tokens", () => {
    expect(formatAccelerator(" Control +  Shift + KeyK ")).toBe("Ctrl + Shift + K");
    expect(formatAccelerator("Control++Space")).toBe("Ctrl + Space");
  });
});
