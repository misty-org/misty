import { useEffect } from "react";
import { create } from "zustand";
import { fromSpace, spaceAgentsAPI, type SpaceAgent } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";

const spaceAgentsChangedEvent = "misty:space-agents-changed";

export type SpaceAgentList = { agents: AgentProfile[] } | { error: string };

const loading = new Map<string, Promise<void>>();
let generation = 0;

function listed(agents: SpaceAgent[]): AgentProfile[] {
  const byId = new Map<string, SpaceAgent>();
  for (const agent of agents) {
    const known = byId.get(agent.agent_id);
    if (!known || (!known.revision && agent.revision)) byId.set(agent.agent_id, agent);
  }
  return [...byId.values()].map(fromSpace);
}

export const useMobileSpaceAgents = create<{
  bySpace: Record<string, SpaceAgentList>;
  load(spaceId: string): Promise<void>;
  reset(): void;
}>((set) => ({
  bySpace: {},
  load: (spaceId) => {
    const running = loading.get(spaceId);
    if (running) return running;
    const started = generation;
    const work = spaceAgentsAPI
      .list(spaceId)
      .then(
        ({ agents }): SpaceAgentList => ({ agents: listed(agents) }),
        (error: unknown): SpaceAgentList => ({
          error: error instanceof Error ? error.message : "Agents couldn’t load.",
        }),
      )
      .then((result) => {
        if (started === generation)
          set((state) => ({ bySpace: { ...state.bySpace, [spaceId]: result } }));
      })
      .finally(() => loading.delete(spaceId));
    loading.set(spaceId, work);
    return work;
  },
  reset: () => {
    generation += 1;
    loading.clear();
    set({ bySpace: {} });
  },
}));

export function useSpaceAgentList(spaceId: string): SpaceAgentList | undefined {
  const list = useMobileSpaceAgents((state) => state.bySpace[spaceId]);
  useEffect(() => {
    if (!spaceId) return;
    if (!useMobileSpaceAgents.getState().bySpace[spaceId])
      void useMobileSpaceAgents.getState().load(spaceId);
    const changed = (event: Event) => {
      if ((event as CustomEvent<{ spaceId?: string }>).detail?.spaceId === spaceId)
        void useMobileSpaceAgents.getState().load(spaceId);
    };
    window.addEventListener(spaceAgentsChangedEvent, changed);
    return () => window.removeEventListener(spaceAgentsChangedEvent, changed);
  }, [spaceId]);
  return list;
}

export function useSpaceAgent(spaceId: string, agentId: string | null | undefined) {
  const list = useSpaceAgentList(spaceId);
  if (!list) return { loaded: false, agent: undefined };
  if ("error" in list) return { loaded: true, agent: undefined };
  return { loaded: true, agent: list.agents.find((agent) => agent.id === agentId) };
}
