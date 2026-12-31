import type { DetectionResult, DetectionStatus, FileCategory } from "../types";
import { formatBytes } from "../services/format";
import { Card } from "./Card";
import { Icons } from "./Icons";
import { StatusPill } from "./StatusPill";

const STATUS_LABEL: Record<DetectionStatus, string> = {
  success: "Success",
  emptySelection: "Empty selection",
  partialFailure: "Partial failure",
  failed: "Failed",
  noExplorer: "No Explorer window",
};

const STATUS_TONE: Record<DetectionStatus, "ok" | "warn" | "error" | "idle"> = {
  success: "ok",
  emptySelection: "warn",
  partialFailure: "warn",
  failed: "error",
  noExplorer: "warn",
};

const CATEGORY_LABEL: Record<FileCategory, string> = {
  image: "Image",
  pdf: "PDF",
  document: "Document",
  spreadsheet: "Spreadsheet",
  presentation: "Presentation",
  video: "Video",
  audio: "Audio",
  archive: "Archive",
  text: "Text",
  code: "Code",
  executable: "Executable",
  folder: "Folder",
  other: "Other",
};

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between gap-4 py-2">
      <dt className="text-[13px] text-slate-400">{label}</dt>
      <dd className="text-right text-[13px] font-medium text-slate-100 tabular-nums">{value}</dd>
    </div>
  );
}

// Large selections (for example Ctrl+A in a big folder) can contain hundreds of
// items. Show the first items only, so the card stays responsive.
const MAX_VISIBLE_FILES = 100;

interface DetectionCardProps {
  detection: DetectionResult | null;
  shortcutDisplay: string;
}

/**
 * Temporary Phase 2 test interface.
 * Shows the result of the last File Explorer selected-file detection.
 * Phase 3 replaces this card with the radial menu.
 */
export function DetectionCard({ detection, shortcutDisplay }: DetectionCardProps) {
  return (
    <Card
      id="detection"
      title="File detection"
      subtitle="Temporary Phase 2 test interface. Select files in File Explorer, then press the global shortcut."
      icon={<Icons.Files className="h-[18px] w-[18px]" />}
    >
      <p className="text-[10.5px] font-semibold tracking-[0.18em] text-indigo-300 uppercase">
        ConvertIt file detection
      </p>

      {detection ? (
        <div className="mt-3 animate-fade-in">
          <div className="flex items-center justify-between gap-3">
            <p className="text-[13px] text-slate-300">Last detection result</p>
            <StatusPill tone={STATUS_TONE[detection.status]}>
              {STATUS_LABEL[detection.status]}
            </StatusPill>
          </div>

          <dl className="mt-2 divide-y divide-white/[0.06] border-y border-white/[0.06]">
            <Row label="Status" value={STATUS_LABEL[detection.status]} />
            <Row label="Selected files" value={String(detection.itemCount)} />
            {detection.skippedCount > 0 ? (
              <Row label="Items without a file path" value={String(detection.skippedCount)} />
            ) : null}
          </dl>

          <p className="mt-3 text-[12.5px] leading-relaxed text-slate-400">{detection.message}</p>
          {detection.error ? (
            <p
              role="alert"
              className="mt-2 rounded-xl border border-rose-400/25 bg-rose-400/[0.08] px-4 py-3 text-[12.5px] leading-relaxed text-rose-100"
            >
              {detection.error}
            </p>
          ) : null}

          {detection.files.length > 0 ? (
            <ol className="mt-3 flex flex-col gap-2.5">
              {detection.files.slice(0, MAX_VISIBLE_FILES).map((file, index) => (
                <li
                  key={file.path}
                  className={`rounded-xl border px-3.5 py-3 ${
                    file.available
                      ? "border-white/[0.06] bg-white/[0.03]"
                      : "border-rose-400/25 bg-rose-400/[0.05]"
                  }`}
                >
                  <div className="flex items-center justify-between gap-3">
                    <p className="flex min-w-0 items-center gap-2 text-[13px] font-semibold text-slate-100">
                      <span className="shrink-0 text-slate-500 tabular-nums">{index + 1}.</span>
                      <span className="truncate">{file.name}</span>
                    </p>
                    <span className="shrink-0 rounded-full border border-white/10 bg-white/[0.05] px-2 py-0.5 text-[11px] font-medium text-slate-300">
                      {CATEGORY_LABEL[file.category]}
                    </span>
                  </div>

                  <p className="mt-1 break-all font-mono text-[11.5px] leading-relaxed text-slate-400">
                    {file.path}
                  </p>

                  <p className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px] text-slate-400">
                    <span>{file.isDirectory ? "Folder" : "File"}</span>
                    <span className="text-slate-600">·</span>
                    <span>Type: {CATEGORY_LABEL[file.category]}</span>
                    <span className="text-slate-600">·</span>
                    <span>{file.isDirectory ? "Size: —" : `Size: ${formatBytes(file.sizeBytes)}`}</span>
                    <span className="text-slate-600">·</span>
                    <span>Extension: {file.extension ? `.${file.extension}` : "None"}</span>
                    {file.mimeType ? (
                      <>
                        <span className="text-slate-600">·</span>
                        <span className="font-mono text-[11.5px]">{file.mimeType}</span>
                      </>
                    ) : null}
                  </p>

                  {file.problem ? (
                    <p className="mt-1.5 text-[12px] text-rose-200">{file.problem}</p>
                  ) : null}
                </li>
              ))}
            </ol>
          ) : null}

          {detection.files.length > MAX_VISIBLE_FILES ? (
            <p className="mt-2 text-[12px] text-slate-400">
              Showing the first {MAX_VISIBLE_FILES} of {detection.files.length} items.
            </p>
          ) : null}

          {detection.status === "emptySelection" ? (
            <p className="mt-3 rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-3 text-[12.5px] leading-relaxed text-slate-400">
              File Explorer is open, but nothing is selected. Select one or more files or folders,
              then press the shortcut again.
            </p>
          ) : null}
        </div>
      ) : (
        <div className="mt-3 rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-4">
          <p className="text-[13px] leading-relaxed text-slate-300">
            No detection yet. Open File Explorer, select one or more files, and press{" "}
            <span className="font-semibold text-slate-100">{shortcutDisplay}</span>.
          </p>
          <p className="mt-1.5 text-[12.5px] leading-relaxed text-slate-500">
            The shortcut reads the selection only when File Explorer is the active window. Detection
            runs locally and never changes your files.
          </p>
        </div>
      )}
    </Card>
  );
}
