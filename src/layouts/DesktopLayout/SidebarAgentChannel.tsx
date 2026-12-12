import { Plus } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  AgentAvatar,
  createThread,
  NewThreadDialog,
  SidebarAgentThreads,
  standInAgent,
  useAgentChannelThreads,
  type NewThreadChoice,
} from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { channelAudience, type SpaceConversation } from "@/features/spaces";
import { ClosedMark, IconButton, NavRow, NavRowLabel, RowTools, StateMark } from "@misty/ui";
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
  const [creating, setCreating] = useState(false);
  const isHere = here.conversation === conversation.id;
  const single = channelAudience(conversation) === "single";
  const readable = Boolean(threads.place);
  const unavailable = Boolean(conversation.agent_unavailable || !conversation.agent_id);
  if (!readable)
    return (
      <div className="flex flex-col">
        {menu(
          <NavRow face current={isHere} className="gap-2.5" onClick={onOpenClosed}>
            <span className={faceSlotClass} />
            <NavRowLabel className="min-w-0">{conversation.title}</NavRowLabel>
            {single ? <ClosedMark label="Only you" /> : null}
            <span className="flex-1" />
          </NavRow>,
        )}
      </div>
    );
  const face = agent ?? (unavailable ? standInAgent(spaceId, conversation) : undefined);
  const working = threads.threads.some((thread) => Boolean(thread.lease_user_id));
  const unread = threads.threads.some((thread) => thread.last_seq > thread.read_seq);
  const place = threads.place;
  const create = async (choice: NewThreadChoice) => {
    if (!place) return;
    const made = await createThread(place, choice);
    onOpen(made.id);
  };
  return (
    <div className="flex flex-col">
      <div className="group/row relative flex flex-col">
        {menu(
          <NavRow
            face
            current={isHere}
            className="gap-2.5"
            aria-busy={threads.working || undefined}
            onClick={() => onOpen()}
          >
            <span className={faceSlotClass}>{face ? <AgentAvatar agent={face} face /> : null}</span>
            <NavRowLabel bright={isHere || threads.working || threads.unread} className="min-w-0">
              {conversation.title}
            </NavRowLabel>
            {single ? <ClosedMark label="Only you" /> : null}
            <span className="flex-1" />
            {working ? (
              <StateMark kind="working" label="Working" />
            ) : unread ? (
              <StateMark kind="results" />
            ) : null}
          </NavRow>,
        )}
        {unavailable ? null : (
          <RowTools reveal="cover" ground="chrome">
            <IconButton label="New thread" onClick={() => setCreating(true)}>
              <Plus />
            </IconButton>
          </RowTools>
        )}
      </div>
      <SidebarAgentThreads
        state={threads}
        openThread={here.conversation === conversation.id ? here.thread : null}
        canManage={Boolean(conversation.permissions?.includes("channels.manage"))}
        onOpenThread={onOpen}
      />
      {creating ? <NewThreadDialog onCreate={create} onClose={() => setCreating(false)} /> : null}
    </div>
  );
}
