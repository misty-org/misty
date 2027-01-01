import { create } from "zustand";
import { setRunStateAccount } from "@features/agents/tools/run-state/documents";
import { collaborationAPI } from "./api";
import type {
  ConversationCollaboration,
  ConversationMode,
  PermissionMode,
} from "@misty/agent-kit/plans/planTypes";

const empty = (): ConversationCollaboration => ({
  mode: "act",
  permissionMode: "",
});

interface CollaborationStore {
  accountId: string;
  byConversation: Record<string, ConversationCollaboration>;
  draftMode: ConversationMode;
  draftPermissionMode: PermissionMode | "";
  error: string;
  setAccount(accountId: string): void;
  load(conversationId: string): Promise<ConversationCollaboration | undefined>;
  modeFor(conversationId?: string): ConversationMode;
  setMode(conversationId: string | undefined, mode: ConversationMode): Promise<void>;
  adoptDraftMode(conversationId: string): void;
}

const loading = new Map<string, Promise<ConversationCollaboration | undefined>>();

export const useCollaborationStore = create<CollaborationStore>((set, get) => {
  const patch = (
    conversationId: string,
    update: (current: ConversationCollaboration) => Partial<ConversationCollaboration>,
  ) =>
    set((state) => {
      const current = state.byConversation[conversationId] ?? empty();
      return {
        byConversation: {
          ...state.byConversation,
          [conversationId]: { ...current, ...update(current) },
        },
      };
    });
  const sameAccount = (accountId: string) => get().accountId === accountId;
  return {
    accountId: "",
    byConversation: {},
    draftMode: "act",
    draftPermissionMode: "",
    error: "",
    setAccount(accountId) {
      if (accountId === get().accountId) return;
      setRunStateAccount(accountId);
      loading.clear();
      set({
        accountId,
        byConversation: {},
        draftMode: "act",
        draftPermissionMode: "",
        error: "",
      });
    },
    async load(conversationId) {
      if (!conversationId) return undefined;
      const accountId = get().accountId;
      const pending = loading.get(conversationId);
      if (pending) return pending;
      const request = collaborationAPI
        .get(conversationId)
        .then((value) => {
          if (!sameAccount(accountId)) return undefined;
          const normalized: ConversationCollaboration = { ...empty(), ...value };
          set((state) => ({
            byConversation: { ...state.byConversation, [conversationId]: normalized },
          }));
          return normalized;
        })
        .catch(() => undefined)
        .finally(() => loading.delete(conversationId));
      loading.set(conversationId, request);
      return request;
    },
    modeFor(conversationId) {
      if (!conversationId) return get().draftMode;
      return get().byConversation[conversationId]?.mode ?? "act";
    },
    async setMode(conversationId, mode) {
      if (!conversationId) {
        set({ draftMode: mode });
        return;
      }
      const previous = get().modeFor(conversationId);
      patch(conversationId, () => ({ mode }));
      try {
        await collaborationAPI.setMode(conversationId, mode);
      } catch (error) {
        patch(conversationId, () => ({ mode: previous }));
        set({ error: error instanceof Error ? error.message : "Misty couldn't change the mode." });
      }
    },
    adoptDraftMode(conversationId) {
      if (!conversationId || get().byConversation[conversationId]) return;
      patch(conversationId, () => ({
        mode: get().draftMode,
        permissionMode: get().draftPermissionMode,
      }));
      set({ draftMode: "act", draftPermissionMode: "" });
    },
  };
});
