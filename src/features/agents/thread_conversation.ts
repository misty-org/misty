import type { ThreadPlace } from "./channel-threads/thread_types";
import {
  readThreadDraft,
  threadDraftKey,
  writeThreadDraft,
} from "./conversations/composer/prompt_stash";
import { useMistyStore } from "./conversations/state/use_misty_store";

// Keep the full desktop composer behind HubThread’s existing lazy boundary.
export { AgentThreadConversation } from "./channel-threads/AgentThreadConversation";

// Stage the dashboard prompt locally. Opening the conversation does not send
// it or publish a typing event, and existing work in the thread stays intact.
export function appendThreadDraft(accountId: string, place: ThreadPlace, text: string) {
  const store = useMistyStore.getState();
  if (!text.trim() || !accountId || store.accountId !== accountId) return false;
  const scope = threadDraftKey(accountId, place);
  const previous = readThreadDraft(store, scope);
  const next = previous ? [previous, text].join("\n\n") : text;
  useMistyStore.setState(writeThreadDraft(store, scope, next));
  return true;
}
