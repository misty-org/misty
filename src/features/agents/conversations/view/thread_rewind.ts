import { create } from "zustand";
import { invoke } from "@/native/invoke";
import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@/features/agents/conversations/state/conversation_types";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";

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

export const useThreadTurns = create<ThreadTurnsState>(() => ({ byThread: {}, moving: {} }));

function keep(conversationId: string, turns: ThreadTurns) {
  useThreadTurns.setState((state) => ({
    byThread: { ...state.byThread, [conversationId]: turns },
  }));
}

export async function loadThreadTurns(conversationId: string) {
  const turns = await invoke<ThreadTurns>("thread_turns", { conversationId }).catch(() => null);
  if (turns) keep(conversationId, turns);
  return turns;
}

export function turnOfRun(conversationId: string, runId: string | undefined) {
  if (!runId) return undefined;
  return useThreadTurns
    .getState()
    .byThread[conversationId]?.turns.find((turn) => turn.runId === runId);
}

export function rewound(turns: ThreadTurns | undefined) {
  const last = turns?.turns.reduce((most, turn) => Math.max(most, turn.n), 0) ?? 0;
  return Boolean(turns && turns.current < last);
}

async function move(conversationId: string, toTurn: number, forward: boolean) {
  if (useThreadTurns.getState().moving[conversationId]) return;
  useThreadTurns.setState((state) => ({ moving: { ...state.moving, [conversationId]: true } }));
  try {
    const moved = await invoke<{ current: number }>(forward ? "thread_forward" : "thread_rewind", {
      conversationId,
      toTurn,
    });
    const known = useThreadTurns.getState().byThread[conversationId];
    if (known) keep(conversationId, { ...known, current: moved.current });
    await loadThreadTurns(conversationId);
  } finally {
    useThreadTurns.setState((state) => ({ moving: { ...state.moving, [conversationId]: false } }));
  }
}

export const rewindThread = (conversationId: string, toTurn: number) =>
  move(conversationId, toTurn, false);

export const forwardThread = (conversationId: string, toTurn: number) =>
  move(conversationId, toTurn, true);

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

export function rewoundConversation(conversation: GlobalAiConversation | undefined) {
  if (!conversation) return conversation;
  const messages = keptMessages(
    conversation.messages,
    useThreadTurns.getState().byThread[conversation.id],
  );
  return messages === conversation.messages
    ? conversation
    : { ...conversation, messages: [...messages] };
}

export async function dropRewoundTurns(conversationId: string) {
  const turns = useThreadTurns.getState().byThread[conversationId];
  if (!rewound(turns)) return;
  const conversation = useMistyStore
    .getState()
    .conversations.find((item) => item.id === conversationId);
  if (!conversation) return;
  const kept = keptMessages(conversation.messages, turns);
  const dropped = conversation.messages[kept.length];
  if (dropped) useMistyStore.getState().rewindConversation(conversationId, dropped.id);
  keep(conversationId, {
    current: turns!.current,
    turns: turns!.turns.filter((turn) => turn.n <= turns!.current),
  });
}
