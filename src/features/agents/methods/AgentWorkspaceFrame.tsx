import { useEffect, useLayoutEffect, useRef, type ComponentType, type ReactNode } from "react";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type { AgentProfile } from "@/shared/schemas";
import { useSessionGoalRunner } from "@/features/agents/goals/session_goals";
import { ContextRail } from "@/features/agents/context-panel/ContextRail";
import { useRailShown } from "@/features/agents/context-panel/rail_layout_store";
import {
  ChatSessionCard,
  useAgentChatSidePanel,
} from "@/features/agents/context-panel/ChatSidePanels";
import { CHAT_MIN_WIDTH } from "@/features/agents/context-panel/context_panel_store";
import { isUnread, markConversationRead } from "./conversation_reads";
import { FramedPage, Separator, Surface } from "@misty/ui";
import { useAgentSideColumn } from "@/features/agents/conversations/view/AgentSideThread";
import { createPort } from "@/shared/lib/seams";

export const filesPage = createPort<ComponentType>("the Files page");

function FilesPageSlot() {
  const Page = filesPage.maybe();
  return Page ? <Page /> : null;
}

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

export type AgentWorkspacePage = "task" | "files";
type RecentConversation = {
  id: string;
  title?: string;
  folderId?: string;
  updatedAt: string;
  lastReadAt?: string;
};

export function AgentWorkspaceFrame({
  agent,
  accountId,
  page,
  conversations,
  conversationId,
  disabled,
  header,
  children,
  onNewTask,
  theirs,
}: {
  agent: AgentProfile;
  accountId: string;
  page: AgentWorkspacePage;
  conversations: RecentConversation[];
  conversationId: string;
  disabled: boolean;
  header?: ReactNode;
  children: ReactNode;
  onNewTask(): void;
  theirs?: ReactNode;
}) {
  const chatPageRef = useRef<HTMLDivElement>(null);
  const sidePanel = useAgentChatSidePanel({
    conversationId,
    agent,
    accountId,
    active: page === "task",
  });
  const activeId = page === "task" ? conversationId : undefined;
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
    if (page !== "task") return;
    const scroll = chatPageRef.current?.querySelector<HTMLElement>(".agent-conversation-scroll");
    if (scroll) scroll.scrollTop = scroll.scrollHeight;
  }, [page, conversationId]);
  useSessionGoalRunner(activeId ?? "");
  const railShown = useRailShown((state) => state.value);
  const sideThread = useAgentSideColumn(conversationId, agent);
  return (
    <div
      className="agent-studio @container/agent-studio flex h-full min-h-0 min-w-0 flex-1 flex-row"
      data-page={page}
    >
      <FramedPage
        autoSaveId="agent-chat"
        workMinWidth={CHAT_MIN_WIDTH}
        toolbar={page === "task" ? header : undefined}
        end={page === "task" && !theirs ? sideThread : null}
      >
        <div className="flex min-h-0 min-w-0 flex-1">
          <div className="relative isolate min-h-0 min-w-0 flex-1 overflow-hidden">
            <div
              ref={chatPageRef}
              className="flex h-full min-w-0"
              hidden={page !== "task" || Boolean(theirs)}
            >
              {children}
            </div>
            {page === "task" && theirs ? theirs : null}
            {page === "task" && !theirs ? (
              <ChatSessionCard conversationId={conversationId} agent={agent} />
            ) : null}
            {page === "task" && !theirs ? sidePanel : null}
            {page === "files" ? <FilesPageSlot /> : null}
          </div>
          {page === "task" && railShown ? (
            <>
              <Separator orientation="vertical" />
              <Surface tone="sidebar" className="flex min-h-0 flex-none">
                <ContextRail
                  conversationId={conversationId}
                  disabled={disabled}
                  onNewTask={onNewTask}
                />
              </Surface>
            </>
          ) : null}
        </div>
      </FramedPage>
    </div>
  );
}
