import { adoptSignedOutAgents } from "@/features/agents/personal/agent_account";
import type { MistyState } from "./misty_state";
import { normalizeConversation, type MistyGet, type MistySet } from "./misty_store_updates";
import { keepUnchangedChats, localChats, markStoredChats } from "./local_chats";
import { syncLocalChats } from "./local_chat_sync";

let retryTimer: ReturnType<typeof setTimeout> | null = null;
let retryAttempt = 0;
const retryMaxMs = 30_000;
const failuresShown = 3;

function retryLater(get: MistyGet, accountId: string) {
  if (retryTimer) clearTimeout(retryTimer);
  const delay = Math.min(retryMaxMs, 1_000 * 2 ** retryAttempt);
  retryAttempt += 1;
  retryTimer = setTimeout(() => {
    retryTimer = null;
    if (get().accountId === accountId) void get().loadConversations();
  }, delay);
}

function settledRetries() {
  if (retryTimer) clearTimeout(retryTimer);
  retryTimer = null;
  retryAttempt = 0;
}

export function createLoadConversations(
  set: MistySet,
  get: MistyGet,
): MistyState["loadConversations"] {
  return async () => {
    const accountId = get().accountId;
    if (!accountId) return;
    set({ conversationsLoading: true });
    let read = false;
    try {
      void adoptSignedOutAgents(accountId).then((moved) => {
        if (moved > 0 && get().accountId === accountId) void get().loadConversations();
      });
      const saved = await localChats.conversations(accountId);
      const local = saved.map(normalizeConversation);
      markStoredChats(local, accountId);
      if (get().accountId === accountId && !get().conversations.length)
        set({ conversations: local });
      const synced = await syncLocalChats(accountId, local);
      read = true;
      settledRetries();
      if (get().accountId !== accountId) return;
      const conversations = keepUnchangedChats(
        get().conversations,
        synced.map(normalizeConversation),
      );
      markStoredChats(conversations, accountId);
      set({ conversations, conversationsLoading: false, conversationsError: null });
    } catch (error) {
      if (get().accountId !== accountId) return;
      if (!read) {
        retryLater(get, accountId);
        if (retryAttempt >= failuresShown)
          set({ conversationsError: error instanceof Error ? error.message : String(error) });
        return;
      }
      set({ conversationsLoading: false });
    }
  };
}
