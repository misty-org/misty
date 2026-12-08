import { invoke } from "@tauri-apps/api/core";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { globalMistyError } from "./global_misty_actions";
import type { MistyState } from "./misty_state";
import type { MistyGet, MistySet } from "./misty_store_updates";
import { updateMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import { localChats } from "./local_chats";

export function createDeleteConversation(
  set: MistySet,
  get: MistyGet,
): MistyState["deleteConversation"] {
  return async (conversationId) => {
    const requestAccount = get().accountId;
    if (!get().conversations.some((item) => item.id === conversationId)) return;
    try {
      await localChats.deleteConversation(requestAccount, conversationId);
      if (hasTauriInternals())
        void invoke("agents_forget_workspace", { conversationId }).catch(() => undefined);
      if (get().accountId !== requestAccount) return;
      updateMistyDraftAttachments(requestAccount, conversationId, (attachments) => {
        attachments.forEach((attachment) => {
          if (attachment.previewUrl.startsWith("blob:")) URL.revokeObjectURL(attachment.previewUrl);
        });
        return [];
      });
      const active = get().activeConversationId === conversationId;
      set({
        conversations: get().conversations.filter((item) => item.id !== conversationId),
        ...(active ? { activeConversationId: "", query: "", context: [] } : {}),
        error: null,
      });
    } catch (error) {
      if (get().accountId !== requestAccount) return;
      set({ error: globalMistyError(error) });
      throw error;
    }
  };
}
