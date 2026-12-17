import { createContext } from "react";
import { create } from "zustand";
import { readAPISessionGeneration } from "@/api/client/session";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import { useSideThread } from "./side_thread";
import { replyPrompt } from "./reply_quote";

export interface SideChatTarget {
  openThread?(id: string): void;
  origin: ThreadPlace;
  account: string;
  writable: boolean;
  single: boolean;
}

export const SideChatAccess = createContext<SideChatTarget | null>(null);

export interface SideDraft {
  text: string;
  quotes: readonly string[];
  focus?: number;
  pending?: boolean;
  // A failed first send may have already created its thread. Retry in place.
  created?: string;
  retry?: { nonce: string; prompt: string };
}
export const blankSideDraft: SideDraft = { text: "", quotes: [] };
export const useSideDrafts = create<{ owner?: string; drafts: Record<string, SideDraft> }>()(
  () => ({ drafts: {} }),
);

function owner(account: string) {
  return JSON.stringify([account, readAPISessionGeneration()]);
}
export function sideScope(target: SideChatTarget, threadId?: string) {
  const { account, origin, single } = target;
  return JSON.stringify([
    owner(account),
    origin.spaceId,
    origin.channelId,
    origin.projectId,
    origin.agentId,
    origin.threadId,
    single,
    threadId ?? "",
  ]);
}
export function updateSideDraft(scope: string, draft: SideDraft | undefined) {
  const account = owner(agentAccountId());
  useSideDrafts.setState((state) => {
    const drafts = state.owner === account ? { ...state.drafts } : {};
    if (draft) drafts[scope] = draft;
    else delete drafts[scope];
    return { owner: account, drafts };
  });
}
export function sidePrompt(draft: SideDraft) {
  const text = draft.text.trim();
  return draft.quotes.length ? replyPrompt(draft.quotes.join("\n\n"), text) : text;
}

// T3's Ask in side chat starts with a local draft. No thread, message or
// participant is created by selecting text, opening the pane or cancelling.
export function stageSideQuote(target: SideChatTarget, text: string, alternate?: boolean) {
  if (!target.single || !target.writable || !text.trim() || target.account !== agentAccountId())
    return false;
  const scope = sideScope(target);
  const draft = useSideDrafts.getState().drafts[scope] ?? blankSideDraft;
  if (draft.pending) return false;
  updateSideDraft(scope, {
    ...draft,
    quotes: draft.quotes.includes(text) ? draft.quotes : [...draft.quotes, text],
    focus: (draft.focus ?? 0) + 1,
  });
  const conversationId = target.origin.threadId;
  const open = useSideThread.getState().open;
  const previous = open?.conversationId === conversationId ? open : null;
  useSideThread.getState().show(
    {
      kind: "draft",
      conversationId,
      previousFrame:
        previous?.kind === "thread"
          ? previous.frame
          : previous?.kind === "draft"
            ? previous.previousFrame
            : undefined,
      previousThreadId:
        previous?.kind === "thread"
          ? previous.threadId
          : previous?.kind === "draft"
            ? previous.previousThreadId
            : undefined,
    },
    alternate,
  );
  return true;
}
