import { useEffect, useMemo, useState } from "react";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import {
  useChatContextUsage,
  watchContextUsage,
} from "@/features/agents/conversations/composer/controls/context_usage";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import {
  useEngineTurnStore,
  type EngineTurn,
} from "@/features/agents/conversations/view/engine/engine_turn_store";
import { chatUsage, type ChatUsage } from "./chat_usage";

export function useLatestTurn(conversationId: string): EngineTurn | undefined {
  const runId = useMistyStore((state) => {
    const messages = state.conversations.find((chat) => chat.id === conversationId)?.messages;
    for (let index = (messages?.length ?? 0) - 1; index >= 0; index -= 1) {
      const message = messages![index]!;
      if (message.role === "assistant" && message.invocationId) return message.invocationId;
    }
    return undefined;
  });
  return useEngineTurnStore((state) => (runId ? state.byRun[runId] : undefined));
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
