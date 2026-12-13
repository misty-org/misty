import { useEffect, useMemo } from "react";
import { EmptyState, ErrorState, PaneLoading } from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { AgentThreadConversation } from "@/features/agents/channel-threads/AgentThreadConversation";
import { createThread } from "@/features/agents/channel-threads/thread_actions";
import { loadChannel, useThreadStore } from "@/features/agents/channel-threads/thread_store";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import type { SpaceHub } from "./hub_api";

export default function HubThread({ spaceId, hub }: { spaceId: string; hub: SpaceHub }) {
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const agent = usePersonalAgentsStore((state) =>
    state.agents.find((item) => item.id === hub.agent_id),
  );
  const agentsLoading = usePersonalAgentsStore((state) => state.loading);
  const channel = useMemo(
    () => ({ spaceId, channelId: hub.conversation_id, projectId: "", agentId: hub.agent_id }),
    [spaceId, hub.conversation_id, hub.agent_id],
  );
  const entry = useThreadStore((state) => state.channels[hub.conversation_id]);
  const thread = entry?.threads.find((item) => item.main);
  const place = useMemo(
    () => (thread ? { ...channel, threadId: thread.id } : undefined),
    [channel, thread?.id],
  );

  useEffect(() => {
    if (me) void usePersonalAgentsStore.getState().load(me);
  }, [me, hub.agent_id]);

  useEffect(() => {
    void loadChannel(channel);
  }, [channel]);

  if (entry?.loaded && entry.error && !entry.threads.length) {
    return (
      <ErrorState
        title="This chat couldn't load"
        line={entry.error}
        action={{ label: "Try again", onClick: () => void loadChannel(channel) }}
      />
    );
  }
  if (!agent && !agentsLoading) return <EmptyState title="Hub's agent isn't available" />;
  if (!agent || !place) return <PaneLoading label="Loading the chat" />;

  return (
    <div className="agents-chat relative flex h-full min-h-0 flex-col overflow-hidden [&>:not(.agent-conversation)]:shrink-0">
      <AgentThreadConversation
        key={place.threadId}
        place={place}
        agent={agent}
        title={hub.name}
        accountId={me}
        canSend
        onCreateThread={(text) =>
          void createThread(channel, {
            open: true,
            members: [],
            title: text.trim().split("\n")[0]!.slice(0, 56),
          })
        }
      />
    </div>
  );
}
