import { useSearchSources } from "@misty/work/search/searchSources";
import { MessageSquare } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { showBuddyChat } from "@/features/buddy";
import { excerpt, markParts } from "@/features/search";
import { parseBotWorkspaceId, useBotsStore, useSessionRegistry } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { botsPath, useBotChats } from "@/desktop/shell/DesktopLayout/bots/botChats";
import {
  buildThreadPath,
  getBuildThread,
  restoreBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { workspaceThreadPath } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceThread";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { useBuddyPanel } from "@/desktop/shell/DesktopLayout/page-agents/buddyPanelStore";
import { openPageAgentChat } from "@/desktop/shell/DesktopLayout/page-agents/pageAgentsStore";
import {
  agentsPageOf,
  isBuddyWorkspace,
} from "@/desktop/shell/DesktopLayout/page-agents/pageWorkspace";
import { icon } from "./SearchIcons";
import type { SearchHit } from "./searchTypes";

/** One turn of a chat saved on this computer. */
interface FoundTurn {
  conversationId: string;
  workspaceId: string;
  engineId: string;
  title: string;
  folder: string;
  turnId: string;
  startedAt: number;
  role: string;
  snippet: string;
}

const MOST = 80;

/** Opens the chat a turn is in, where that chat lives: with its Bot, with Buddy, beside a page or in Build. */
function openFoundChat(
  turn: FoundTurn,
  account: string,
  buildScope: string,
  openRoute: (route: string) => void,
) {
  const id = turn.conversationId;
  const session = useSessionRegistry.getState().sessionsById[id];
  const workspaceId = turn.workspaceId || session?.workspaceId || "";

  const botChat = useBotChats.getState().chats.find((chat) => chat.id === id);
  if (botChat) {
    openRoute(
      botsPath({ bot: botChat.bot_id, ...(botChat.group_id ? { chat: botChat.id } : {}) }),
    );
    return;
  }
  const { botsById } = useBotsStore.getState();
  const botId =
    parseBotWorkspaceId(workspaceId) ??
    parseBotWorkspaceId(id) ??
    [workspaceId, id].find((candidate) => botsById[candidate]);
  if (botId) {
    openRoute(botsPath({ bot: botId }));
    return;
  }

  if (isBuddyWorkspace(workspaceId) || isBuddyWorkspace(id)) {
    showBuddyChat({ account, id, engine: session?.provider || turn.engineId });
    useBuddyPanel.getState().setOpen(true);
    return;
  }
  const page = agentsPageOf(workspaceId) ?? agentsPageOf(id);
  if (page) {
    openPageAgentChat(page, account, id);
    openRoute(globalPagePath(page));
    return;
  }

  const thread = getBuildThread(buildScope, id);
  if (thread?.archived) restoreBuildThread(buildScope, id);
  // A chat that isn't in the list yet becomes a thread of its folder.
  const route =
    !thread && workspaceId && workspaceId !== id
      ? workspaceThreadPath(buildScope, workspaceId, {
          id,
          title: turn.title || session?.agentName,
          engine: turn.engineId || session?.provider,
        })
      : undefined;
  openRoute(route ?? buildThreadPath(id));
}

/** The person's agent chats on this computer in which the words were said, each once at its newest match. */
export function useChatTextHits({
  account,
  buildScope,
  words,
  openRoute,
}: {
  account: string;
  buildScope: string;
  words: string;
  openRoute(route: string): void;
}) {
  const go = useRef(openRoute);
  useLayoutEffect(() => {
    go.current = openRoute;
  }, [openRoute]);
  const key = !account || words.length < 2 ? "" : `${account}\n${buildScope}\n${words}`;
  return useSearchSources<SearchHit>(key, () => [
    async () => {
      const turns = await invoke<FoundTurn[]>("conversation_turns_search", {
        account,
        query: words,
        limit: MOST,
      });
      const newest = new Map<string, FoundTurn>();
      for (const turn of turns) {
        if (!newest.has(turn.conversationId)) newest.set(turn.conversationId, turn);
      }
      return [...newest.values()].map((turn, index): SearchHit => {
        const thread = getBuildThread(buildScope, turn.conversationId);
        const folder = turn.folder.split(/[\\/]/).filter(Boolean).pop() ?? "";
        return {
          id: chatTextHitId(turn.conversationId),
          kind: "workspaces",
          group: "In chats",
          title: thread?.title || turn.title || "Untitled chat",
          detail: [folder, thread?.archived ? "Archived" : ""].filter(Boolean).join(", "),
          excerpt: excerpt(turn.snippet, words),
          icon: icon(MessageSquare),
          updatedAt: turn.startedAt ? new Date(turn.startedAt).toISOString() : undefined,
          match: Math.max(1, 5 - index * 0.1),
          preview: {
            quote: markParts(turn.snippet, words),
            facts: [
              { label: "Project", value: folder },
              { label: "Agent", value: turn.engineId },
              {
                label: "Said",
                value: turn.startedAt ? new Date(turn.startedAt).toLocaleString() : "",
              },
            ],
          },
          open: () => openFoundChat(turn, account, buildScope, go.current),
        };
      });
    },
  ]);
}

export const chatTextHitId = (conversationId: string) => `chat-text:${conversationId}`;
