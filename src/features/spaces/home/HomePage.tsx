import { useCallback, useEffect, useState } from "react";
import { ErrorState, FramedBar, FramedPage, OverflowFadeText, PaneLoading, Text } from "@misty/ui";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import { spaceCoreEvent } from "@/features/spaces/list/apply_realtime_event";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceEvent } from "@/features/spaces/api/dto/entities";
import {
  orchestratorAPI,
  type SpaceCoreMemory,
  type SpaceCoreMessage,
  type SpaceOrchestrator,
} from "./home_api";
import { CoreDiagramCanvas } from "./HomeDiagramCanvas";
import { CoreTaskList } from "./CoreTaskList";

export function HomePage({ spaceId }: { spaceId: string }) {
  const [core, setCore] = useState<SpaceOrchestrator | null>(null);
  const [conversations, setConversations] = useState<SpaceConversation[]>([]);
  const [memories, setMemories] = useState<SpaceCoreMemory[]>([]);
  const [messages, setMessages] = useState<SpaceCoreMessage[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [orch, convRes, memRes, msgRes] = await Promise.all([
        orchestratorAPI.get(spaceId),
        spacesAPI.conversations(spaceId),
        orchestratorAPI.listMemories(spaceId).catch(() => ({ memories: [] })),
        orchestratorAPI.listMessages(spaceId).catch(() => ({ messages: [] })),
      ]);
      setCore(orch);
      setConversations(convRes.conversations ?? []);
      setMemories(memRes.memories ?? []);
      setMessages(msgRes.messages ?? []);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load Core");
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
      const memRes = await orchestratorAPI.listMemories(spaceId);
      setMemories(memRes.memories ?? []);
    } catch {
      return;
    }
  }, [spaceId]);

  const refreshMessages = useCallback(async () => {
    try {
      const msgRes = await orchestratorAPI.listMessages(spaceId);
      setMessages(msgRes.messages ?? []);
    } catch {
      return;
    }
  }, [spaceId]);

  const refreshCore = useCallback(async () => {
    try {
      const next = await orchestratorAPI.get(spaceId);
      setCore(next);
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
    const onCore = (event: Event) => {
      const detail = ofThisSpace(event);
      if (!detail) return;
      if (detail.type === "orchestrator.updated") void refreshCore();
      if (detail.type === "core.memory.created" || detail.type === "core.memory.deleted")
        void refreshMemories();
      if (detail.type === "core.message.created") void refreshMessages();
    };
    const onConversation = (event: Event) => {
      const detail = ofThisSpace(event);
      if (detail?.type === "conversation.created" || detail?.type === "conversation.updated")
        void refreshConversations();
    };
    window.addEventListener(spaceCoreEvent, onCore);
    window.addEventListener("misty:space-conversation-event", onConversation);
    return () => {
      window.removeEventListener(spaceCoreEvent, onCore);
      window.removeEventListener("misty:space-conversation-event", onConversation);
    };
  }, [spaceId, refreshCore, refreshMemories, refreshMessages, refreshConversations]);

  if (loading && !core) {
    return <PaneLoading label="Loading Core" />;
  }

  if (error || !core) {
    return (
      <ErrorState
        title="Core could not be loaded"
        line={error ?? undefined}
        action={{ label: "Try again", onClick: () => void loadAll() }}
      />
    );
  }

  return (
    <FramedPage
      autoSaveId="space-home"
      header={
        <FramedBar
          start={
            <div className="flex min-w-0 items-center gap-1.5">
              <MobileBackSlot />
              <Text size="title" tone="bright" as="h1" className="min-w-0">
                <OverflowFadeText>Core</OverflowFadeText>
              </Text>
            </div>
          }
        />
      }
    >
      <div className="flex min-h-0 flex-1 flex-col overflow-auto">
        {core.enabled &&
        !conversations.some((c) => c.kind === "agent" && !c.archived_at) ? (
          <div className="border-b border-border/60 bg-muted/20 px-4 py-2">
            <Text size="meta" tone="muted" wrap>
              No agent channel is set up yet — create an agent channel and turn on Take runs in its
              settings so Core can delegate work.
            </Text>
          </div>
        ) : null}
        <CoreDiagramCanvas
          spaceId={spaceId}
          core={core}
          conversations={conversations}
          memories={memories}
          onUpdated={(next) => {
            setCore(next);
            void refreshConversations();
          }}
          onMemoriesChanged={() => void refreshMemories()}
          onConversationsChanged={() => void refreshConversations()}
        />
        <div className="mx-auto w-full max-w-2xl px-4 pb-6">
          <CoreTaskList
            spaceId={spaceId}
            messages={messages}
            conversations={conversations}
            onMutated={() => {
              void refreshConversations();
              void refreshMessages();
            }}
          />
        </div>
      </div>
    </FramedPage>
  );
}
