import { useCallback, useEffect, useState } from "react";
import {
  ErrorState,
  FramedBar,
  FramedPage,
  OverflowFadeText,
  PaneLoading,
  Text,
  ToolSuspense,
  lazyTool,
} from "@misty/ui";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import { spaceCoreEvent } from "@/features/spaces/list/apply_realtime_event";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceEvent } from "@/features/spaces/api/dto/entities";
import {
  hubAPI,
  type SpaceHub,
  type SpaceHubMemory,
  type SpaceHubMessage,
} from "./hub_api";
import { HubCanvas } from "./HubCanvas";
import { syncHubAgent } from "./hub_channel";

const HubThread = lazyTool(() => import("./HubThread"));

export function HubPage({ spaceId }: { spaceId: string }) {
  const [hub, setHub] = useState<SpaceHub | null>(null);
  const [conversations, setConversations] = useState<SpaceConversation[]>([]);
  const [memories, setMemories] = useState<SpaceHubMemory[]>([]);
  const [messages, setMessages] = useState<SpaceHubMessage[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [hubData, convRes, memRes, msgRes] = await Promise.all([
        hubAPI.get(spaceId),
        spacesAPI.conversations(spaceId),
        hubAPI.listMemories(spaceId).catch(() => ({ memories: [] })),
        hubAPI.listMessages(spaceId).catch(() => ({ messages: [] })),
      ]);
      setHub(hubData);
      setConversations(convRes.conversations ?? []);
      setMemories(memRes.memories ?? []);
      setMessages(msgRes.messages ?? []);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load Hub");
    } finally {
      setLoading(false);
    }
  }, [spaceId]);

  const refreshConversations = useCallback(async () => {
    try {
      const convRes = await spacesAPI.conversations(spaceId);
      setConversations(convRes.conversations ?? []);
    } catch {
      return;
    }
  }, [spaceId]);

  const refreshMemories = useCallback(async () => {
    try {
      const memRes = await hubAPI.listMemories(spaceId);
      setMemories(memRes.memories ?? []);
    } catch {
      return;
    }
  }, [spaceId]);

  const refreshMessages = useCallback(async () => {
    try {
      const msgRes = await hubAPI.listMessages(spaceId);
      setMessages(msgRes.messages ?? []);
    } catch {
      return;
    }
  }, [spaceId]);

  const refreshHub = useCallback(async () => {
    try {
      const next = await hubAPI.get(spaceId);
      setHub(next);
    } catch {
      return;
    }
  }, [spaceId]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    const ofThisSpace = (event: Event) => {
      const detail = (event as CustomEvent<SpaceEvent>).detail;
      return detail?.space_id === spaceId ? detail : null;
    };
    const onHubEvent = (event: Event) => {
      const detail = ofThisSpace(event);
      if (!detail) return;
      if (detail.type === "orchestrator.updated") void refreshHub();
      if (detail.type === "core.memory.created" || detail.type === "core.memory.deleted")
        void refreshMemories();
      if (detail.type === "core.message.created") void refreshMessages();
    };
    const onConversation = (event: Event) => {
      const detail = ofThisSpace(event);
      if (detail?.type === "conversation.created" || detail?.type === "conversation.updated")
        void refreshConversations();
    };
    window.addEventListener(spaceCoreEvent, onHubEvent);
    window.addEventListener("misty:space-conversation-event", onConversation);
    return () => {
      window.removeEventListener(spaceCoreEvent, onHubEvent);
      window.removeEventListener("misty:space-conversation-event", onConversation);
    };
  }, [spaceId, refreshHub, refreshMemories, refreshMessages, refreshConversations]);

  useEffect(() => {
    if (hub) void syncHubAgent(spaceId, hub).catch(() => undefined);
  }, [spaceId, hub, memories]);

  if (loading && !hub) {
    return <PaneLoading label="Loading Hub" />;
  }

  if (error || !hub) {
    return (
      <ErrorState
        title="Hub could not be loaded"
        line={error ?? undefined}
        action={{ label: "Try again", onClick: () => void loadAll() }}
      />
    );
  }

  return (
    <FramedPage
      autoSaveId="space-hub"
      end={
        hub.enabled && hub.conversation_id
          ? {
              id: "hub-chat",
              label: `${hub.name} chat`,
              width: 420,
              minWidth: 320,
              maxWidth: 720,
              keep: true,
              touch: "push",
              content: (
                <ToolSuspense label="Loading the chat" what="Chat">
                  <HubThread spaceId={spaceId} hub={hub} />
                </ToolSuspense>
              ),
            }
          : null
      }
      header={
        <FramedBar
          start={
            <div className="flex min-w-0 items-center gap-1.5">
              <MobileBackSlot />
              <Text size="title" tone="bright" as="h1" className="min-w-0">
                <OverflowFadeText>Hub</OverflowFadeText>
              </Text>
            </div>
          }
        />
      }
    >
      <HubCanvas
        spaceId={spaceId}
        hub={hub}
        conversations={conversations}
        memories={memories}
        messages={messages}
        onUpdated={(next) => {
          setHub(next);
          void refreshConversations();
        }}
        onMemoriesChanged={() => void refreshMemories()}
        onConversationsChanged={() => void refreshConversations()}
        onMessagesChanged={() => void refreshMessages()}
      />
    </FramedPage>
  );
}
