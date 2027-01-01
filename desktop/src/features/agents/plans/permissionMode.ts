import { collaborationAPI } from "./api";
import { useCollaborationStore } from "./store";
import type { ConversationCollaboration, PermissionMode } from "@misty/agent-kit/plans/planTypes";

export const DEFAULT_PERMISSION_MODE: PermissionMode | "" = "";

export function effectivePermissionMode(
  state: ConversationCollaboration | undefined,
  draft: PermissionMode | "",
): PermissionMode | "" {
  if (state) return state.permissionMode || DEFAULT_PERMISSION_MODE;
  return draft || DEFAULT_PERMISSION_MODE;
}

/** Chooses one of Misty's modes. Planning is also kept apart, because an agent can leave it by itself. */
export async function chooseMode(conversationId: string | undefined, mode: PermissionMode) {
  await setPermissionMode(conversationId, mode);
  await useCollaborationStore.getState().setMode(conversationId, mode === "plan" ? "plan" : "act");
}

export async function setPermissionMode(conversationId: string | undefined, mode: PermissionMode) {
  const store = useCollaborationStore;
  if (!conversationId || !store.getState().byConversation[conversationId]) {
    store.setState({ draftPermissionMode: mode });
    return;
  }
  const patch = (permissionMode: PermissionMode | "") =>
    store.setState((state) => {
      const current = state.byConversation[conversationId];
      return current
        ? {
            byConversation: {
              ...state.byConversation,
              [conversationId]: { ...current, permissionMode },
            },
          }
        : {};
    });
  const previous = store.getState().byConversation[conversationId]?.permissionMode ?? "";
  patch(mode);
  try {
    await collaborationAPI.setPermissionMode(conversationId, mode);
  } catch {
    patch(previous);
    store.setState({ error: "Misty couldn't change this chat's mode. Try again." });
  }
}

export function usePermissionMode(conversationId?: string) {
  const state = useCollaborationStore((s) =>
    conversationId ? s.byConversation[conversationId] : undefined,
  );
  const draft = useCollaborationStore((s) => s.draftPermissionMode);
  return effectivePermissionMode(state, draft);
}
