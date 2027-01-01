import { useEffect } from "react";
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";

interface UnresponsiveStops {
  runs: Record<string, true>;
}

export const useUnresponsiveStops = create<UnresponsiveStops>(() => ({ runs: {} }));

export function noteUnresponsive(runId: string, waiting: boolean) {
  useUnresponsiveStops.setState((state) => {
    if (Boolean(state.runs[runId]) === waiting) return state;
    const runs = { ...state.runs };
    if (waiting) runs[runId] = true;
    else delete runs[runId];
    return { runs };
  });
}

let following = false;

export function followUnresponsiveStops() {
  if (following || !hasTauriInternals()) return;
  following = true;
  void listen<{ runId: string; waiting: boolean }>("engine-stop-unresponsive", ({ payload }) =>
    noteUnresponsive(payload.runId, payload.waiting),
  ).catch(() => {
    following = false;
  });
}

const asked = new Set<string>();

export function useStopUnresponsive(runId: string | undefined, stopped: boolean): boolean {
  const waiting = useUnresponsiveStops((state) => (runId ? Boolean(state.runs[runId]) : false));
  useEffect(() => {
    if (!runId || !stopped) return;
    followUnresponsiveStops();
    if (asked.has(runId) || !hasTauriInternals()) return;
    asked.add(runId);
    void invoke<boolean>("engine_stop_unresponsive", { runId }).then(
      (still) => still && noteUnresponsive(runId, true),
      () => undefined,
    );
  }, [runId, stopped]);
  return waiting;
}

export async function forceStop(runId: string) {
  const stopped = await invoke<boolean>("engine_force_stop", { runId });
  if (stopped) noteUnresponsive(runId, false);
  return stopped;
}
