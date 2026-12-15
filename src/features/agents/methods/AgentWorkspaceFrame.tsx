import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type { AgentProfile } from "@/shared/schemas";
import {
  ACTIVITY_MAX_WIDTH,
  ACTIVITY_MIN_WIDTH,
  ACTIVITY_WIDTH,
  CHAT_MIN_WIDTH,
  SIDE_PANEL_MAX_WIDTH,
  SIDE_PANEL_MIN_WIDTH,
  SIDE_PANEL_WIDTH,
  sidePanelShown,
  useSidePanel,
} from "@/features/agents/context-panel/side_panel_store";
import {
  useBrowserPaneSync,
  useChatToolShortcuts,
  useSideThreadPanes,
} from "@/features/agents/context-panel/ChatTools";
import { ChatSidePanel, ChatSidePanelHeader } from "@/features/agents/context-panel/ChatSidePanel";
import { ChatActivity } from "@/features/agents/context-panel/ChatActivity";
import { ChatDialogs } from "@/features/agents/context-panel/ChatDialogs";
import { isUnread, markConversationRead } from "./conversation_reads";
import { FramedPage, type FramedPageColumn } from "@misty/ui";

const isReplyInProgress = (state?: string) => state === "pending" || state === "streaming";

function latestReply(
  conversations: { id: string; messages: GlobalAiMessage[] }[],
  conversationId: string | undefined,
): string {
  if (!conversationId) return "";
  const chat = conversations.find((item) => item.id === conversationId);
  const messages = chat?.messages ?? [];
  for (let index = messages.length - 1; index >= 0; index -= 1) {
    const message = messages[index];
    if (message.role !== "assistant" || !message.invocationId) continue;
    return isReplyInProgress(message.state) ? "" : message.createdAt;
  }
  return "";
}

type RecentConversation = {
  id: string;
  title?: string;
  folderId?: string;
  updatedAt: string;
  lastReadAt?: string;
};

export function AgentWorkspaceFrame({
  agent,
  conversations,
  conversationId,
  channelId,
  channelName,
  header,
  channelColumn,
  tools = true,
  children,
}: {
  agent: AgentProfile;
  conversations: RecentConversation[];
  conversationId: string;
  channelId?: string;
  channelName?: string;
  header?: ReactNode;
  channelColumn?: FramedPageColumn | null;
  tools?: boolean;
  children: ReactNode;
}) {
  const chatPageRef = useRef<HTMLDivElement>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  useChatToolShortcuts(frameRef, tools);
  useBrowserPaneSync(conversationId, tools);
  useSideThreadPanes(conversationId, tools);
  const sideShown = useSidePanel(sidePanelShown) && tools;
  const widened = useSidePanel((state) => state.widened);
  const activity = useSidePanel((state) => state.activity) && tools;
  const activeId = conversationId;
  const latestAt = useMistyStore((state) => latestReply(state.conversations, activeId));
  const lastReadAt = conversations.find((item) => item.id === activeId)?.lastReadAt;
  const readable = Boolean(latestAt && isUnread(latestAt, lastReadAt));
  useEffect(() => {
    if (!activeId || !readable) return;
    const read = () => {
      if (document.visibilityState === "visible") markConversationRead(activeId);
    };
    read();
    document.addEventListener("visibilitychange", read);
    return () => document.removeEventListener("visibilitychange", read);
  }, [activeId, readable]);
  useLayoutEffect(() => {
    const scroll = chatPageRef.current?.querySelector<HTMLElement>(".agent-conversation-scroll");
    if (scroll) scroll.scrollTop = scroll.scrollHeight;
  }, [conversationId]);
  return (
    <div
      ref={frameRef}
      className="agent-studio @container/agent-studio flex h-full min-h-0 min-w-0 flex-1 flex-row"
    >
      <FramedPage
        autoSaveId="agent-chat"
        workMinWidth={CHAT_MIN_WIDTH}
        toolbar={sideShown && !activity ? undefined : header}
        header={sideShown && !activity ? header : undefined}
        end={
          activity
            ? {
                id: "activity",
                label: "Resize the activity",
                width: ACTIVITY_WIDTH,
                minWidth: ACTIVITY_MIN_WIDTH,
                maxWidth: ACTIVITY_MAX_WIDTH,
                narrow: "cover",
                onClose: () => useSidePanel.getState().closeActivity(),
                content: (
                  <ChatActivity
                    channelName={channelName}
                    channelId={channelId}
                    key={`${agent.id}:${conversationId}`}
                    conversationId={conversationId}
                    agent={agent}
                  />
                ),
              }
            : sideShown
              ? {
                  id: "side-panel",
                  label: "Resize the side panel",
                  width: SIDE_PANEL_WIDTH,
                  minWidth: SIDE_PANEL_MIN_WIDTH,
                  maxWidth: SIDE_PANEL_MAX_WIDTH,
                  narrow: "cover",
                  expanded: widened,
                  header: <ChatSidePanelHeader conversationId={conversationId} />,
                  content: <ChatSidePanel conversationId={conversationId} agent={agent} />,
                }
              : (channelColumn ?? null)
        }
      >
        <div className="flex min-h-0 min-w-0 flex-1">
          <div className="relative isolate min-h-0 min-w-0 flex-1 overflow-hidden">
            <div ref={chatPageRef} className="flex h-full min-w-0">
              {children}
            </div>
          </div>
        </div>
      </FramedPage>
      {tools ? (
        <ChatDialogs
          agent={agent}
          channelId={channelId ?? conversationId}
          channelName={channelName}
        />
      ) : null}
    </div>
  );
}
