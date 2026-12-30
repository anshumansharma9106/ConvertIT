import type { ReactNode } from "react";

type Tone = "ok" | "warn" | "error" | "idle";

const TONES: Record<Tone, { wrap: string; dot: string; pulse: boolean }> = {
  ok: {
    wrap: "border-emerald-400/25 bg-emerald-400/10 text-emerald-100",
    dot: "bg-emerald-400",
    pulse: true,
  },
  warn: {
    wrap: "border-amber-400/25 bg-amber-400/10 text-amber-100",
    dot: "bg-amber-400",
    pulse: false,
  },
  error: {
    wrap: "border-rose-400/25 bg-rose-400/10 text-rose-100",
    dot: "bg-rose-400",
    pulse: false,
  },
  idle: {
    wrap: "border-white/10 bg-white/[0.05] text-slate-300",
    dot: "bg-slate-400",
    pulse: true,
  },
};

export function StatusPill({ tone, children }: { tone: Tone; children: ReactNode }) {
  const style = TONES[tone];
  return (
    <span
      className={`inline-flex shrink-0 items-center gap-2 rounded-full border px-3 py-1 text-[12px] font-medium transition-colors duration-300 ${style.wrap}`}
    >
      <span className={`h-1.5 w-1.5 rounded-full ${style.dot} ${style.pulse ? "animate-pulse-soft" : ""}`} />
      {children}
    </span>
  );
}
