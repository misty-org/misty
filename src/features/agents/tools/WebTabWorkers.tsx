import type { TabStripWorker } from "@misty/ui";
import { useWebTabs, webTabIdOfRoute } from "@/features/browser";
import { personTone } from "@/shared/lib/person_tone";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useTabAgents } from "./tab_agents";

export function useWebTabWorkers(): (route: string | undefined) => TabStripWorker[] | undefined {
  const byScope = useTabAgents((state) => state.byScope);
  const tabs = useWebTabs((state) => state.tabs);
  const agents = usePersonalAgentsStore((state) => state.agents);
  return (route) => {
    const id = route ? webTabIdOfRoute(route) : "";
    const scope = id ? tabs[id]?.scopeId : undefined;
    const working = scope ? (byScope[scope] ?? []) : [];
    if (!working.length) return undefined;
    return working.map((item) => {
      const profile =
        agents.find((agent) => agent.id === item.agentId) ??
        ({ id: item.agentId, name: "Agent" } as AgentProfile);
      return {
        id: item.agentId,
        name: profile.name,
        tone: personTone(item.agentId),
        face: <AgentAvatar agent={profile} size="glyph" />,
      };
    });
  };
}
