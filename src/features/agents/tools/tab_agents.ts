import { create } from "zustand";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";

export interface TabAgent {
  agentId: string;
  runId: string;
}

const RUN_ENDS = new Set(["invocation.completed", "invocation.failed", "invocation.canceled"]);

export const useTabAgents = create<{ byScope: Record<string, TabAgent[] | undefined> }>(() => ({
  byScope: {},
}));

const watched = new Map<string, () => void>();

function forgetRun(runId: string) {
  watched.get(runId)?.();
  watched.delete(runId);
  useTabAgents.setState((state) => {
    const byScope: Record<string, TabAgent[] | undefined> = {};
    for (const [scope, agents] of Object.entries(state.byScope)) {
      const left = (agents ?? []).filter((agent) => agent.runId !== runId);
      if (left.length) byScope[scope] = left;
    }
    return { byScope };
  });
}

export function noteTabAgent(scopeId: string, agent: TabAgent) {
  useTabAgents.setState((state) => {
    const others = (state.byScope[scopeId] ?? []).filter((item) => item.agentId !== agent.agentId);
    return { byScope: { ...state.byScope, [scopeId]: [...others, agent] } };
  });
  if (watched.has(agent.runId)) return;
  watched.set(
    agent.runId,
    watchAllRunEvents((runId, event) => {
      if (runId === agent.runId && RUN_ENDS.has(event.type)) forgetRun(runId);
    }),
  );
}
