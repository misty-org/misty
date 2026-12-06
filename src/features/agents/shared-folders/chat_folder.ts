import { useCallback, useEffect } from "react";
import { create } from "zustand";
import { useUserStore } from "@/features/account/core";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";

export type ChatFolderKind = "branch" | "scratch" | "none";

export interface ChatFolder {
  path: string;
  kind: ChatFolderKind;
}

export const isDraftChat = (conversationId: string | null | undefined) =>
  !conversationId || conversationId === "draft";

interface ChatFoldersState {
  byConversation: Record<string, ChatFolder>;
  failed: Record<string, boolean>;
  load(conversationId: string): Promise<ChatFolder>;
}

const reading = new Map<string, Promise<ChatFolder>>();

export const useChatFolders = create<ChatFoldersState>((set, get) => ({
  byConversation: {},
  failed: {},
  load(conversationId) {
    const asked = reading.get(conversationId);
    if (asked) return asked;
    const read = invoke<ChatFolder>("chat_folder", {
      account: agentAccountId(),
      conversation: conversationId,
    })
      .then((folder) => {
        set({
          byConversation: { ...get().byConversation, [conversationId]: folder },
          failed: { ...get().failed, [conversationId]: false },
        });
        return folder;
      })
      .catch((reason: unknown) => {
        set({ failed: { ...get().failed, [conversationId]: true } });
        throw reason;
      })
      .finally(() => reading.delete(conversationId));
    reading.set(conversationId, read);
    return read;
  },
}));

let shownAccount = agentAccountId();
useUserStore.subscribe(() => {
  if (agentAccountId() === shownAccount) return;
  shownAccount = agentAccountId();
  useChatFolders.setState({ byConversation: {}, failed: {} });
});

export function useChatFolder(conversationId: string | null | undefined): {
  folder: string;
  kind: ChatFolderKind;
  loaded: boolean;
  failed: boolean;
  retry(): void;
} {
  const draft = isDraftChat(conversationId);
  const id = draft ? "" : conversationId!;
  const saved = useChatFolders((state) => (id ? state.byConversation[id] : undefined));
  const failed = useChatFolders((state) => (id ? state.failed[id] === true : false));
  const retry = useCallback(() => {
    if (id)
      void useChatFolders
        .getState()
        .load(id)
        .catch(() => undefined);
  }, [id]);
  useEffect(() => {
    if (id && !useChatFolders.getState().byConversation[id]) retry();
  }, [id, retry]);
  if (draft) return { folder: "", kind: "none", loaded: true, failed: false, retry };
  if (!saved) return { folder: "", kind: "none", loaded: false, failed, retry };
  return { folder: saved.path, kind: saved.kind, loaded: true, failed: false, retry };
}
