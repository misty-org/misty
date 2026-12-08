import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { DoorOpen, MessagesSquare, Pencil, Trash2, Users, Wrench } from "lucide-react";
import {
  ChannelHeader,
  EmptyState,
  ErrorState,
  MenuItem,
  PaneLoading,
  RenameItemDialog,
  Surface,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import {
  ChatSearchBox,
  chatBarActions,
  chatMembersItem,
  chatMuteItem,
  chatPinnedItem,
  chatThreadsItem,
  useSpacesStore,
  type SpaceConversation,
} from "@/features/spaces";
import { chatMuteId, useMuted } from "@/shared/lib/message_notices";
import { agentThreadPath } from "./thread_route";
import { useUserStore } from "@/features/account/core";
import { AgentWorkspaceFrame } from "@/features/agents/methods/AgentWorkspaceFrame";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useSidePanel, useToolkitShown } from "@/features/agents/context-panel/side_panel_store";
import { chatToolInfo } from "@/features/agents/context-panel/chat_tools";
import { useToolShortcuts } from "@/features/agents/context-panel/ChatTools";
import { EngineSignInCover } from "@/features/agents/engines/EngineSignInCover";
import { AgentThreadConversation } from "./AgentThreadConversation";
import { NewThreadDialog, type NewThreadChoice } from "./NewThreadDialog";
import { ThreadMembersDialog } from "./ThreadMembersDialog";
import { threadUnread, useChannelColumn, type ChannelPeople } from "./ChannelSideViews";
import {
  runSearch,
  toggleChannelView,
  typeSearch,
  useChannelView,
  useOpenChannelView,
  type ChannelView,
} from "./channel_view";
import {
  createThread,
  deleteThread,
  leaveThread,
  renameThread,
  threadTitleOf,
} from "./thread_actions";
import { loadChannel, useThreadStore, type ChannelPlace } from "./thread_store";
import type { AgentThreadRow, ThreadPlace } from "./thread_types";
import type { AgentProfile } from "@/shared/schemas";

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

function ThreadBar({
  spaceId,
  channel,
  agent,
  thread,
  title,
  canManage,
  me,
  view,
  onNewThread,
  onRename,
  onMembers,
  onDelete,
  onLeave,
}: {
  spaceId: string;
  channel: SpaceConversation;
  agent: AgentProfile;
  thread?: AgentThreadRow;
  title: string;
  canManage: boolean;
  me: string;
  view: ChannelView | null;
  onNewThread(): void;
  onRename(): void;
  onMembers(): void;
  onDelete(): void;
  onLeave(): void;
}) {
  const toolkitShown = useToolkitShown((state) => state.value);
  const activity = useSidePanel((state) => state.activity);
  const shortcuts = useToolShortcuts();
  const searchText = useChannelView((state) => (state.channelId === channel.id ? state.text : ""));
  const threadsUnread = useThreadStore(
    (state) =>
      state.channels[channel.id]?.threads.filter((item) => !item.main && threadUnread(item))
        .length ?? 0,
  );
  const mute = useMuted(spaceId, chatMuteId(spaceId, channel.id), "this chat");
  const maker = thread?.maker_user_id === me;
  const rows = (
    <>
      <MenuItem icon={MessagesSquare} label="New thread" onSelect={onNewThread} />
      {thread && !thread.main ? (
        <>
          {maker || canManage ? (
            <MenuItem icon={Pencil} label="Rename thread" onSelect={onRename} />
          ) : null}
          {!thread.open && maker ? (
            <MenuItem icon={Users} label="Members…" onSelect={onMembers} />
          ) : null}
          {!thread.open && !maker && thread.members.includes(me) ? (
            <MenuItem icon={DoorOpen} label="Leave thread" onSelect={onLeave} />
          ) : null}
          {maker || canManage ? (
            <MenuItem icon={Trash2} label="Delete thread" danger onSelect={onDelete} />
          ) : null}
        </>
      ) : null}
    </>
  );
  return (
    <ChannelHeader
      leading={<AgentAvatar agent={agent} face size="xs" />}
      name={channel.title}
      thread={thread?.main ? undefined : title}
      actions={chatBarActions({
        threads: chatThreadsItem({
          unread: threadsUnread,
          open: view === "threads",
          toggle: () => toggleChannelView(channel.id, "threads"),
        }),
        mute: chatMuteItem(mute),
        pinned: chatPinnedItem({
          open: view === "pinned",
          toggle: () => toggleChannelView(channel.id, "pinned"),
        }),
        members: chatMembersItem({
          open: view === "members",
          toggle: () => toggleChannelView(channel.id, "members"),
        }),
        extra: [
          {
            id: "activity",
            icon: chatToolInfo.activity.icon,
            label: chatToolInfo.activity.name,
            shortcut: shortcuts.activity || undefined,
            priority: 4,
            pressed: activity,
            onSelect: () => useSidePanel.getState().toggleActivity(),
          },
          {
            id: "tools",
            icon: Wrench,
            label: "Tools",
            priority: 3,
            pressed: toolkitShown,
            onSelect: () => useToolkitShown.getState().set(!toolkitShown),
          },
        ],
        more: rows,
      })}
      end={
        <ChatSearchBox
          value={searchText}
          onChange={(value) => typeSearch(channel.id, value)}
          onSearch={(value) => runSearch(channel.id, value)}
          onClear={() => typeSearch(channel.id, "")}
        />
      }
    />
  );
}

export default function AgentChannelPage({
  spaceId,
  channel,
  threadId,
}: {
  spaceId: string;
  channel: SpaceConversation;
  threadId?: string;
}) {
  const navigate = useNavigate();
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const agentId = channel.agent_id ?? "";
  const projectId = channel.project_id ?? "";
  const agents = usePersonalAgentsStore((state) => state.agents);
  const agentsLoading = usePersonalAgentsStore((state) => state.loading);
  const agentsAccount = usePersonalAgentsStore((state) => state.accountId);
  const agent = agents.find((item) => item.id === agentId && item.space_id === spaceId)
    ?? agents.find((item) => item.id === agentId);
  useEffect(() => {
    if (me && agentsAccount !== me) void usePersonalAgentsStore.getState().load(me);
  }, [me, agentsAccount]);
  const channelPlace = useMemo<ChannelPlace>(
    () => ({ spaceId, channelId: channel.id, projectId, agentId }),
    [spaceId, channel.id, projectId, agentId],
  );
  useEffect(() => {
    if (projectId && agentId) void loadChannel(channelPlace);
  }, [channelPlace, projectId, agentId]);
  const entry = useThreadStore((state) => state.channels[channel.id]);
  const thread =
    entry?.threads.find((item) => item.id === threadId) ??
    (threadId ? undefined : entry?.threads.find((item) => item.main));
  const title = thread ? threadTitleOf(entry?.titles[thread.id], thread.main) : "";
  const place = useMemo<ThreadPlace | undefined>(
    () => (thread ? { ...channelPlace, threadId: thread.id } : undefined),
    [thread, channelPlace],
  );
  const [creating, setCreating] = useState<{ title: string } | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [editingMembers, setEditingMembers] = useState(false);
  const view = useOpenChannelView(channel.id);
  const searched = useChannelView((state) => (state.channelId === channel.id ? state.searched : ""));
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const myName = useUserStore((state) => state.me?.username || "");
  const people = useMemo<ChannelPeople>(
    () => ({
      me,
      nameOf: (userId) => {
        if (!userId) return "Someone";
        if (userId === me) return myName || "You";
        return members?.find((member) => member.user_id === userId)?.name || "Someone";
      },
      versionOf: (userId) =>
        members?.find((member) => member.user_id === userId)?.avatar_version ?? undefined,
    }),
    [me, myName, members],
  );
  const { confirm, dialog } = useConfirmDelete();
  const permissions = channel.permissions;
  const canSend = !permissions || permissions.includes("messages.write");
  const canManage = Boolean(permissions?.includes("channels.manage"));
  const canPin =
    Boolean(permissions?.includes("messages.manage")) || thread?.maker_user_id === me;
  const openThread = (id?: string) => navigate(agentThreadPath(spaceId, channel.id, id));
  const create = async (choice: NewThreadChoice) => {
    const made = await createThread(channelPlace, choice);
    openThread(made.id);
  };

  let body;
  if (!projectId || !agentId)
    body = <EmptyState title="This channel's agent isn't available" />;
  else if (!agent && (agentsLoading || agentsAccount !== me))
    body = <PaneLoading label="Loading the agent" />;
  else if (!agent) body = <EmptyState title="This channel's agent isn't available" />;
  else if (!entry?.loaded) body = <PaneLoading label="Loading the threads" />;
  else if (entry.error && !entry.threads.length)
    body = (
      <ErrorState
        title="This channel couldn't load"
        line={entry.error}
        action={{ label: "Try again", onClick: () => void loadChannel(channelPlace) }}
      />
    );
  else if (!thread || !place)
    body = (
      <EmptyState
        title="This thread isn't here any more"
        action={{ label: "Open the channel", onClick: () => openThread() }}
      />
    );

  const channelColumn = useChannelColumn({
    view,
    spaceId,
    channel,
    projectId,
    place,
    agent,
    people,
    canPin,
    query: searched,
    onOpenThread: (id) => openThread(id),
    onNewThread: () => setCreating({ title: "" }),
  });

  if (body || !agent || !thread || !place)
    return (
      <Surface as="main" tone="workspace" className="flex h-full min-h-0 min-w-0">
        {body}
      </Surface>
    );

  return (
    <Surface
      as="main"
      tone="workspace"
      className="@container/agents relative flex h-full min-h-0 min-w-0 overflow-hidden"
    >
      <AgentWorkspaceFrame
        key={`${channel.id}:${thread.id}`}
        agent={agent}
        conversations={[]}
        conversationId={thread.id}
        channelColumn={channelColumn}
        header={
          <ThreadBar
            spaceId={spaceId}
            channel={channel}
            agent={agent}
            thread={thread}
            title={title}
            canManage={canManage}
            me={me}
            view={view}
            onNewThread={() => setCreating({ title: "" })}
            onRename={() => setRenaming(true)}
            onMembers={() => setEditingMembers(true)}
            onDelete={() =>
              void confirm({
                title: `Delete "${title}"?`,
                what: "Its messages are deleted for everyone in the channel. This can't be undone.",
                onConfirm: async () => {
                  await deleteThread(place);
                  openThread();
                },
              })
            }
            onLeave={() =>
              void leaveThread(place, me)
                .then(() => openThread())
                .catch((error: unknown) => notify({ message: errorText(error), tone: "error" }))
            }
          />
        }
      >
        <div className="agents-chat relative flex min-h-0 min-w-90 flex-1 flex-col overflow-hidden [&>:not(.agent-conversation)]:shrink-0">
          <AgentThreadConversation
            key={thread.id}
            place={place}
            agent={agent}
            title={title || channel.title}
            accountId={me}
            canSend={canSend}
            onCreateThread={(text) => setCreating({ title: text.trim().split("\n")[0]?.slice(0, 56) ?? "" })}
          />
        </div>
      </AgentWorkspaceFrame>
      <EngineSignInCover agent={agent} />
      {creating ? (
        <NewThreadDialog
          spaceId={spaceId}
          projectId={projectId}
          me={me}
          initialTitle={creating.title}
          onCreate={create}
          onClose={() => setCreating(null)}
        />
      ) : null}
      {renaming ? (
        <RenameItemDialog
          key={thread.id}
          title="Rename thread"
          initialName={title}
          onConfirm={(name) => renameThread(place, name)}
          onClose={() => setRenaming(false)}
        />
      ) : null}
      {editingMembers ? (
        <ThreadMembersDialog
          key={thread.id}
          place={place}
          thread={thread}
          me={me}
          onClose={() => setEditingMembers(false)}
        />
      ) : null}
      {dialog}
    </Surface>
  );
}
