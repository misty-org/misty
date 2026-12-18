import { useEffect, useMemo, useState } from "react";
import { DoorOpen, FolderPlus, GitFork, Pencil, Square, Trash2, Users } from "lucide-react";
import {
  Badge,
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
import type { SpaceChannelInfo } from "@/features/agents/spaces-gateway/spaces_gateway";
import { deleteThread, leaveThread, renameThread, threadTitleOf } from "./thread_actions";
import { loadChannel, threadPlaceOf, useThreadStore, type ChannelPlace } from "./thread_store";
import type { AgentThreadRow } from "./thread_types";
import { ThreadMembersDialog } from "./ThreadMembersDialog";
import { PromoteThreadsDialog, eligibleThreadsForPromotion } from "./PromoteThreadsDialog";
import { forceStopThread, forkThread, getThreadFamily } from "./thread_orchestration";

const firstThreads = 5;

export type ChannelThreadsState = {
  place: ChannelPlace | null;
  threads: AgentThreadRow[];
  titles: Record<string, string>;
  working: boolean;
  unread: boolean;
};

import { useThreadUnread } from "./thread_read";

export function useAgentChannelThreads(
  spaceId: string,
  conversation: SpaceChannelInfo,
): ChannelThreadsState {
  const unread = useThreadUnread();
  const readable = Boolean(conversation.readable);
  const agentId = readable ? (conversation.agent_id ?? "") : "";
  const reachable = readable && Boolean(agentId || conversation.agent_unavailable);
  const projectId = conversation.project_id ?? "";
  const place = useMemo<ChannelPlace | null>(
    () => (reachable ? { spaceId, channelId: conversation.id, projectId, agentId } : null),
    [reachable, spaceId, conversation.id, projectId, agentId],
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
      unread: threads.some((row) => unread(row, projectId)),
    };
  }, [entry, place, unread, projectId]);
}

function ThreadRowMark({ thread, unread }: { thread: AgentThreadRow; unread: boolean }) {
  if (thread.lease_user_id) return <StateMark kind="working" label="Working" />;
  if (unread) return <StateMark kind="results" />;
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
  onOpenThread(threadId: string, event: React.MouseEvent): void;
}) {
  const unread = useThreadUnread();
  const me = useUserStore((store) => store.me?.id || store.accountId || "");
  const [all, setAll] = useState(false);
  const [renaming, setRenaming] = useState<AgentThreadRow | null>(null);
  const [membersOf, setMembersOf] = useState<AgentThreadRow | null>(null);
  const [promoting, setPromoting] = useState(false);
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
  const promotableCount =
    canManage && place.agentId ? eligibleThreadsForPromotion(threads).length : 0;
  const shown = all ? threads : threads.slice(0, firstThreads);
  const titleOf = (thread: AgentThreadRow) => threadTitleOf(state.titles[thread.id], thread.main);
  return (
    <>
      <NavBranch under="face">
        {shown.map((thread) => {
          const picked = openThread === thread.id;
          const editable = thread.maker_user_id === me || canManage;
          const leavable =
            !thread.open && thread.maker_user_id !== me && thread.members.includes(me);
          const family = getThreadFamily(
            JSON.stringify([place.spaceId, place.channelId]),
            thread.id,
          );
          const familyLabel = family.parentId
            ? "Fork"
            : family.children.length > 0
              ? `${family.children.length} ${family.children.length === 1 ? "fork" : "forks"}`
              : null;
          const scopeKey = JSON.stringify([place.spaceId, place.channelId]);
          return (
            <div key={thread.id} className="group/row relative flex flex-col">
              <NavRow
                nested="face"
                hover="fill"
                current={picked}
                className="text-meta"
                onClick={(event) => onOpenThread(thread.id, event)}
              >
                <NavRowLabel
                  bright={picked || unread(thread, place.projectId)}
                  className="min-w-0 text-meta"
                >
                  {titleOf(thread)}
                </NavRowLabel>
                {familyLabel ? <Badge>{familyLabel}</Badge> : null}
                {thread.open ? null : <ClosedMark />}
                <span className="flex-1" />
                <ThreadRowMark thread={thread} unread={unread(thread, place.projectId)} />
              </NavRow>
              {editable || leavable ? (
                <RowTools reveal="cover" ground="chrome">
                  <RowActions label="Thread actions">
                    {() => (
                      <>
                        {editable ? (
                          <MenuItem
                            icon={Pencil}
                            label="Rename"
                            onSelect={() => setRenaming(thread)}
                          />
                        ) : null}
                        {promotableCount >= 2 ? (
                          <MenuItem
                            icon={FolderPlus}
                            label="Promote multiple threads…"
                            onSelect={() => setPromoting(true)}
                          />
                        ) : null}
                        {!thread.open && thread.maker_user_id === me && place.projectId ? (
                          <MenuItem
                            icon={Users}
                            label="Members…"
                            onSelect={() => setMembersOf(thread)}
                          />
                        ) : null}
                        {editable ? (
                          <MenuItem
                            icon={GitFork}
                            label="Fork thread"
                            onSelect={() =>
                              void forkThread({
                                scope: scopeKey,
                                spaceId: place.spaceId,
                                channelId: place.channelId,
                                parentId: thread.id,
                                title: `${titleOf(thread)} (fork)`,
                                open: thread.open,
                              })
                                .then(async () => {
                                  await loadChannel(place);
                                  notify({ message: "Forked thread." });
                                })
                                .catch((error: unknown) => {
                                  notify({
                                    message: `Couldn't fork the thread: ${error instanceof Error ? error.message : String(error)}`,
                                    tone: "error",
                                  });
                                })
                            }
                          />
                        ) : null}
                        {thread.lease_user_id ? (
                          <MenuItem
                            icon={Square}
                            label="Force stop"
                            onSelect={() =>
                              void forceStopThread({
                                me,
                                thread,
                                local: false,
                              }).then((outcome) => {
                                notify({
                                  message:
                                    outcome === "stopped"
                                      ? "Stopped thread run."
                                      : outcome === "unauthorized"
                                        ? "You cannot stop this run."
                                        : `Run stop outcome: ${outcome}.`,
                                });
                              })
                            }
                          />
                        ) : null}
                        {leavable ? (
                          <MenuItem
                            icon={DoorOpen}
                            label="Leave thread"
                            onSelect={() =>
                              void leaveThread(threadPlaceOf(thread, place), me, scopeKey).catch(
                                (error: unknown) => {
                                  notify({
                                    message: `Couldn't leave the thread: ${error instanceof Error ? error.message : String(error)}`,
                                    tone: "error",
                                  });
                                },
                              )
                            }
                          />
                        ) : null}
                        {editable ? (
                          <MenuItem
                            icon={Trash2}
                            label="Delete"
                            danger
                            onSelect={() =>
                              void confirm({
                                title: `Delete "${titleOf(thread)}"?`,
                                what: "Its messages are deleted for everyone in the channel. This can't be undone.",
                                onConfirm: () =>
                                  deleteThread(threadPlaceOf(thread, place), scopeKey).catch(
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
                        ) : null}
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
      {promoting && place.agentId ? (
        <PromoteThreadsDialog
          open={promoting}
          spaceId={place.spaceId}
          channelId={place.channelId}
          agentId={place.agentId}
          threads={threads}
          titles={state.titles}
          onClose={() => setPromoting(false)}
          onPromoted={() => {
            void loadChannel(place);
            notify({ message: "Promoted selected threads to a new project." });
          }}
        />
      ) : null}
      {dialog}
    </>
  );
}
