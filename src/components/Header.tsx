import type { AppStatus } from "../types";
import { Logo } from "./Logo";
import { StatusPill } from "./StatusPill";

export function Header({ status }: { status: AppStatus | null }) {
  const registered = status?.shortcut.registered ?? false;
  return (
    <header className="flex items-center justify-between gap-4">
      <div className="flex items-center gap-4">
        <Logo className="h-12 w-12 shrink-0 drop-shadow-[0_10px_24px_rgba(99,102,241,0.4)]" />
        <div>
          <div className="flex items-center gap-3">
            <h1 className="text-2xl font-semibold tracking-tight text-white">ConvertIt</h1>
            {status ? (
              <span className="rounded-full border border-white/10 bg-white/[0.05] px-2.5 py-0.5 text-[11px] font-medium text-slate-300 tabular-nums">
                v{status.app.version}
              </span>
            ) : null}
          </div>
          <p className="mt-0.5 text-sm text-slate-400">Offline file tools for Windows 11</p>
        </div>
      </div>
      <StatusPill tone={registered ? "ok" : status ? "warn" : "idle"}>
        {registered ? "Shortcut active" : status ? "Shortcut not active" : "Starting…"}
      </StatusPill>
    </header>
  );
}
