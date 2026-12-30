import { useCallback, useEffect, useState } from "react";
import type { AppStatus } from "../types";
import { getStatus } from "../services/tauri";
import { toMessage } from "../services/errors";

/** Load the application status from the Rust backend and keep it in state. */
export function useAppStatus() {
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(() => {
    let cancelled = false;
    getStatus()
      .then((next) => {
        if (cancelled) return;
        setStatus(next);
        setError(null);
      })
      .catch((cause: unknown) => {
        if (cancelled) return;
        setError(toMessage(cause));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => reload(), [reload]);

  return { status, setStatus, error, reload };
}
