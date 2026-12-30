import type { AppInfo } from "../types";
import { Card } from "./Card";
import { Icons } from "./Icons";

function platformLabel(os: string): string {
  if (os === "windows") return "Windows 11 · 64-bit";
  if (os === "macos") return "macOS";
  if (os === "linux") return "Linux";
  return os;
}

export function AboutCard({ info }: { info: AppInfo }) {
  const rows: Array<[string, string]> = [
    ["ConvertIt", `v${info.version}`],
    ["Tauri", `v${info.tauriVersion}`],
    ["Platform", platformLabel(info.os)],
    ["Mode", "Offline"],
  ];

  return (
    <Card
      title="About"
      subtitle="ConvertIt Phase 1: desktop foundation."
      icon={<Icons.Info className="h-[18px] w-[18px]" />}
    >
      <p className="text-[13px] leading-relaxed text-slate-400">
        An offline-first file utility for Windows 11. Pick a file, press the shortcut and choose an
        operation. File Explorer integration and the radial menu arrive in later phases.
      </p>

      <dl className="mt-4 grid grid-cols-2 gap-x-6 gap-y-3 border-t border-white/[0.06] pt-3.5">
        {rows.map(([label, value]) => (
          <div key={label}>
            <dt className="text-[11px] tracking-[0.14em] text-slate-500 uppercase">{label}</dt>
            <dd className="mt-1 text-[13px] font-medium text-slate-200 tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
    </Card>
  );
}
