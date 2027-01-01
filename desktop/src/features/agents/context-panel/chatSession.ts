import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@api/native/invoke";
import { agentAccountId } from "@features/agents/personal/agentAccount";
import { useChatFolder } from "@features/agents/shared-folders/chatFolder";
import {
  useChatContextUsage,
  watchContextUsage,
} from "@features/agents/conversations/composer/controls/contextUsage";
import { useChatMessages } from "@features/agents/conversations/state/chatMessages";
import { chatUsage, type ChatUsage } from "@misty/agent-kit/conversation/chatUsage";
import { useTurnItemsStore, useTurnView } from "@features/agents/turns/turnItemsStore";
import type { TurnView } from "@misty/agent-kit/turns/turnView";
import type { LimitWindow as TurnLimitWindow } from "@misty/agent-kit/turns/turnItemTypes";
import type { LimitWindow } from "@features/agents/engine-config/usage";
import { useOverviewRead } from "./OverviewReads";

const noWindows: TurnLimitWindow[] = [];

const windowKind = (kind: string): LimitWindow["kind"] =>
  kind === "session" || kind === "weekly" ? kind : "other";

export function mergeLimitWindows(
  polled: readonly LimitWindow[],
  live: readonly TurnLimitWindow[],
): LimitWindow[] {
  const byId = new Map(polled.map((window) => [window.id, window]));
  for (const window of live) {
    const known = byId.get(window.id);
    byId.set(window.id, {
      id: window.id,
      kind: windowKind(window.kind),
      label: window.label ?? known?.label ?? null,
      usedPercent: Math.min(100, Math.max(0, window.usedPercent)),
      windowSeconds: window.windowSeconds ?? known?.windowSeconds ?? null,
      resetsAt: window.resetsAt ?? known?.resetsAt ?? null,
      status: (window.status ?? known?.status) as LimitWindow["status"],
    });
  }
  return [...byId.values()];
}

function useLatestRunId(): string | undefined {
  return useChatMessages().findLast(
    (message) => message.role === "assistant" && message.invocationId,
  )?.invocationId;
}

export function useLatestTurnLimits(): TurnLimitWindow[] {
  const runId = useLatestRunId();
  return useTurnItemsStore(
    (state) => (runId ? state.byRun[runId]?.limits : undefined) ?? noWindows,
  );
}

export function useLatestTurn(): TurnView | undefined {
  const runId = useLatestRunId();
  return useTurnView(runId, false);
}

export function useChatUsage(): ChatUsage {
  useEffect(() => watchContextUsage(), []);
  const messages = useChatMessages();
  const summary = useMemo(() => chatUsage(messages.map((message) => message.usage)), [messages]);
  const runIds = useMemo(
    () => messages.flatMap((message) => (message.invocationId ? [message.invocationId] : [])),
    [messages],
  );
  const live = useChatContextUsage(runIds);
  return { ...summary, used: summary.used ?? live?.used, window: summary.window ?? live?.window };
}

export interface ContextCategory {
  name: string;
  tokens: number;
  kind: "used" | "deferred" | "buffer" | "free" | string;
}

export interface ContextBreakdown {
  model: string;
  used: number;
  window: number;
  autoCompactAt?: number | null;
  categories: ContextCategory[];
}

export function useContextBreakdown(
  conversationId: string,
  engine: string,
  replies: number,
): ContextBreakdown | null {
  const { folder, loaded } = useChatFolder(conversationId);
  const [found, setFound] = useState<ContextBreakdown | null>(null);
  // The newest read. Only its answer is shown, and none once the chat has moved on.
  const newest = useRef<symbol | null>(null);
  const read = useCallback(async () => {
    if (engine !== "claude" || !loaded) return;
    const mine = Symbol();
    newest.current = mine;
    const value = await invoke<ContextBreakdown | null>("engine_context_usage", {
      account: agentAccountId(),
      conversation: conversationId,
      engine,
      folder,
    }).catch(() => null);
    if (mine === newest.current) setFound(value);
  }, [conversationId, engine, folder, loaded]);
  useEffect(() => {
    void read();
    return () => {
      newest.current = null;
    };
  }, [read, replies]);
  useOverviewRead(read);
  return engine === "claude" ? found : null;
}
