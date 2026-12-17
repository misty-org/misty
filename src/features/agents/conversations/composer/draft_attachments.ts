import type { PromptStashEntry } from "./prompt_stash";
import { create } from "zustand";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";

const empty: MistyImageAttachment[] = [];
export const useMistyDraftAttachments = create<{
  accountId: string;
  generation: number;
  stashes: Record<string, PromptStashEntry[]>;
  drafts: Record<string, MistyImageAttachment[]>;
  replies: Record<string, PromptStashEntry["reply"]>;
}>(() => ({ accountId: "", generation: 0, drafts: {}, stashes: {}, replies: {} }));

export function resetMistyDraftAttachments(accountId: string) {
  const state = useMistyDraftAttachments.getState();
  if (state.accountId === accountId) return;
  [
    ...Object.values(state.drafts).flat(),
    ...Object.values(state.stashes).flatMap((entries) =>
      entries.flatMap((entry) => entry.attachments),
    ),
  ].forEach((item) => {
    if (item.previewUrl.startsWith("blob:")) URL.revokeObjectURL(item.previewUrl);
  });
  useMistyDraftAttachments.setState({
    accountId,
    generation: state.generation + 1,
    drafts: {},
    stashes: {},
    replies: {},
  });
}

export function readMistyDraftAttachments(accountId: string, conversationId: string) {
  const state = useMistyDraftAttachments.getState();
  return state.accountId === accountId ? (state.drafts[conversationId] ?? empty) : empty;
}

export function updateMistyDraftAttachments(
  accountId: string,
  conversationId: string,
  update: (items: MistyImageAttachment[]) => MistyImageAttachment[],
  generation?: number,
) {
  const state = useMistyDraftAttachments.getState();
  if (
    state.accountId !== accountId ||
    (generation !== undefined && state.generation !== generation)
  )
    return;
  useMistyDraftAttachments.setState({
    drafts: { ...state.drafts, [conversationId]: update(state.drafts[conversationId] ?? empty) },
  });
}
