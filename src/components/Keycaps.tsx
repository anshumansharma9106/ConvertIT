import { keycapTokens } from "../services/shortcut";

interface KeycapsProps {
  accelerator: string;
  size?: "sm" | "md";
}

/** Render an accelerator as a row of keyboard keycaps. */
export function Keycaps({ accelerator, size = "md" }: KeycapsProps) {
  const tokens = keycapTokens(accelerator);
  const keyClass =
    size === "md"
      ? "min-w-[38px] rounded-lg px-3 py-1.5 text-[13.5px]"
      : "min-w-[30px] rounded-md px-2 py-1 text-[12px]";

  return (
    <span
      className="inline-flex flex-wrap items-center gap-1.5"
      role="img"
      aria-label={`Shortcut: ${tokens.join(" + ")}`}
    >
      {tokens.map((token, index) => (
        <span key={`${token}-${index}`} className="inline-flex items-center gap-1.5">
          {index > 0 ? <span className="text-[12px] text-slate-500">+</span> : null}
          <kbd
            className={`inline-flex items-center justify-center border border-white/10 border-b-white/[0.04] bg-gradient-to-b from-white/[0.11] to-white/[0.03] font-semibold text-slate-100 shadow-[0_2px_0_0_rgba(255,255,255,0.05),0_8px_14px_-8px_rgba(0,0,0,0.9)] ${keyClass}`}
          >
            {token}
          </kbd>
        </span>
      ))}
    </span>
  );
}
