import { useEffect, useMemo, useState } from "react";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import {
  useChatContextUsage,
  watchContextUsage,
} from "@/features/agents/conversations/composer/controls/context_usage";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { chatUsage, type ChatUsage } from "./chat_usage";
import { useTurnItemsStore, useTurnView } from "@/features/agents/turns/turn_items_store";
import type { TurnView } from "@/features/agents/turns/turn_view";
import type { LimitWindow as TurnLimitWindow } from "@/features/agents/turns/turn_item_types";
import type { LimitWindow } from "@/features/engine-config/usage";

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

function useLatestRunId(conversationId: string): string | undefined {
  return useMistyStore((state) => {
    const messages = state.conversations.find((chat) => chat.id === conversationId)?.messages;
    for (let index = (messages?.length ?? 0) - 1; index >= 0; index -= 1) {
      const message = messages![index]!;
      if (message.role === "assistant" && message.invocationId) return message.invocationId;
    }
    return undefined;
  });
}

export function useLatestTurnLimits(conversationId: string): TurnLimitWindow[] {
  const runId = useLatestRunId(conversationId);
  return useTurnItemsStore(
    (state) => (runId ? state.byRun[runId]?.limits : undefined) ?? noWindows,
  );
}

export function useLatestTurn(conversationId: string): TurnView | undefined {
  const runId = useLatestRunId(conversationId);
  return useTurnView(runId, false);
}

export function useChatUsage(conversationId: string): ChatUsage {
  useEffect(() => watchContextUsage(), []);
  const messages = useMistyStore(
    (state) => state.conversations.find((chat) => chat.id === conversationId)?.messages,
  );
  const summary = useMemo(
    () => chatUsage((messages ?? []).map((message) => message.usage)),
    [messages],
  );
  const runIds = useMemo(
    () =>
      (messages ?? []).flatMap((message) => (message.invocationId ? [message.invocationId] : [])),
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
  useEffect(() => {
    if (engine !== "claude" || !loaded) return;
    let live = true;
    void invoke<ContextBreakdown | null>("engine_context_usage", {
      account: agentAccountId(),
      conversation: conversationId,
      engine,
      folder,
    }).then(
      (value) => live && setFound(value),
      () => live && setFound(null),
    );
    return () => {
      live = false;
    };
  }, [conversationId, engine, folder, loaded, replies]);
  return engine === "claude" ? found : null;
}
