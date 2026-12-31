import { useEffect, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import type { DetectionResult } from "../types";
import { getLastDetection, onSelectionDetected } from "../services/tauri";

/**
 * Load the last detection result from the Rust backend and keep it updated
 * when a new shortcut detection finishes.
 */
export function useFileDetection(): DetectionResult | null {
  const [detection, setDetection] = useState<DetectionResult | null>(null);

  useEffect(() => {
    let disposed = false;
    let receivedEvent = false;
    let unlisten: UnlistenFn | undefined;

    getLastDetection()
      .then((result) => {
        // An event that arrived first is newer than this stored result.
        if (!disposed && !receivedEvent) setDetection(result);
      })
      .catch(() => {});

    onSelectionDetected((result) => {
      receivedEvent = true;
      if (!disposed) setDetection(result);
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return detection;
}
