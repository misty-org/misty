import type { TabStripWorker } from "@misty/ui";
import { AgentAvatar, personTone, usePersonalAgentsStore } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { runningApp, useAppControl, useRunningAppIds, type AgentInApp } from "./app_screen";

const APP_ROUTE = /^\/spaces\/([^/]+)\/app\/([^/?#]+)/;

function TabFace({ agentId, name }: { agentId: string; name: string }) {
  const agent = usePersonalAgentsStore((state) => state.agents.find((item) => item.id === agentId));
  return <AgentAvatar agent={agent ?? ({ id: agentId, name } as AgentProfile)} size="glyph" />;
}

function worker(agent: AgentInApp): TabStripWorker {
  return {
    id: agent.agentId,
    name: agent.name,
    tone: personTone(agent.agentId),
    doing: agent.doing,
    face: <TabFace agentId={agent.agentId} name={agent.name} />,
  };
}

export function useAppTabWorkers(): (route: string | undefined) => TabStripWorker[] | undefined {
  const crew = useAppControl((state) => state.crew);
  const held = useAppControl((state) => state.held);
  useRunningAppIds((state) => state.ids);
  return (route) => {
    const found = route ? APP_ROUTE.exec(route) : null;
    if (!found) return undefined;
    const handle = runningApp(decodeURIComponent(found[1]), decodeURIComponent(found[2]));
    if (!handle || held[handle.instance]) return undefined;
    const working = crew[handle.instance] ?? [];
    return working.length ? working.map(worker) : undefined;
  };
}
