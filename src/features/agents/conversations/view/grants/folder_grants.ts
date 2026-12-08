// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { currentSpaceKey } from "@/features/agents/engines/engines_api";
import type { FolderGrant } from "@/features/agents/conversations/state/conversation_types";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";

export function patchFolderGrant(
  conversationId: string,
  messageId: string,
  grantId: string,
  patch: Partial<FolderGrant>,
) {
  useMistyStore.setState((state) => ({
    conversations: state.conversations.map((conversation) =>
      conversation.id !== conversationId
        ? conversation
        : {
            ...conversation,
            messages: conversation.messages.map((message) =>
              message.id !== messageId
                ? message
                : {
                    ...message,
                    folderGrants: message.folderGrants?.map((grant) =>
                      grant.id === grantId ? { ...grant, ...patch } : grant,
                    ),
                  },
            ),
          },
    ),
  }));
}

export const folderGrantScope = (path: string) =>
  invoke<string>("space_folder_grant_scope", { path });

export async function requestFolderGrant(path: string): Promise<string | null> {
  const space = currentSpaceKey();
  const folder = await invoke<string | null>("space_folder_grant", {
    account: agentAccountId(),
    space,
    path,
  });
  return folder;
}
