import { useCallback, useEffect, useState } from "react";
import { ErrorState, FramedBar, FramedPage, OverflowFadeText, PaneLoading, Text } from "@misty/ui";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import { spaceCoreEvent } from "@/features/spaces/list/apply_realtime_event";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceEvent } from "@/features/spaces/api/dto/entities";
import { orchestratorAPI, type SpaceCoreMemory, type SpaceOrchestrator } from "./home_api";
import { CoreDiagramCanvas } from "./HomeDiagramCanvas";

export function HomePage({ spaceId }: { spaceId: string }) {
  const [core, setCore] = useState<SpaceOrchestrator | null>(null);
  const [conversations, setConversations] = useState<SpaceConversation[]>([]);
  const [memories, setMemories] = useState<SpaceCoreMemory[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [orch, convRes, memRes] = await Promise.all([
        orchestratorAPI.get(spaceId),
        spacesAPI.conversations(spaceId),
        orchestratorAPI.listMemories(spaceId).catch(() => ({ memories: [] })),
      ]);
      setCore(orch);
      setConversations(convRes.conversations ?? []);
      setMemories(memRes.memories ?? []);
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
  }, [spaceId, refreshCore, refreshMemories, refreshConversations]);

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
    </FramedPage>
  );
}
