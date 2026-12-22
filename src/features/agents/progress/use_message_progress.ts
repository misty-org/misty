import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import type { AiProgressItem } from "@/features/agents/runs/invocations/invocation_types";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { useEffect, useState } from "react";

type StoredHistory = Awaited<ReturnType<typeof aiSurfaceAPI.invocationProgress>>;

const finished = new Map<string, Promise<StoredHistory>>();

function settled(message: GlobalAiMessage) {
  return (
    message.state === "completed" || message.state === "failed" || message.state === "canceled"
  );
}

export function useMessageProgress(message: GlobalAiMessage): AiProgressItem[] | undefined {
  const invocationId = message.role === "assistant" ? message.invocationId : undefined;
  const fetchable = !message.progress && Boolean(invocationId) && settled(message);
  const [loaded, setLoaded] = useState<{ id: string; items: AiProgressItem[] }>();
  useEffect(() => {
    if (!fetchable || !invocationId) return;
    let current = true;
    let request = finished.get(invocationId);
    if (!request) {
      request = aiSurfaceAPI.invocationProgress(invocationId).catch(() => {
        finished.delete(invocationId);
        return { items: [] };
      });
      finished.set(invocationId, request);
    }
    void request.then((stored) => {
      if (current) setLoaded({ id: invocationId, items: stored.items ?? [] });
    });
    return () => {
      current = false;
    };
  }, [fetchable, invocationId]);
  if (message.progress) return message.progress;
  return loaded && loaded.id === invocationId ? loaded.items : undefined;
}
