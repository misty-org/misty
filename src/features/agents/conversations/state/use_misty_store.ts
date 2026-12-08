import { create } from "zustand";
import { createMistyPanelState } from "./misty_panel_state";
import type { MistyState } from "./misty_state";
import { resetMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import { persistLocalChats } from "./local_chat_sync";
import { placeUnplacedChats } from "./conversation_space";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { createLoadConversations } from "./load_conversations";
import { createDeleteConversation } from "./delete_conversation";

export const useMistyStore = create<MistyState>((set, get) => ({
  ...createMistyPanelState(set, get),
  setAccount: (accountId) => {
    if (get().accountId === accountId) return;
    resetMistyDraftAttachments(accountId);
    createMistyPanelState(set, get).setAccount(accountId);
    set({ selectedAgentId: undefined });
  },
  loadConversations: createLoadConversations(set, get),
  deleteConversation: createDeleteConversation(set, get),
}));

persistLocalChats((listener) => useMistyStore.subscribe(listener));

export function placeChatsWithoutSpace() {
  const { accountId, conversations } = useMistyStore.getState();
  const known = usePersonalAgentsStore.getState();
  if (!accountId || known.accountId !== accountId || known.loading || known.error) return;
  const placed = placeUnplacedChats(conversations, known.agents);
  if (placed !== conversations) useMistyStore.setState({ conversations: placed });
}
