import { create } from "zustand";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";
import { localChats } from "@/features/agents/conversations/state/local_chats";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useCompanionState } from "@/features/agents/tutor/cursor/companion_state";
import { submitWorkspaceMessage } from "./conversation_send";

export type SideThread =
  | {
      kind: "helper";
      conversationId: string;
      messageId: string;
      runId?: string;
      helperId: string;
    }
  | { kind: "thread"; conversationId: string; threadId: string };

interface SideThreadState {
  open: SideThread | null;
  show(thread: SideThread): void;
  close(): void;
}

export const useSideThread = create<SideThreadState>((set) => ({
  open: null,
  show: (open) => set({ open }),
  close: () => set({ open: null }),
}));

export function sideThreadKey(thread: SideThread | null) {
  if (!thread) return "";
  return thread.kind === "helper"
    ? `helper:${thread.messageId}:${thread.helperId}`
    : `thread:${thread.threadId}`;
}

export function branchTurns(messages: GlobalAiConversation["messages"]) {
  return messages.filter((message) => message.role === "assistant" && message.invocationId).length;
}

async function wholeHistory(conversation: GlobalAiConversation) {
  let older: GlobalAiConversation["messages"] = [];
  let before = conversation.messageBeforeSeq;
  let more = conversation.hasOlderMessages === true;
  const account = useMistyStore.getState().accountId;
  while (more && before !== undefined) {
    const page = await localChats.messagesPage(account, conversation.id, before);
    older = [...page.messages, ...older];
    before = page.beforeSeq;
    more = page.hasOlder;
  }
  return [...older, ...conversation.messages];
}

export async function createThreadFrom(conversationId: string, messageId: string, ask?: string) {
  const source = useMistyStore
    .getState()
    .conversations.find((conversation) => conversation.id === conversationId);
  if (!source) return;
  const messages = await wholeHistory(source);
  const index = messages.findIndex((message) => message.id === messageId);
  if (index < 0) return;
  const again = !ask && messages[index]!.role === "user";
  const asked = ask?.trim() || (again ? messages[index]!.content.trim() : "");
  const kept = messages
    .slice(0, again ? index : index + 1)
    .filter((message) => message.state !== "pending" && message.state !== "streaming")
    .map(({ activity: _activity, ...message }) => message);
  const now = new Date().toISOString();
  const thread: GlobalAiConversation = {
    ...source,
    id: `conversation_${crypto.randomUUID()}`,
    title: `${source.title || "New conversation"} (thread)`,
    createdAt: now,
    updatedAt: now,
    lastReadAt: now,
    markedUnread: undefined,
    pinnedAt: undefined,
    archivedAt: undefined,
    hasOlderMessages: false,
    messageBeforeSeq: undefined,
    messages: kept,
  };
  useMistyStore.setState((state) => ({ conversations: [thread, ...state.conversations] }));
  await invoke("thread_branch", {
    account: agentAccountId(),
    conversation: conversationId,
    thread: thread.id,
    turn: branchTurns(kept),
  }).catch(() => undefined);
  useSideThread.getState().show({ kind: "thread", conversationId, threadId: thread.id });
  if (asked)
    await submitWorkspaceMessage(
      asked,
      [],
      thread.id,
      false,
      useCompanionState.getState().presentation,
    );
}
