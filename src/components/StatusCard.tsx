import type { AppStatus } from "../types";
import { Card } from "./Card";
import { Icons } from "./Icons";

type RowState = "ok" | "error" | "idle";

const DOT: Record<RowState, string> = {
  ok: "bg-emerald-400",
  error: "bg-rose-400",
  idle: "bg-slate-500",
};

function Row({ label, value, state }: { label: string; value: string; state: RowState }) {
  return (
    <div className="flex items-center justify-between gap-4 py-2.5">
      <dt className="flex items-center gap-2.5 text-[13px] text-slate-400">
        <span className={`h-1.5 w-1.5 rounded-full ${DOT[state]}`} />
        {label}
      </dt>
      <dd className="text-right text-[13px] font-medium text-slate-100 tabular-nums">{value}</dd>
    </div>
  );
}

interface StatusCardProps {
  status: AppStatus;
  /** Timestamp of the last shortcut test, or null when the shortcut was not pressed yet. */
  lastTriggered: number | null;
}

export function StatusCard({ status, lastTriggered }: StatusCardProps) {
  const { registered, display } = status.shortcut;
  const lastTriggeredText = lastTriggered
    ? new Date(lastTriggered).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" })
    : "Not triggered yet";

  return (
    <Card
      title="Application status"
      subtitle="Live state of the running app."
      icon={<Icons.Activity className="h-[18px] w-[18px]" />}
    >
      <dl className="divide-y divide-white/[0.06]">
        <Row label="Global shortcut" value={display} state={registered ? "ok" : "error"} />
        <Row
          label="Registration"
          value={registered ? "Active" : "Not active"}
          state={registered ? "ok" : "error"}
        />
        <Row label="System tray" value="Running" state="ok" />
        <Row label="Last test trigger" value={lastTriggeredText} state={lastTriggered ? "ok" : "idle"} />
      </dl>
      <p className="mt-3 border-t border-white/[0.06] pt-3 text-[12.5px] leading-relaxed text-slate-500">
        Works in every application. It opens the test window until Phase 3 adds the radial menu.
      </p>
    </Card>
  );
}
