import { useContext, useId, useMemo, useRef, type ReactNode } from "react";
import { readAPISessionGeneration } from "@/api/client/session";
import { TaskParentContext } from "@/features/agents/conversations/view/open_helper";
import { ChatId, ChatMessages } from "@/features/agents/conversations/state/chat_messages";
import type { GlobalAiMessage } from "@misty/work/conversation/conversation_types";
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
  useHelperPane,
} from "@/features/agents/context-panel/ChatTools";
import { ChatSidePanel, ChatSidePanelHeader } from "@/features/agents/context-panel/ChatSidePanel";
import { DockedChatContext } from "./DockedChats";
import { ChatActivity } from "@/features/agents/context-panel/ChatActivity";
import { ChatDialogs } from "@/features/agents/context-panel/ChatDialogs";
import { TurnReviewOwner } from "@/features/agents/turns/turn_review_context";
import { FramedPage, Portal, type FramedPageColumn } from "@misty/ui";

const noMessages: readonly GlobalAiMessage[] = [];

export function AgentWorkspaceFrame({
  agent,
  messages = noMessages,
  conversationId,
  channelId,
  channelName,
  workingFolder,
  header,
  overview,
  activityContent,
  tools = true,
  reviewOwner,
  children,
}: {
  agent: AgentProfile;
  /** What the chat shows, so the panels beside it can read it. */
  messages?: readonly GlobalAiMessage[];
  conversationId: string;
  channelId?: string;
  channelName?: string;
  workingFolder?: string;
  header?: ReactNode;
  overview?: ReactNode;
  /** Optional custom Activity panel body (e.g. for Bots without Workspace/Git rows). */
  activityContent?: ReactNode;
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
  // Sharing its page with other chats, the page draws one bar and one side column for them all.
  // Only the chat that has the focus fills them, answers the tools' shortcuts and opens their
  // dialogs.
  const docked = useContext(DockedChatContext);
  const owns = tools && (!docked || docked.focused);
  const taskParent = useMemo(
    () => ({ scope, conversationId, transcript }),
    [scope, conversationId],
  );
  useChatToolShortcuts(frameRef, owns);
  useBrowserPaneSync(conversationId, owns);
  useHelperPane(conversationId, owns, scope);
  const sideShown = useSidePanel(sidePanelShown) && owns;
  const widened = useSidePanel(sidePanelWidened);
  const activity = useSidePanel((state) => state.activity) && owns;
  const column: FramedPageColumn | null = activity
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
      : null;
  return (
    <ChatMessages.Provider value={messages}>
      <ChatId.Provider value={conversationId}>
        <div
          ref={frameRef}
          className="agent-studio @container/agent-studio flex h-full min-h-0 min-w-0 flex-1 flex-row"
        >
          <FramedPage
            autoSaveId="agent-chat"
            workMinWidth={CHAT_MIN_WIDTH}
            toolbar={docked || (sideShown && !activity) ? undefined : header}
            header={!docked && sideShown && !activity ? header : undefined}
            end={docked ? null : column}
          >
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
              <div
                ref={transcript}
                className="relative isolate flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
              >
                <TurnReviewOwner.Provider
                  value={tools && reviewOwner ? { ...reviewOwner, conversationId } : undefined}
                >
                  <TaskParentContext.Provider value={taskParent}>
                    {children}
                  </TaskParentContext.Provider>
                </TurnReviewOwner.Provider>
              </div>
            </div>
          </FramedPage>
          {owns ? <ChatDialogs conversationId={conversationId} agent={agent} /> : null}
          {docked?.focused && docked.head && header ? (
            <Portal container={docked.head}>{header}</Portal>
          ) : null}
          {docked && column ? (
            <>
              {docked.bar && column.header ? (
                <Portal container={docked.bar}>{column.header}</Portal>
              ) : null}
              {docked.body ? <Portal container={docked.body}>{column.content}</Portal> : null}
            </>
          ) : null}
        </div>
      </ChatId.Provider>
    </ChatMessages.Provider>
  );
}
