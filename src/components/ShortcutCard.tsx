import { useCallback, useState } from "react";
import type { AppStatus } from "../types";
import { Card } from "./Card";
import { Icons } from "./Icons";
import { Keycaps } from "./Keycaps";
import { useShortcutRecorder } from "../hooks/useShortcutRecorder";
import { updateShortcut } from "../services/tauri";
import { toMessage } from "../services/errors";
import { formatAccelerator } from "../services/shortcut";

interface ShortcutCardProps {
  status: AppStatus;
  onStatus: (next: AppStatus) => void;
  highlight: boolean;
}

type Mode = "idle" | "recording" | "saving";

export function ShortcutCard({ status, onStatus, highlight }: ShortcutCardProps) {
  const { shortcut, defaultShortcut } = status;
  const [mode, setMode] = useState<Mode>("idle");
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);

  const handleCapture = useCallback(() => {
    setError(null);
    setSuccess(null);
  }, []);

  const handleCancel = useCallback(() => {
    setMode("idle");
    setError(null);
  }, []);

  const { candidate, hint, reset } = useShortcutRecorder(
    { onCapture: handleCapture, onCancel: handleCancel },
    mode === "recording",
  );

  const startRecording = () => {
    reset();
    setError(null);
    setSuccess(null);
    setMode("recording");
  };

  const runUpdate = async (accelerator: string, describe: (next: AppStatus) => string) => {
    if (mode === "saving") return;
    setMode("saving");
    setError(null);
    setSuccess(null);
    try {
      const next = await updateShortcut(accelerator);
      onStatus(next);
      reset();
      setSuccess(describe(next));
    } catch (cause) {
      reset();
      setError(toMessage(cause));
    } finally {
      setMode("idle");
    }
  };

  const saveCandidate = (accelerator: string) => {
    void runUpdate(
      accelerator,
      (next) => `Saved. Press ${next.shortcut.display} in any application to open the test window.`,
    );
  };

  const resetToDefault = () => {
    void runUpdate(defaultShortcut, (next) => `The default shortcut ${next.shortcut.display} is active again.`);
  };

  const isBusy = mode === "saving";
  const isDefault = shortcut.accelerator === defaultShortcut;

  return (
    <Card
      id="shortcut"
      title="Global shortcut"
      subtitle="Press this shortcut in any application to open the ConvertIt test window."
      icon={<Icons.Keyboard className="h-[18px] w-[18px]" />}
      highlight={highlight}
    >
      {shortcut.error && mode === "idle" ? (
        <div
          role="alert"
          className="mb-4 rounded-xl border border-rose-400/30 bg-rose-400/10 px-4 py-3 text-[13px] leading-relaxed text-rose-100 animate-fade-in"
        >
          <span className="font-semibold">The current shortcut is not active.</span> {shortcut.error} Record a
          different shortcut below.
        </div>
      ) : null}

      {mode === "recording" || mode === "saving" ? (
        <div className="rounded-xl border border-dashed border-indigo-400/50 bg-indigo-500/[0.07] p-5 animate-pop">
          <p className="text-[11px] font-semibold tracking-[0.16em] text-indigo-300 uppercase">
            {mode === "saving" ? "Registering shortcut" : "Recording shortcut"}
          </p>

          <div className="mt-3 flex min-h-[44px] flex-wrap items-center gap-2">
            {candidate ? (
              <Keycaps accelerator={candidate} />
            ) : (
              <span className="text-[15px] text-slate-300 animate-pulse-soft">Press the new shortcut…</span>
            )}
          </div>

          <p className="mt-3 min-h-[18px] text-[12.5px] leading-relaxed text-slate-400">
            {hint ??
              (candidate
                ? "Press Save shortcut to register this combination."
                : "Use Ctrl, Alt or Win plus one key. Press Esc to cancel.")}
          </p>

          <div className="mt-4 flex flex-wrap gap-2.5">
            <button
              type="button"
              className="btn-primary"
              disabled={!candidate || isBusy}
              onClick={() => candidate && saveCandidate(candidate)}
            >
              {mode === "saving" ? "Saving…" : "Save shortcut"}
            </button>
            <button type="button" className="btn-ghost" disabled={isBusy} onClick={handleCancel}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <Keycaps accelerator={shortcut.accelerator} />
          </div>

          <p className="mt-3 text-[13px] text-slate-400">
            Default: <span className="font-medium text-slate-200">{formatAccelerator(defaultShortcut)}</span>
          </p>

          <div className="mt-4 flex flex-wrap gap-2.5">
            <button type="button" className="btn-primary" onClick={startRecording}>
              Change shortcut
            </button>
            <button type="button" className="btn-ghost" disabled={isDefault} onClick={resetToDefault}>
              Reset to default
            </button>
          </div>
        </>
      )}

      {error ? (
        <p role="alert" className="mt-4 rounded-xl border border-rose-400/25 bg-rose-400/[0.08] px-4 py-3 text-[13px] leading-relaxed text-rose-100 animate-fade-in">
          {error}
        </p>
      ) : null}

      {success ? (
        <p role="status" className="mt-4 rounded-xl border border-emerald-400/25 bg-emerald-400/[0.08] px-4 py-3 text-[13px] leading-relaxed text-emerald-100 animate-fade-in">
          {success}
        </p>
      ) : null}
    </Card>
  );
}
