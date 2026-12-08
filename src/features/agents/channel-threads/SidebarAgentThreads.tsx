import { useEffect, useMemo, useState } from "react";
import { Pencil, Trash2, Users } from "lucide-react";
import {
  ClosedMark,
  DisclosureButton,
  MenuItem,
  NavBranch,
  NavRow,
  NavRowLabel,
  RenameItemDialog,
  RowActions,
  RowTools,
  StateMark,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import type { SpaceConversation } from "@/features/spaces";
import { deleteThread, renameThread, threadTitleOf } from "./thread_actions";
import { loadChannel, threadPlaceOf, useThreadStore, type ChannelPlace } from "./thread_store";
import type { AgentThreadRow } from "./thread_types";
import { ThreadMembersDialog } from "./ThreadMembersDialog";

const firstThreads = 5;

export type ChannelThreadsState = {
  place: ChannelPlace | null;
  threads: AgentThreadRow[];
  titles: Record<string, string>;
  working: boolean;
  unread: boolean;
};

const threadUnread = (thread: AgentThreadRow) => thread.last_seq > thread.read_seq;

export function useAgentChannelThreads(
  spaceId: string,
  conversation: SpaceConversation,
): ChannelThreadsState {
  const agentId = conversation.readable ? (conversation.agent_id ?? "") : "";
  const projectId = conversation.project_id ?? "";
  const place = useMemo<ChannelPlace | null>(
    () =>
      agentId && projectId ? { spaceId, channelId: conversation.id, projectId, agentId } : null,
    [spaceId, conversation.id, projectId, agentId],
  );
  useEffect(() => {
    if (place) void loadChannel(place);
  }, [place]);
  const entry = useThreadStore((state) => state.channels[conversation.id]);
  return useMemo(() => {
    const threads = entry?.threads ?? [];
    return {
      place,
      threads,
      titles: entry?.titles ?? {},
      working: threads.some((thread) => Boolean(thread.lease_user_id)),
      unread: threads.some(threadUnread),
    };
  }, [entry, place]);
}

function ThreadRowMark({ thread }: { thread: AgentThreadRow }) {
  if (thread.lease_user_id) return <StateMark kind="working" label="Working" />;
  if (threadUnread(thread)) return <StateMark kind="results" />;
  return null;
}

export function SidebarAgentThreads({
  state,
  openThread,
  canManage,
  onOpenThread,
}: {
  state: ChannelThreadsState;
  openThread: string | null;
  canManage: boolean;
  onOpenThread(threadId: string): void;
}) {
  const me = useUserStore((store) => store.me?.id || store.accountId || "");
  const [all, setAll] = useState(false);
  const [renaming, setRenaming] = useState<AgentThreadRow | null>(null);
  const [membersOf, setMembersOf] = useState<AgentThreadRow | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const threads = useMemo(
    () =>
      state.threads
        .filter((thread) => !thread.main)
        .sort((a, b) => b.updated_at.localeCompare(a.updated_at)),
    [state.threads],
  );
  const place = state.place;
  if (!threads.length || !place) return null;
  const shown = all ? threads : threads.slice(0, firstThreads);
  const titleOf = (thread: AgentThreadRow) => threadTitleOf(state.titles[thread.id], thread.main);
  return (
    <>
      <NavBranch under="face">
        {shown.map((thread) => {
          const picked = openThread === thread.id;
          const editable = thread.maker_user_id === me || canManage;
          return (
            <div key={thread.id} className="group/row relative flex flex-col">
              <NavRow
                nested="face"
                hover="fill"
                current={picked}
                onClick={() => onOpenThread(thread.id)}
              >
                <NavRowLabel bright={picked || threadUnread(thread)} className="min-w-0 flex-1">
                  {titleOf(thread)}
                </NavRowLabel>
                {thread.open ? null : <ClosedMark />}
                <ThreadRowMark thread={thread} />
              </NavRow>
              {editable ? (
                <RowTools reveal="cover" ground="chrome">
                  <RowActions label="Thread actions">
                    {() => (
                      <>
                        <MenuItem
                          icon={Pencil}
                          label="Rename"
                          onSelect={() => setRenaming(thread)}
                        />
                        {!thread.open && thread.maker_user_id === me ? (
                          <MenuItem
                            icon={Users}
                            label="Members…"
                            onSelect={() => setMembersOf(thread)}
                          />
                        ) : null}
                        <MenuItem
                          icon={Trash2}
                          label="Delete"
                          danger
                          onSelect={() =>
                            void confirm({
                              title: `Delete "${titleOf(thread)}"?`,
                              what: "Its messages are deleted for everyone in the channel. This can't be undone.",
                              onConfirm: () =>
                                deleteThread(threadPlaceOf(thread, place)).catch(
                                  (error: unknown) => {
                                    notify({
                                      message: `Couldn't delete the thread: ${error instanceof Error ? error.message : String(error)}`,
                                      tone: "error",
                                    });
                                  },
                                ),
                            })
                          }
                        />
                      </>
                    )}
                  </RowActions>
                </RowTools>
              ) : null}
            </div>
          );
        })}
        {threads.length > firstThreads ? (
          <div key="more" className="pl-10">
            <DisclosureButton open={all} onClick={() => setAll((value) => !value)}>
              {all ? "Show fewer" : "Show all"}
            </DisclosureButton>
          </div>
        ) : null}
      </NavBranch>
      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title="Rename thread"
          initialName={titleOf(renaming)}
          onConfirm={(title) => renameThread(threadPlaceOf(renaming, place), title)}
          onClose={() => setRenaming(null)}
        />
      ) : null}
      {membersOf ? (
        <ThreadMembersDialog
          key={membersOf.id}
          place={threadPlaceOf(membersOf, place)}
          thread={membersOf}
          me={me}
          onClose={() => setMembersOf(null)}
        />
      ) : null}
      {dialog}
    </>
  );
}
