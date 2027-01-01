import { useCallback, useEffect, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";

export interface ForwardedPortEntry {
  id: string;
  host: string;
  remotePort: number;
  localPort: number;
  localUrl: string;
  label: string;
  startedAtMs: number;
  active: boolean;
}

export function portErrorText(error: unknown): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error instanceof Error && error.message.trim()) return error.message;
  return "Couldn't check running ports.";
}

/** The ports of other hosts this computer forwards to itself. */
export function usePortForwards() {
  const [forwards, setForwards] = useState<ForwardedPortEntry[]>([]);

  const loadForwards = useCallback(async () => {
    if (!hasTauriInternals()) return;
    try {
      const list = await invoke<ForwardedPortEntry[]>("project_port_forward_list");
      setForwards(list);
    } catch {
      // Ignore if unavailable.
    }
  }, []);

  useEffect(() => {
    void loadForwards();
  }, [loadForwards]);

  const stopForward = async (id: string) => {
    try {
      await invoke("project_port_forward_stop", { id });
      await loadForwards();
    } catch (cause) {
      notify({ tone: "error", message: portErrorText(cause) });
    }
  };

  return { forwards, loadForwards, stopForward };
}
