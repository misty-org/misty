import { create } from "zustand";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";

export interface ThreadTurn {
  n: number;
  runId: string;
  files: string[];
  artifacts: number;
}

export interface ThreadTurns {
  current: number;
  turns: ThreadTurn[];
}

interface ThreadTurnsState {
  byThread: Record<string, ThreadTurns>;
  moving: Record<string, boolean>;
}

export const useThreadTurns = create<ThreadTurnsState>(() => ({
  byThread: {},
  moving: {},
}));

export function showSharedTurns(threadId: string, turns: ThreadTurns) {
  useThreadTurns.setState((state) => ({
    byThread: { ...state.byThread, [threadId]: turns },
  }));
}

export function setTurnsMoving(threadId: string, moving: boolean) {
  useThreadTurns.setState((state) => ({ moving: { ...state.moving, [threadId]: moving } }));
}

export function rewound(turns: ThreadTurns | undefined) {
  const last = turns?.turns.reduce((most, turn) => Math.max(most, turn.n), 0) ?? 0;
  return Boolean(turns && turns.current < last);
}

export function keptMessages(
  messages: readonly GlobalAiMessage[],
  turns: ThreadTurns | undefined,
): readonly GlobalAiMessage[] {
  if (!turns || !rewound(turns)) return messages;
  const later = new Set(
    turns.turns.filter((turn) => turn.n > turns.current).map((turn) => turn.runId),
  );
  const first = messages.findIndex(
    (message) =>
      message.role === "assistant" && message.invocationId && later.has(message.invocationId),
  );
  if (first < 0) return messages;
  let cut = first;
  while (cut > 0 && messages[cut - 1]!.role === "user") cut -= 1;
  return messages.slice(0, cut);
}
