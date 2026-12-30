import { useId } from "react";

/** ConvertIt brand mark: two opposing arrows on an indigo-to-violet tile. */
export function Logo({ className = "" }: { className?: string }) {
  const id = useId().replace(/:/g, "");
  return (
    <svg viewBox="0 0 1024 1024" className={className} role="img" aria-label="ConvertIt logo">
      <defs>
        <linearGradient id={`bg-${id}`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#6366f1" />
          <stop offset="0.55" stopColor="#7c5cfc" />
          <stop offset="1" stopColor="#a855f7" />
        </linearGradient>
        <linearGradient id={`sheen-${id}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffffff" stopOpacity="0.24" />
          <stop offset="0.55" stopColor="#ffffff" stopOpacity="0" />
        </linearGradient>
      </defs>
      <rect x="64" y="64" width="896" height="896" rx="232" fill={`url(#bg-${id})`} />
      <rect x="64" y="64" width="896" height="896" rx="232" fill={`url(#sheen-${id})`} />
      <g fill="none" stroke="#ffffff" strokeWidth="84" strokeLinecap="round" strokeLinejoin="round">
        <path d="M282 404 H 736" />
        <path d="M648 316 L 738 404 L 648 492" />
        <path d="M742 620 H 288" />
        <path d="M376 532 L 286 620 L 376 708" />
      </g>
    </svg>
  );
}
