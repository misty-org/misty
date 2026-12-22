import { useEffect, useId, useMemo, useRef, type ReactNode } from "react";
import { readAPISessionGeneration } from "@/api/client/session";
import { TaskParentContext } from "@/features/agents/conversations/view/side_thread";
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
  sidePanelWidened,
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
import { TurnReviewOwner } from "@/features/agents/turns/turn_review";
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
  workingFolder,
  header,
  overview,
  activityContent,
  channelColumn,
  tools = true,
  reviewOwner,
  children,
}: {
  agent: AgentProfile;
  conversations: RecentConversation[];
  conversationId: string;
  channelId?: string;
  channelName?: string;
  workingFolder?: string;
  header?: ReactNode;
  overview?: ReactNode;
  /** Optional custom Activity panel body (e.g. for Bots without Workspace/Git rows). */
  activityContent?: ReactNode;
  channelColumn?: FramedPageColumn | null;
  tools?: boolean;
  reviewOwner?: { account: string; spaceId: string; personal: boolean };
  children: ReactNode;
}) {
  const frameRef = useRef<HTMLDivElement>(null);
  const transcript = useRef<HTMLDivElement>(null);
  const frameId = useId();
  const scope = JSON.stringify([
    frameId,
    readAPISessionGeneration(),
    reviewOwner?.account,
    reviewOwner?.spaceId,
    channelId,
    agent.id,
    conversationId,
  ]);
  const taskParent = useMemo(
    () => ({ scope, conversationId, transcript }),
    [scope, conversationId],
  );
  useChatToolShortcuts(frameRef, tools, conversationId);
  useBrowserPaneSync(conversationId, tools);
  useSideThreadPanes(conversationId, tools, scope);
  const sideShown = useSidePanel(sidePanelShown) && tools;
  const widened = useSidePanel(sidePanelWidened);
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
                content: activityContent ?? (
                  <ChatActivity
                    overview={overview}
                    channelName={channelName}
                    channelId={channelId}
                    workingFolder={workingFolder}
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
                  content: (
                    <TaskParentContext.Provider value={taskParent}>
                      <ChatSidePanel conversationId={conversationId} agent={agent} />
                    </TaskParentContext.Provider>
                  ),
                }
              : (channelColumn ?? null)
        }
      >
        <div className="flex min-h-0 min-w-0 flex-1">
          <div ref={transcript} className="relative isolate min-h-0 min-w-0 flex-1 overflow-hidden">
            <TurnReviewOwner.Provider
              value={tools && reviewOwner ? { ...reviewOwner, conversationId } : undefined}
            >
              <TaskParentContext.Provider value={taskParent}>{children}</TaskParentContext.Provider>
            </TurnReviewOwner.Provider>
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
