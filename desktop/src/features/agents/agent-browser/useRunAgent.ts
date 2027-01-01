import { useEffect, useState } from "react";
import { loadRunEntry } from "@features/agents/tools/runContexts";

/** The agent of a run, whose color marks the page it works on. */
export function useRunAgent(runId: string | undefined): string | undefined {
  const [agent, setAgent] = useState<string>();
  useEffect(() => {
    if (!runId) return;
    let current = true;
    void loadRunEntry(runId)
      .then((entry) => {
        if (current && entry?.agentId) setAgent(entry.agentId);
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [runId]);
  return agent;
}
