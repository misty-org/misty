// Adapted from T3 Code apps/web/src/{promptStashStore,components/chat/useComposerStash}.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc.
import type { DraftQuote } from "@/features/agents/conversations/view/citations/assistant_selection";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";
import type { MistyState } from "@/features/agents/conversations/state/misty_state";
import { useMistyDraftAttachments } from "./draft_attachments";
import { sanitizeDraftContext, type DraftContextRecord } from "./rich_draft_context";

export const MAX_STASH_ENTRIES = 100;
export interface PromptStashEntry {
  id: string;
  prompt: string;
  createdAt: string;
  attachments: MistyImageAttachment[];
  reply?: { text: string; mine: boolean; quotes?: readonly DraftQuote[] };
  context?: DraftContextRecord[];
}
export const emptyStash: readonly PromptStashEntry[] = [];

export function threadDraftKey(accountId: string, place: ThreadPlace) {
  return JSON.stringify([accountId, place.spaceId, place.channelId, place.threadId]);
}

// Keep the public query for existing handoffs, but never show a restored prompt in a sibling pane.
export function readThreadDraft(
  state: Pick<MistyState, "query" | "queryScope" | "threadDrafts">,
  scope: string,
) {
  if (!state.queryScope && state.query) return state.query;
  return state.threadDrafts?.[scope] ?? "";
}

export function writeThreadDraft(
  state: Pick<MistyState, "threadDrafts">,
  scope: string,
  query: string,
) {
  const threadDrafts = { ...state.threadDrafts };
  if (query) threadDrafts[scope] = query;
  else delete threadDrafts[scope];
  return { threadDrafts, query, queryScope: query ? scope : undefined };
}

interface StashTarget {
  accountId: string;
  generation: number;
  scope: string;
  conversationId: string;
}
type StashAction =
  | {
      kind: "stash";
      prompt: string;
      reply?: PromptStashEntry["reply"];
      context?: readonly unknown[];
    }
  | { kind: "restore"; id: string; prompt: string; reply?: PromptStashEntry["reply"] }
  | { kind: "delete"; id: string };
type Result =
  | { error: string }
  | { prompt: string; reply?: PromptStashEntry["reply"]; context?: DraftContextRecord[] }
  | { deleted: MistyImageAttachment[] };

// Move handles to already prepared local files. No second upload, cross-window
// broadcast, or plaintext copy of the prompt in browser storage.
export function updatePromptStash(target: StashTarget, action: StashAction): Result {
  const state = useMistyDraftAttachments.getState();
  const { scope, conversationId } = target;
  if (
    !conversationId ||
    !target.accountId ||
    state.accountId !== target.accountId ||
    state.generation !== target.generation
  )
    return { error: "Reopen this thread before changing its stash." };
  const entries = state.stashes[scope] ?? [];
  const attachments = state.drafts[conversationId] ?? [];
  const commit = (next: PromptStashEntry[], files: MistyImageAttachment[]) => {
    const stashes = { ...state.stashes };
    if (next.length) stashes[scope] = next;
    else delete stashes[scope];
    useMistyDraftAttachments.setState({
      stashes,
      drafts: { ...state.drafts, [conversationId]: files },
    });
  };
  if (action.kind !== "delete" && attachments.some((file) => file.state !== "ready")) {
    return { error: "Finish or remove pending attachments before using the stash." };
  }
  if (action.kind === "stash") {
    const prompt = action.prompt.trimEnd();
    if (!prompt && !attachments.length && !action.reply?.text)
      return { error: "Write a prompt, quote an excerpt or attach a file first." };
    if (entries.length >= MAX_STASH_ENTRIES)
      return { error: "Restore or delete a stashed prompt to make room." };
    const sanitizedContext = action.context ? sanitizeDraftContext(action.context) : [];
    commit(
      [
        {
          id: crypto.randomUUID(),
          createdAt: new Date().toISOString(),
          prompt,
          attachments,
          reply: action.reply,
          ...(sanitizedContext.length ? { context: sanitizedContext } : {}),
        },
        ...entries,
      ],
      [],
    );
    return { prompt: "" };
  }
  const entry = entries.find((item) => item.id === action.id);
  if (!entry) return { error: "That prompt is no longer stashed." };
  const remaining = entries.filter((item) => item.id !== action.id);
  if (action.kind === "delete") {
    commit(remaining, attachments);
    return { deleted: entry.attachments };
  }
  if (
    entry.reply &&
    action.reply &&
    (entry.reply.text !== action.reply.text ||
      entry.reply.mine !== action.reply.mine ||
      entry.reply.quotes !== action.reply.quotes)
  )
    return { error: "Finish or cancel your current reply before restoring this reply." };
  if (attachments.length + entry.attachments.length > 4)
    return { error: "Remove an attachment first. A message can hold four files." };
  const currentPrompt = action.prompt;
  const restoredPrompt = entry.prompt;
  const nextPrompt =
    restoredPrompt.length === 0
      ? currentPrompt
      : currentPrompt.trim().length
        ? `${currentPrompt.trimEnd()}\n\n${restoredPrompt}`
        : restoredPrompt;
  const restoredContext = entry.context ? sanitizeDraftContext(entry.context) : [];
  commit(remaining, [...attachments, ...entry.attachments]);
  return {
    prompt: nextPrompt,
    reply: entry.reply ?? action.reply,
    ...(restoredContext.length ? { context: restoredContext } : {}),
  };
}
