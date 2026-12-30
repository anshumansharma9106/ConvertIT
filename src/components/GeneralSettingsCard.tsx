import { useState } from "react";
import type { AppStatus } from "../types";
import { Card } from "./Card";
import { Icons } from "./Icons";
import { Toggle } from "./Toggle";
import { updateSettings } from "../services/tauri";
import { toMessage } from "../services/errors";

interface GeneralSettingsCardProps {
  status: AppStatus;
  onStatus: (next: AppStatus) => void;
}

export function GeneralSettingsCard({ status, onStatus }: GeneralSettingsCardProps) {
  const { closeToTray, launchAtStartup } = status.settings;
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const apply = async (nextCloseToTray: boolean, nextLaunchAtStartup: boolean) => {
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      const next = await updateSettings(nextCloseToTray, nextLaunchAtStartup);
      onStatus(next);
    } catch (cause) {
      setError(toMessage(cause));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Card
      title="General settings"
      subtitle="Window and Windows startup behaviour."
      icon={<Icons.Sliders className="h-[18px] w-[18px]" />}
    >
      <div className="divide-y divide-white/[0.06]">
        <Toggle
          id="close-to-tray"
          checked={closeToTray}
          disabled={saving}
          onChange={(value) => void apply(value, launchAtStartup)}
          label="Close button hides ConvertIt to the tray"
          description="ConvertIt keeps running in the system tray. Use Exit ConvertIt in the tray menu to stop it. When this is off, the close button exits the app."
        />
        <Toggle
          id="launch-at-startup"
          checked={launchAtStartup}
          disabled={saving}
          onChange={(value) => void apply(closeToTray, value)}
          label="Start ConvertIt when Windows starts"
          description="Starts ConvertIt in the system tray when you sign in to Windows."
          last
        />
      </div>

      {saving ? <p className="mt-4 text-[12.5px] text-slate-400 animate-pulse-soft">Saving…</p> : null}
      {error ? (
        <p role="alert" className="mt-4 rounded-xl border border-rose-400/25 bg-rose-400/[0.08] px-4 py-3 text-[13px] leading-relaxed text-rose-100 animate-fade-in">
          {error}
        </p>
      ) : null}
    </Card>
  );
}
