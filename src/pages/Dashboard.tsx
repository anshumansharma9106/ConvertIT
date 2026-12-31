import { useCallback, useEffect, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { AboutCard } from "../components/AboutCard";
import { DetectionCard } from "../components/DetectionCard";
import { GeneralSettingsCard } from "../components/GeneralSettingsCard";
import { Header } from "../components/Header";
import { ShortcutCard } from "../components/ShortcutCard";
import { StatusCard } from "../components/StatusCard";
import { useAppStatus } from "../hooks/useAppStatus";
import { useFileDetection } from "../hooks/useFileDetection";
import { onNavigate, onShortcutTriggered } from "../services/tauri";

export default function Dashboard() {
  const { status, setStatus, error: loadError, reload } = useAppStatus();
  const detection = useFileDetection();
  const [lastTriggered, setLastTriggered] = useState<number | null>(null);
  const [highlightShortcut, setHighlightShortcut] = useState(false);
  const highlightTimer = useRef<number | null>(null);

  // Tray "Settings" and shortcut presses arrive as backend events.
  useEffect(() => {
    let disposed = false;
    const cleanups: UnlistenFn[] = [];
    const keep = (unlisten: UnlistenFn) => {
      if (disposed) unlisten();
      else cleanups.push(unlisten);
    };

    onNavigate((target) => {
      if (target !== "settings") return;
      document.getElementById("shortcut")?.scrollIntoView({ behavior: "smooth", block: "center" });
      setHighlightShortcut(true);
      if (highlightTimer.current !== null) window.clearTimeout(highlightTimer.current);
      highlightTimer.current = window.setTimeout(() => setHighlightShortcut(false), 1800);
    })
      .then(keep)
      .catch(() => {});

    onShortcutTriggered(() => {
      if (!disposed) setLastTriggered(Date.now());
    })
      .then(keep)
      .catch(() => {});

    return () => {
      disposed = true;
      cleanups.forEach((unlisten) => unlisten());
      if (highlightTimer.current !== null) window.clearTimeout(highlightTimer.current);
    };
  }, []);

  const handleStatus = useCallback((next: Parameters<typeof setStatus>[0]) => {
    if (next) setStatus(next);
  }, [setStatus]);

  return (
    <div className="relative min-h-screen">
      {/* Soft ambient glow behind the content. */}
      <div aria-hidden className="pointer-events-none fixed inset-0 overflow-hidden">
        <div className="absolute -top-48 left-1/2 h-[440px] w-[760px] -translate-x-1/2 rounded-full bg-indigo-600/20 blur-[130px]" />
        <div className="absolute right-[-160px] bottom-[-200px] h-[420px] w-[460px] rounded-full bg-violet-600/15 blur-[130px]" />
      </div>

      <div className="relative mx-auto flex min-h-screen w-full max-w-5xl flex-col gap-5 px-8 py-6">
        <Header status={status} />

        {loadError ? (
          <div
            role="alert"
            className="flex items-center justify-between gap-4 rounded-2xl border border-rose-400/30 bg-rose-400/10 px-5 py-4 text-[13px] text-rose-100 animate-fade-in"
          >
            <span>Could not load the application status: {loadError}</span>
            <button type="button" className="btn-ghost" onClick={reload}>
              Try again
            </button>
          </div>
        ) : null}

        {status ? (
          <main className="grid flex-1 grid-cols-1 items-start gap-5 animate-fade-up lg:grid-cols-5">
            <div className="flex flex-col gap-5 lg:col-span-3">
              <DetectionCard
                detection={detection}
                shortcutDisplay={status.shortcut.display}
              />
              <ShortcutCard status={status} onStatus={handleStatus} highlight={highlightShortcut} />
              <GeneralSettingsCard status={status} onStatus={handleStatus} />
            </div>
            <div className="flex flex-col gap-5 lg:col-span-2">
              <StatusCard status={status} lastTriggered={lastTriggered} />
              <AboutCard info={status.app} />
            </div>
          </main>
        ) : !loadError ? (
          <main className="flex flex-1 flex-col gap-6" aria-busy="true" aria-label="Loading">
            <div className="h-56 rounded-2xl border border-white/[0.07] bg-panel/60 animate-pulse-soft" />
            <div className="h-40 rounded-2xl border border-white/[0.07] bg-panel/60 animate-pulse-soft" />
          </main>
        ) : null}

        <footer className="pt-1 pb-1 text-center text-[12px] text-slate-500">
          ConvertIt · Phase 2 Explorer detection · Runs fully offline
        </footer>
      </div>
    </div>
  );
}
