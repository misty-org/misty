import { create } from "zustand";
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
  byConversation: Record<string, ConversationCollaboration>;
  draftMode: ConversationMode;
  draftPermissionMode: PermissionMode | "";
  load(conversationId: string): Promise<ConversationCollaboration | undefined>;
  modeFor(conversationId?: string): ConversationMode;
  setMode(conversationId: string | undefined, mode: ConversationMode): Promise<void>;
}

const loading = new Map<string, Promise<ConversationCollaboration | undefined>>();

/** Each chat's mode and permission mode, and the ones a chat that doesn't exist yet starts with. */
export const useCollaborationStore = create<CollaborationStore>((set, get) => {
  const patch = (conversationId: string, change: Partial<ConversationCollaboration>) =>
    set((state) => ({
      byConversation: {
        ...state.byConversation,
        [conversationId]: {
          ...(state.byConversation[conversationId] ?? empty()),
          ...change,
        },
      },
    }));
  return {
    byConversation: {},
    draftMode: "act",
    draftPermissionMode: "",
    async load(conversationId) {
      if (!conversationId) return undefined;
      const pending = loading.get(conversationId);
      if (pending) return pending;
      const request = collaborationAPI
        .get(conversationId)
        .then((value) => {
          const normalized: ConversationCollaboration = { ...empty(), ...value };
          patch(conversationId, normalized);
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
      patch(conversationId, { mode });
      try {
        await collaborationAPI.setMode(conversationId, mode);
      } catch {
        patch(conversationId, { mode: previous });
      }
    },
  };
});
