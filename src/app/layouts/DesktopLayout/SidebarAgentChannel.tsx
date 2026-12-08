import { useEffect, type ReactNode } from "react";
import { foldAgentThreads, openAgentThreads, useOpenAgentThreads } from "./open_agent_threads";
import { AgentAvatar, SidebarAgentThreads, useAgentChannelThreads } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import type { SpaceConversation } from "@/features/spaces";
import { NavRow, NavRowLabel, StateMark } from "@misty/ui";
import { faceSlotClass } from "./styles";

export type SidebarAgentPlace = {
  conversation: string | null;
  thread: string | null;
};

export function SidebarAgentChannel({
  spaceId,
  conversation,
  agent,
  here,
  menu,
  onOpen,
  onOpenClosed,
}: {
  spaceId: string;
  conversation: SpaceConversation;
  agent?: AgentProfile;
  here: SidebarAgentPlace;
  menu(row: ReactNode): ReactNode;
  onOpen(threadId?: string): void;
  onOpenClosed(): void;
}) {
  const threads = useAgentChannelThreads(spaceId, conversation);
  const open = useOpenAgentThreads((state) => state.value);
  const isHere = here.conversation === conversation.id;
  const readable = Boolean(threads.place);
  useEffect(() => {
    if (isHere && readable) openAgentThreads(conversation.id);
  }, [isHere, readable, conversation.id]);
  if (!readable)
    return (
      <div className="flex flex-col">
        {menu(
          <NavRow face current={isHere} onClick={onOpenClosed}>
            <span className={faceSlotClass} />
            <NavRowLabel className="min-w-0 flex-1">{conversation.title}</NavRowLabel>
          </NavRow>,
        )}
      </div>
    );
  const mainId = threads.threads.find((thread) => thread.main)?.id;
  const onThread = isHere && Boolean(here.thread && here.thread !== mainId);
  const expanded = open.includes(conversation.id);
  const hasThreads = threads.threads.some((thread) => !thread.main);
  const canManage = Boolean(conversation.permissions?.includes("channels.manage"));
  const marked =
    expanded && hasThreads ? threads.threads.filter((thread) => thread.main) : threads.threads;
  const working = marked.some((thread) => Boolean(thread.lease_user_id));
  const unread = marked.some((thread) => thread.last_seq > thread.read_seq);
  return (
    <div className="flex flex-col">
      {menu(
        <NavRow
          face
          current={isHere && !onThread}
          aria-expanded={hasThreads ? expanded : undefined}
          aria-busy={threads.working || undefined}
          onClick={() => {
            if (expanded && !onThread && isHere) return foldAgentThreads(conversation.id);
            openAgentThreads(conversation.id);
            onOpen();
          }}
        >
          <span className={faceSlotClass}>{agent ? <AgentAvatar agent={agent} face /> : null}</span>
          <NavRowLabel
            bright={isHere || threads.working || threads.unread}
            className="min-w-0"
          >
            {conversation.title}
          </NavRowLabel>
          <span className="flex-1" />
          {working ? (
            <StateMark kind="working" label="Working" />
          ) : unread ? (
            <StateMark kind="results" />
          ) : null}
        </NavRow>,
      )}
      {expanded ? (
        <SidebarAgentThreads
          state={threads}
          openThread={isHere ? here.thread : null}
          canManage={canManage}
          onOpenThread={(threadId) => onOpen(threadId)}
        />
      ) : null}
    </div>
  );
}
