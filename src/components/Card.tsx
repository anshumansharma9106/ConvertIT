import type { ReactNode } from "react";

interface CardProps {
  id?: string;
  title: string;
  subtitle?: string;
  icon?: ReactNode;
  highlight?: boolean;
  className?: string;
  children: ReactNode;
}

export function Card({ id, title, subtitle, icon, highlight = false, className = "", children }: CardProps) {
  return (
    <section
      id={id}
      className={`rounded-2xl border bg-panel/80 p-5 backdrop-blur-sm transition-all duration-500 ${
        highlight
          ? "border-indigo-400/60 shadow-[0_0_0_3px_rgba(129,140,248,0.18),0_24px_48px_-24px_rgba(0,0,0,0.9)]"
          : "border-white/[0.07] shadow-[inset_0_1px_0_0_rgba(255,255,255,0.04),0_24px_48px_-28px_rgba(0,0,0,0.9)]"
      } ${className}`}
    >
      <div className="mb-4 flex items-start gap-3">
        {icon ? (
          <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-white/[0.05] text-indigo-300">
            {icon}
          </div>
        ) : null}
        <div className="min-w-0">
          <h2 className="text-[15px] font-semibold tracking-tight text-white">{title}</h2>
          {subtitle ? <p className="mt-0.5 text-[13px] leading-relaxed text-slate-400">{subtitle}</p> : null}
        </div>
      </div>
      {children}
    </section>
  );
}
