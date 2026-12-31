import { useCallback, useEffect, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { Keycaps } from "../components/Keycaps";
import { Logo } from "../components/Logo";
import { closeTestWindow, getStatus, onShortcutChanged } from "../services/tauri";
import { toMessage } from "../services/errors";
import { useFileDetection } from "../hooks/useFileDetection";
import type { DetectionResult, ShortcutInfo } from "../types";

/** One short line about the last detection, for the small test window. */
function detectionLine(result: DetectionResult | null): string {
  if (!result) return "Waiting for file detection…";
  if (result.status === "success") {
    const names = result.files.slice(0, 3).map((file) => file.name).join(", ");
    const extra = result.files.length > 3 ? ` +${result.files.length - 3} more` : "";
    return `${result.itemCount} ${result.itemCount === 1 ? "item" : "items"}: ${names}${extra}`;
  }
  return result.message;
}

/**
 * Temporary test window, opened by the global shortcut.
 * Frameless, transparent and always on top. The Phase 3 radial menu replaces it.
 */
export default function TestWindow() {
  const [shortcut, setShortcut] = useState<ShortcutInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const detection = useFileDetection();
  const detectionText = detectionLine(detection);

  const close = useCallback(() => {
    closeTestWindow().catch((cause: unknown) => setError(toMessage(cause)));
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;

    getStatus()
      .then((status) => {
        if (!disposed) setShortcut(status.shortcut);
      })
      .catch((cause: unknown) => {
        if (!disposed) setError(toMessage(cause));
      });

    onShortcutChanged((info) => {
      if (!disposed) setShortcut(info);
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("keydown", handleKeyDown);

    return () => {
      disposed = true;
      unlisten?.();
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [close]);

  return (
    <div className="h-screen w-screen p-2.5" data-tauri-drag-region>
      <div
        data-tauri-drag-region
        className="flex h-full w-full flex-col justify-between rounded-2xl border border-white/10 bg-[#0d1017] p-5 shadow-[0_24px_60px_-12px_rgba(0,0,0,0.85)] animate-pop"
      >
        <div className="flex items-start justify-between gap-4" data-tauri-drag-region>
          <div data-tauri-drag-region>
            <p className="text-[10.5px] font-semibold tracking-[0.18em] text-indigo-300 uppercase">
              ConvertIt · Test window
            </p>
            <h1 className="mt-1.5 text-[21px] leading-tight font-semibold tracking-tight text-white">
              ConvertIt Shortcut Detected
            </h1>
          </div>
          <Logo className="h-8 w-8 shrink-0" />
        </div>

        <p
          className={`min-w-0 truncate text-[12px] ${
            detection?.status === "success" ? "text-slate-200" : "text-slate-400"
          }`}
          title={detectionText}
          data-testid="detection-summary"
        >
          {detectionText}
        </p>

        <div className="flex items-end justify-between gap-4">
          <div className="min-w-0">
            <p className="text-[10.5px] font-semibold tracking-[0.16em] text-slate-500 uppercase">
              Current shortcut
            </p>
            <div className="mt-1.5">
              {shortcut ? (
                <Keycaps accelerator={shortcut.accelerator} size="sm" />
              ) : (
                <span className="text-[13px] text-slate-400">{error ?? "Loading shortcut…"}</span>
              )}
            </div>
          </div>

          <button
            type="button"
            onClick={close}
            aria-label="Close test window"
            className="inline-flex shrink-0 items-center gap-1.5 rounded-xl border border-white/10 bg-white/[0.06] px-3.5 py-2 text-[12.5px] font-semibold text-slate-100 transition-all duration-200 hover:border-white/20 hover:bg-white/[0.12] focus:outline-none focus-visible:ring-2 focus-visible:ring-indigo-300/70 active:scale-[0.97]"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
