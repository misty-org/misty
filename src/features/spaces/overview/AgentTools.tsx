import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useEffect, useMemo } from "react";
import { PaneLoading, notify } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { ConnectedAppsSection, agentThreadPath, usePersonalAgentsStore } from "@/features/agents";
import { spaceCoreEvent } from "@/features/spaces/list/apply_realtime_event";
import { useSpaceResource } from "@/features/spaces/api/space_resource";
import { useSpaceConversationList } from "@/features/spaces/chat/space_conversations_resource";
import { conversationPath } from "@/features/spaces/chat/chat_route";
import { hubAPI } from "@/features/spaces/hub/hub_api";
import { syncHubAgent } from "@/features/spaces/hub/hub_channel";
import { setSpaceHub, useSpaceHub } from "@/features/spaces/hub/hub_resources";
import { HubComputers } from "@/features/spaces/hub/HubComputers";
import { HubMemorySection } from "@/features/spaces/hub/HubMemorySection";
import { HubSkillsSection } from "@/features/spaces/hub/HubSkillsSection";
import { HubWorkflowsPanel } from "@/features/spaces/hub/HubWorkflowsPanel";
import { UnifiedThreadsView } from "@/features/spaces/hub/UnifiedThreadsView";
import { useHubThreads } from "@/features/spaces/hub/hub_live";
type AgentSection = "Threads" | "Devices" | "Skills" | "Memory" | "Workflows" | "Connections";

function Memory({ spaceId }: { spaceId: string }) {
  const { data, error, reload } = useSpaceResource(
    `/spaces/${encodeURIComponent(spaceId)}/core/memories`,
    () => hubAPI.listMemories(spaceId),
  );
  const hub = useSpaceHub(spaceId);
  useEffect(() => {
    const changed = (event: Event) => {
      const detail = (event as CustomEvent).detail;
      if (detail?.space_id === spaceId && detail.type?.startsWith("core.memory.")) void reload();
    };
    window.addEventListener(spaceCoreEvent, changed);
    return () => window.removeEventListener(spaceCoreEvent, changed);
  }, [spaceId, reload]);
  if (!data)
    return (
      <PaneLoading
        label="Opening memory"
        error={error ? "Couldn’t load memory." : null}
        onRetry={() => void reload()}
      />
    );
  return (
    <HubMemorySection
      spaceId={spaceId}
      memories={data.memories ?? []}
      onMemoriesChanged={() => {
        void reload();
        if (hub.data)
          void syncHubAgent(spaceId, hub.data).catch(() =>
            notify({ message: "Couldn’t sync agent memory.", tone: "error" }),
          );
      }}
    />
  );
}

function Threads({ spaceId }: { spaceId: string }) {
  const { threads, error, reload } = useHubThreads(spaceId);
  const agents = usePersonalAgentsStore((state) => state.agents);
  if (!threads)
    return (
      <PaneLoading label="Opening threads" error={error || null} onRetry={() => void reload()} />
    );
  return (
    <UnifiedThreadsView
      spaceId={spaceId}
      threads={threads}
      agentOf={(id) => agents.find((agent) => agent.id === id)}
      onReload={reload}
      onOpenThread={(row) =>
        requestOpenRoute(agentThreadPath(spaceId, row.conversation_id, row.id), true)
      }
    />
  );
}

type Channels = SpaceConversation[];
function Devices({ spaceId, channels }: { spaceId: string; channels: Channels }) {
  const { threads, error, reload } = useHubThreads(spaceId);
  if (!threads)
    return (
      <PaneLoading label="Opening devices" error={error || null} onRetry={() => void reload()} />
    );
  return <HubComputers spaceId={spaceId} channels={channels} threads={threads} />;
}

function Skills({
  spaceId,
  channels,
  refresh,
}: {
  spaceId: string;
  channels: Channels;
  refresh: () => void;
}) {
  const { data, error, reload } = useSpaceHub(spaceId);
  if (!data)
    return (
      <PaneLoading
        label="Opening skills"
        error={error ? "Couldn’t load skills." : null}
        onRetry={() => void reload()}
      />
    );
  return (
    <HubSkillsSection
      spaceId={spaceId}
      agentChannels={channels}
      hub={data}
      skills={data.skills ?? []}
      onOpenChannel={(channel) => requestOpenRoute(conversationPath(spaceId, channel), true)}
      onConversationsChanged={refresh}
      save={async (patch) => {
        try {
          const next = await hubAPI.update(spaceId, patch);
          setSpaceHub(spaceId, next);
          await syncHubAgent(spaceId, next);
        } catch {
          notify({ message: "Couldn’t update agent settings.", tone: "error" });
        }
      }}
    />
  );
}

export default function AgentTools({
  spaceId,
  section,
}: {
  spaceId: string;
  section: AgentSection;
}) {
  const needsChannels = section === "Skills" || section === "Devices" || section === "Workflows";
  const { data, error, reload } = useSpaceConversationList(needsChannels ? spaceId : "");
  const channels = useMemo(
    () =>
      data?.filter(
        (c) => c.kind === "agent" && !c.archived_at && (section !== "Skills" || !c.is_orchestrator),
      ) ?? [],
    [data, section],
  );
  if (needsChannels && !data)
    return (
      <PaneLoading
        label="Opening agent channels"
        error={error ? "Couldn’t load agent channels." : null}
        onRetry={() => void reload()}
      />
    );
  switch (section) {
    case "Connections":
      return <ConnectedAppsSection />;
    case "Threads":
      return <Threads spaceId={spaceId} />;
    case "Devices":
      return <Devices spaceId={spaceId} channels={channels} />;
    case "Skills":
      return <Skills spaceId={spaceId} channels={channels} refresh={() => void reload()} />;
    case "Memory":
      return <Memory spaceId={spaceId} />;
    case "Workflows":
      return <HubWorkflowsPanel spaceId={spaceId} channels={channels} />;
    default:
      return null;
  }
}
