import { useMemo } from "react";
import { listTurns } from "@misty/work/conversation/conversations_api";
import { turnsConversation } from "@misty/work/conversation/turns_conversation";
import { apiRequest } from "@/api/client/request";
import type { OlderMessages } from "@/features/agents/transcript";
import { savedConversations } from "@/features/sessions";
import type { SavedIn } from "@/desktop/shell/DesktopLayout/build-page/workspaces/use_saved_session";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";

/** Reads a page of a chat's earlier turns for its outline, without putting them in the chat. */
export function useOlderMessages({
  account,
  conversationId,
  savedIn,
  hasOlder,
  loadOlder,
}: {
  account: string;
  conversationId: string;
  savedIn: SavedIn;
  hasOlder: boolean;
  loadOlder(): Promise<void>;
}): OlderMessages {
  return useMemo(
    () => ({
      hasOlder,
      load: loadOlder,
      async read(before) {
        const from =
          before ??
          useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.runs[0]?.run.id;
        if (!from || savedIn === "nowhere") return { messages: [], hasOlder: false };
        const page =
          savedIn === "server"
            ? await listTurns(apiRequest, conversationId, from).then(({ turns, hasMore }) => ({
                turns,
                hasOlder: hasMore,
              }))
            : await savedConversations.page(account, conversationId, from);
        // The outline shows no names, only what was asked and answered.
        const { conversation } = turnsConversation({
          conversationId,
          title: "",
          viewer: { id: account, name: "" },
          agent: { id: "", name: "", engine: "" },
          turns: page.turns,
        });
        return {
          messages: conversation?.messages ?? [],
          before: page.turns[0]?.run.id,
          hasOlder: page.hasOlder,
        };
      },
    }),
    [account, conversationId, hasOlder, loadOlder, savedIn],
  );
}
