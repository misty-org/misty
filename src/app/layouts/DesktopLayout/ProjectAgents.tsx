import { useMemo, useState } from "react";
import { Plus } from "lucide-react";
import { SectionHeading } from "@misty/ui";
import { NewAgentDialogOpen, useChatStatuses, useMistyStore, usePersonalAgentsStore } from "@/features/agents";
import type { ProjectPartProps } from "@/features/spaces";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { SidebarAgentThreads } from "./SidebarAgentThreads";
import { useFocusedRoute, useTabbedAgents } from "./SpaceNavigator";
import { agentChatRoute } from "./space_navigation";

export function ProjectAgents({ spaceId, projectId }: ProjectPartProps) {
  const agents = usePersonalAgentsStore((state) => state.agents);
  const conversations = useMistyStore((state) => state.conversations);
  const shownConversation = useMistyStore((state) => state.activeConversationId);
  const statuses = useChatStatuses();
  const tabbed = useTabbedAgents();
  const route = useFocusedRoute();
  const [making, setMaking] = useState(false);
  const mine = useMemo(
    () => agents.filter((agent) => agent.project_id === projectId && agent.enabled && !agent.system_managed),
    [agents, projectId],
  );
  const chats = useMemo(
    () =>
      conversations
        .filter((chat) => chat.messages.length > 0 && !chat.place)
        .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)),
    [conversations],
  );
  const [path, query = ""] = route.split("?");
  const params = new URLSearchParams(query);
  const openAgent = path === "/agents" && !params.get("view") ? params.get("agent") : null;
  const here = {
    agent: openAgent,
    conversation: !openAgent || params.get("new") ? null : (params.get("conversation") ?? (shownConversation || null)),
    thread: openAgent ? params.get("thread") : null,
  };
  return (
    <div className="flex flex-col">
      <SectionHeading title="Agents" strong action={{ label: "New agent", icon: Plus, onSelect: () => setMaking(true) }} />
      <SidebarAgentThreads
        agents={mine}
        chats={chats}
        statuses={statuses}
        here={here}
        tabbed={tabbed}
        profileOnly={false}
        onOpen={(agent) => requestOpenRoute(agentChatRoute(agent.id))}
        onNewThread={(agent) => requestOpenRoute(agentChatRoute(agent.id, undefined, true))}
        onOpenThread={(agent, conversationId) => requestOpenRoute(agentChatRoute(agent.id, conversationId))}
      />
      <NewAgentDialogOpen open={making} onOpenChange={setMaking} spaceId={spaceId} projectId={projectId} />
    </div>
  );
}
