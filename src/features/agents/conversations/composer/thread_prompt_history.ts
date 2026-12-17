// Adapted from T3 Code apps/web/src/components/chat/composerPromptHistory.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc.
import type { OpenedMessage } from "@/features/agents/channel-threads/thread_types";
import { splitReplyQuote } from "@/features/agents/conversations/view/reply_quote";

export interface PromptHistoryEntry {
  id: string;
  prompt: string;
}

export interface PromptHistory {
  entries: readonly PromptHistoryEntry[];
  loadEarlier?: () => Promise<void>;
}

export interface PromptHistoryPosition {
  entryId: string;
  recalled: string;
}

// A Space thread may include teammates, agents, queued automations and task
// reports. Only recall this person's sent prompts from this exact thread.
export function buildComposerPromptHistoryEntries(
  messages: readonly OpenedMessage[],
  threadId: string,
  me: string,
): PromptHistoryEntry[] {
  const entries: PromptHistoryEntry[] = [];
  if (!me || !threadId) return entries;
  for (const message of messages) {
    const { row, text, failed } = message;
    if (
      failed ||
      !text ||
      row.kind !== "person" ||
      row.sender_user_id !== me ||
      row.thread_id !== threadId
    )
      continue;
    if (row.body && typeof row.body === "object" && "coreTask" in row.body && row.body.coreTask)
      continue;
    const prompt = splitReplyQuote(text).body.trimEnd();
    if (!prompt) continue;
    const entry = { id: row.id, prompt };
    if (entries.at(-1)?.prompt === prompt) entries[entries.length - 1] = entry;
    else entries.push(entry);
  }
  return entries;
}

function findActive(entries: readonly PromptHistoryEntry[], position: PromptHistoryPosition) {
  const byId = entries.findIndex((entry) => entry.id === position.entryId);
  if (byId >= 0) return byId;
  return entries.findLastIndex((entry) => entry.prompt === position.recalled);
}

function recall(entry: PromptHistoryEntry) {
  return { position: { entryId: entry.id, recalled: entry.prompt }, prompt: entry.prompt };
}

export function stepComposerPromptHistory(input: {
  direction: "backward" | "forward";
  entries: readonly PromptHistoryEntry[];
  position: PromptHistoryPosition | null;
  currentPrompt: string;
}) {
  const { entries, position, currentPrompt } = input;
  const activeIndex =
    position && position.recalled === currentPrompt ? findActive(entries, position) : -1;
  if (input.direction === "backward") {
    if (activeIndex < 0 && currentPrompt.length > 0) return null;
    const entry = entries[activeIndex < 0 ? entries.length - 1 : activeIndex - 1];
    return entry ? recall(entry) : null;
  }
  if (activeIndex < 0) return null;
  const entry = entries[activeIndex + 1];
  return entry ? recall(entry) : { position: null, prompt: "" };
}
