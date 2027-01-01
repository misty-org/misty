import { useId, useMemo, useRef, type ReactNode } from "react";
import { readAPISessionGeneration } from "@api/client/session";
import { TaskParentContext } from "@features/agents/conversations/view/openHelper";
import { ChatId, ChatMessages } from "@features/agents/conversations/state/chatMessages";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import type { AgentProfile } from "@shared/schemas";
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
} from "@features/agents/context-panel/sidePanelStore";
import {
  useBrowserPaneSync,
  useChatToolShortcuts,
  useHelperPane,
} from "@features/agents/context-panel/ChatTools";
import { ChatSidePanel, ChatSidePanelHeader } from "@features/agents/context-panel/ChatSidePanel";
import { ChatActivity, ChatActivityHeader } from "@features/agents/context-panel/ChatActivity";
import { OverviewReadsProvider } from "@features/agents/context-panel/OverviewReads";
import { ChatDialogs } from "@features/agents/context-panel/ChatDialogs";
import { ChatPicture } from "@features/agents/agent-browser/AgentBrowserPip";
import { TurnReviewOwner } from "@features/agents/turns/turnReviewContext";
import { FramedPage, type FramedPageColumn } from "@misty-ui/desktop";

const noMessages: readonly GlobalAiMessage[] = [];

export function AgentWorkspaceFrame({
  agent,
  messages = noMessages,
  conversationId,
  channelId,
  channelName,
  workingFolder,
  header,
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
  const taskParent = useMemo(
    () => ({ scope, conversationId, transcript }),
    [scope, conversationId],
  );
  useChatToolShortcuts(frameRef, tools);
  useBrowserPaneSync(conversationId, tools);
  useHelperPane(conversationId, tools, scope);
  const sideShown = useSidePanel(sidePanelShown) && tools;
  const widened = useSidePanel(sidePanelWidened);
  const activity = useSidePanel((state) => state.activity) && tools;
  const column: FramedPageColumn | null = activity
    ? {
        id: "activity",
        label: "Resize the activity",
        width: ACTIVITY_WIDTH,
        minWidth: ACTIVITY_MIN_WIDTH,
        maxWidth: ACTIVITY_MAX_WIDTH,
        narrow: "cover",
        header: (
          <ChatActivityHeader conversationId={conversationId} live={Boolean(activityContent)} />
        ),
        headerLine: false,
        onClose: () => useSidePanel.getState().closeActivity(),
        content: activityContent ?? (
          <ChatActivity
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
  const reviewOwnerValue = useMemo(
    () => (tools && reviewOwner ? { ...reviewOwner, conversationId } : undefined),
    [conversationId, reviewOwner, tools],
  );
  return (
    <ChatMessages.Provider value={messages}>
      <ChatId.Provider value={conversationId}>
        <div
          ref={frameRef}
          className="agent-studio @container/agent-studio flex h-full min-h-0 min-w-0 flex-1 flex-row"
        >
          <OverviewReadsProvider>
            <FramedPage
              autoSaveId="agent-chat"
              workMinWidth={CHAT_MIN_WIDTH}
              header={header}
              headerLine={false}
              end={column}
            >
              <div className="flex min-h-0 min-w-0 flex-1 flex-col">
                <div
                  ref={transcript}
                  className="relative isolate flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
                >
                  <TurnReviewOwner.Provider value={reviewOwnerValue}>
                    <TaskParentContext.Provider value={taskParent}>
                      {children}
                    </TaskParentContext.Provider>
                  </TurnReviewOwner.Provider>
                  <ChatPicture conversationId={conversationId} frame={transcript} />
                </div>
              </div>
            </FramedPage>
          </OverviewReadsProvider>
          {tools ? <ChatDialogs conversationId={conversationId} agent={agent} /> : null}
        </div>
      </ChatId.Provider>
    </ChatMessages.Provider>
  );
}
