import { useEffect, useMemo, useRef } from "react";
import { composerViewportClass, EmptyState, ErrorState, PaneLoading } from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { AgentThreadConversation, appendThreadDraft } from "@/features/agents/thread_conversation";
import {
  createThread,
  loadAgentChannel,
  useMistyStore,
  useThreadStore,
  usePersonalAgentsStore,
} from "@/features/agents";
import type { SpaceHub } from "./hub_api";

export default function HubThread({
  spaceId,
  hub,
  askDraft,
  onDraftReady,
}: {
  spaceId: string;
  hub: SpaceHub;
  askDraft: string;
  onDraftReady(): void;
}) {
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const draftAccount = useMistyStore((state) => state.accountId);
  const staged = useRef(false);
  const agent = usePersonalAgentsStore((state) =>
    state.agents.find((item) => item.id === hub.agent_id),
  );
  const agentsLoading = usePersonalAgentsStore((state) => state.loading);
  const channel = useMemo(
    () => ({ spaceId, channelId: hub.conversation_id, projectId: "", agentId: hub.agent_id }),
    [spaceId, hub.conversation_id, hub.agent_id],
  );
  const entry = useThreadStore((state) => state.channels[hub.conversation_id]);
  const threadId = entry?.threads.find((item) => item.main)?.id;
  const place = useMemo(
    () => (threadId ? { ...channel, threadId } : undefined),
    [channel, threadId],
  );

  useEffect(() => {
    if (me) void usePersonalAgentsStore.getState().load(me);
  }, [me, hub.agent_id]);

  useEffect(() => {
    void loadAgentChannel(channel);
  }, [channel]);

  useEffect(() => {
    if (
      !askDraft.trim() ||
      staged.current ||
      me !== draftAccount ||
      !place ||
      !agent ||
      hub.space_id !== spaceId
    )
      return;
    if (appendThreadDraft(me, place, askDraft)) {
      staged.current = true;
      onDraftReady();
    }
  }, [askDraft, me, draftAccount, place, agent, hub.space_id, spaceId, onDraftReady]);

  if (entry?.loaded && entry.error && !entry.threads.length) {
    return (
      <ErrorState
        title="This chat couldn't load"
        line={entry.error}
        action={{ label: "Try again", onClick: () => void loadAgentChannel(channel) }}
      />
    );
  }
  if (!agent && !agentsLoading) return <EmptyState title="Hub's agent isn't available" />;
  if (!agent || !place) return <PaneLoading label="Loading the chat" />;

  return (
    <div className={`agents-chat ${composerViewportClass} [&>:not(.agent-conversation)]:shrink-0`}>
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
