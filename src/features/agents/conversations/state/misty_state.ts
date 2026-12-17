import type { GlobalAiContextRef, GlobalAiConversation } from "./conversation_types";
export interface MistyState {
  selectedAgentId?: string;
  accountId: string;
  query: string;
  queryScope?: string;
  threadDrafts?: Record<string, string>;
  conversationsLoading: boolean;
  conversationsError: string | null;
  error: string | null;
  context: GlobalAiContextRef[];
  conversations: GlobalAiConversation[];
  activeConversationId: string;
  setAccount: (accountId: string) => void;
  setQuery: (query: string) => void;
  setContext: (context: GlobalAiContextRef[]) => void;
  removeContext: (id: string) => void;
  loadConversations: () => Promise<void>;
  deleteConversation: (conversationId: string) => Promise<void>;
}
