import { useEffect } from "react";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";

const SETTLE_MS = 350;

const changesSteps = (type: string) => type.startsWith("tool.") || type.startsWith("invocation.");

export function useRunEvents(runIds: readonly string[] | null, reload: () => void) {
  const key = runIds?.join("\n") ?? "*";
  useEffect(() => {
    const watched = runIds ? new Set(runIds) : null;
    let timer = 0;
    const stop = watchAllRunEvents((runId, event) => {
      if (watched && !watched.has(runId)) return;
      if (!changesSteps(String((event as { type?: unknown }).type ?? ""))) return;
      window.clearTimeout(timer);
      timer = window.setTimeout(reload, SETTLE_MS);
    });
    return () => {
      window.clearTimeout(timer);
      stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `key` stands for the run ids
  }, [key, reload]);
}
