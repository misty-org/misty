import { Plus, Settings2 } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  AgentAvatar,
  createThread,
  engineDisplayName,
  useAgentAccountId,
  usePersonalAgentsStore,
  NewThreadDialog,
  SidebarAgentThreads,
  standInAgent,
  useAgentChannelThreads,
  type NewThreadChoice,
} from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { useSpacesStore, channelAudience, type SpaceConversation } from "@/features/spaces";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import {
  WorkbenchBotGroup,
  WorkbenchBotRow,
  ClosedMark,
  IconButton,
  NavRow,
  NavRowLabel,
  StateMark,
} from "@misty/ui";
import { faceSlotClass } from "./styles";

export type SidebarAgentPlace = {
  conversation: string | null;
  thread: string | null;
};

export function SidebarAgentChannel({
  spaceId,
  workbench = false,
  conversation,
  agent,
  here,
  menu,
  onOpen,
  onOpenClosed,
}: {
  spaceId: string;
  workbench?: boolean;
  conversation: SpaceConversation;
  agent?: AgentProfile;
  here: SidebarAgentPlace;
  menu(row: ReactNode, threadAction: ReactNode): ReactNode;
  onOpen(threadId?: string, event?: React.MouseEvent): void;
  onOpenClosed(event: React.MouseEvent): void;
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
          workbench ? (
            <NavRow face current={isHere} onClick={onOpenClosed}>
              <WorkbenchBotRow
                avatar={null}
                name={conversation.title}
                nameMark={single ? <ClosedMark label="Only you" /> : undefined}
              />
            </NavRow>
          ) : (
            <NavRow face current={isHere} className="gap-2.5" onClick={onOpenClosed}>
              <span className={faceSlotClass} />
              <NavRowLabel className="min-w-0">{conversation.title}</NavRowLabel>
              {single ? <ClosedMark label="Only you" /> : null}
              <span className="flex-1" />
            </NavRow>
          ),
          null,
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
  if (workbench) {
    return (
      <WorkbenchChannel
        key={conversation.id}
        spaceId={spaceId}
        conversation={conversation}
        agent={agent}
        here={here}
        menu={menu}
        onOpen={onOpen}
        threads={threads}
        face={face}
        unavailable={unavailable}
        single={single}
        create={create}
      />
    );
  }
  return (
    <div className="flex flex-col">
      {menu(
        <NavRow
          face
          current={isHere}
          className="gap-2.5"
          aria-busy={threads.working || undefined}
          onClick={(event) => onOpen(undefined, event)}
        >
          <span className={faceSlotClass}>{face ? <AgentAvatar agent={face} glyph /> : null}</span>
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
        unavailable ? null : (
          <IconButton label="New thread" onClick={() => setCreating(true)}>
            <Plus />
          </IconButton>
        ),
      )}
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

function WorkbenchChannel({
  spaceId,
  conversation,
  agent,
  here,
  menu,
  onOpen,
  threads,
  face,
  unavailable,
  single,
  create,
}: Omit<Parameters<typeof SidebarAgentChannel>[0], "onOpenClosed" | "workbench"> & {
  threads: ReturnType<typeof useAgentChannelThreads>;
  face?: AgentProfile;
  unavailable: boolean;
  single: boolean;
  create(choice: NewThreadChoice): Promise<void>;
}) {
  const [creating, setCreating] = useState(false);
  const [folded, setFolded] = useState(false);
  const account = useAgentAccountId();
  const owner = usePersonalAgentsStore((s) => s.accountId);
  const referenceOnly = useSpacesStore((s) => s.referenceOnly);
  const matched =
    !unavailable &&
    !referenceOnly &&
    !!account &&
    account === owner &&
    agent &&
    agent.id === conversation.agent_id &&
    agent.space_id === spaceId &&
    (!agent.owner_user_id || agent.owner_user_id === account)
      ? agent
      : null;
  const canCreate =
    !unavailable && !referenceOnly && conversation.permissions?.includes("messages.write") === true;
  const active = here.conversation === conversation.id;
  const hasThreads = threads.threads.some((thread) => !thread.main);
  const latest = threads.threads.reduce<(typeof threads.threads)[number] | undefined>(
    (before, row) => (!before || row.updated_at > before.updated_at ? row : before),
    undefined,
  );
  const title = latest && threads.titles[latest.id]?.trim();
  const engine = face?.engine ? engineDisplayName(face.engine) : undefined;
  const line = unavailable
    ? "Agent unavailable"
    : threads.working
      ? "Working"
      : latest?.queued
        ? "Queued"
        : title || engine || conversation.project_name;
  return (
    <div className="flex min-w-0 flex-col">
      <WorkbenchBotGroup
        name={conversation.title}
        current={active}
        expanded={!folded}
        onToggle={hasThreads ? () => setFolded((value) => !value) : undefined}
      >
        {menu(
          <NavRow
            face
            current={active}
            aria-busy={threads.working || undefined}
            aria-expanded={hasThreads ? !folded : undefined}
            onKeyDown={(event) => {
              if (!hasThreads || event.ctrlKey || event.metaKey || event.altKey) return;
              if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
                event.preventDefault();
                event.stopPropagation();
                setFolded(event.key === "ArrowLeft");
              }
            }}
            onClick={(event) => onOpen(undefined, event)}
          >
            <WorkbenchBotRow
              name={conversation.title}
              avatar={<AgentAvatar agent={face} size="sm" />}
              nameMark={single ? <ClosedMark label="Only you" /> : undefined}
              line={line}
              updatedAt={latest ? Date.parse(latest.updated_at) : undefined}
              unread={threads.unread || !!conversation.unread_count}
              working={threads.working}
              unavailable={unavailable}
            />
          </NavRow>,
          <>
            {matched && (
              <IconButton label="Agent settings" onClick={() => requestAgentSettings(matched.id)}>
                <Settings2 />
              </IconButton>
            )}
            {canCreate && (
              <IconButton
                label="New thread"
                onClick={() => {
                  setFolded(false);
                  setCreating(true);
                }}
              >
                <Plus />
              </IconButton>
            )}
          </>,
        )}
      </WorkbenchBotGroup>
      {!folded && (
        <SidebarAgentThreads
          state={threads}
          openThread={active ? here.thread : null}
          canManage={
            !referenceOnly && Boolean(conversation.permissions?.includes("channels.manage"))
          }
          onOpenThread={onOpen}
        />
      )}
      {creating && canCreate ? (
        <NewThreadDialog onCreate={create} onClose={() => setCreating(false)} />
      ) : null}
    </div>
  );
}
