import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { DoorOpen, Pencil, Trash2, Users, Wrench } from "lucide-react";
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
import { spaceChatParts } from "@/features/agents/spaces-gateway/space_chat_parts";
import {
  useSpaceMembers,
  type SpaceChannelInfo,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import { chatMuteId, useMuted } from "@/shared/lib/message_notices";
import { agentThreadPath } from "./thread_route";
import { useUserStore } from "@/features/account/core";
import { AgentWorkspaceFrame } from "@/features/agents/methods/AgentWorkspaceFrame";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { sidePanelShown, useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { chatToolInfo } from "@/features/agents/context-panel/chat_tools";
import { useToolShortcuts } from "@/features/agents/context-panel/ChatTools";
import { ChannelLock } from "@/features/agents/channel-lock/ChannelLock";
import {
  AgentUnavailableLine,
  standInAgent,
} from "@/features/agents/channel-lock/AgentUnavailableLine";
import { AgentThreadConversation } from "./AgentThreadConversation";
import { NewThreadDialog, type NewThreadChoice } from "./NewThreadDialog";
import { ThreadMembersDialog } from "./ThreadMembersDialog";
import { useChannelColumn, type ChannelPeople } from "./ChannelSideViews";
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
  tools,
  onRename,
  onMembers,
  onDelete,
  onLeave,
}: {
  spaceId: string;
  channel: SpaceChannelInfo;
  agent: AgentProfile;
  thread?: AgentThreadRow;
  title: string;
  canManage: boolean;
  me: string;
  view: ChannelView | null;
  tools: boolean;
  onRename(): void;
  onMembers(): void;
  onDelete(): void;
  onLeave(): void;
}) {
  const sideShown = useSidePanel(sidePanelShown);
  const activity = useSidePanel((state) => state.activity);
  const shortcuts = useToolShortcuts();
  const searchText = useChannelView((state) => (state.channelId === channel.id ? state.text : ""));
  const mute = useMuted(spaceId, chatMuteId(spaceId, channel.id), "this chat");
  const { ChatSearchBox, chatBarActions, chatMembersItem, chatMuteItem, chatPinnedItem } =
    spaceChatParts.get();
  const maker = thread?.maker_user_id === me;
  const canEditThread = Boolean(thread && !thread.main && (maker || canManage));
  const canManageMembers = false;
  const canLeaveThread = false;
  const rows =
    canEditThread || canManageMembers || canLeaveThread ? (
      <>
        {canEditThread ? (
          <MenuItem icon={Pencil} label="Rename thread" onSelect={onRename} />
        ) : null}
        {canManageMembers ? <MenuItem icon={Users} label="Members…" onSelect={onMembers} /> : null}
        {canLeaveThread ? (
          <MenuItem icon={DoorOpen} label="Leave thread" onSelect={onLeave} />
        ) : null}
        {canEditThread ? (
          <MenuItem icon={Trash2} label="Delete thread" danger onSelect={onDelete} />
        ) : null}
      </>
    ) : undefined;
  return (
    <ChannelHeader
      leading={<AgentAvatar agent={agent} face size="xs" />}
      name={channel.title}
      thread={thread?.main ? undefined : title}
      actions={chatBarActions({
        mute: chatMuteItem(mute),
        pinned: chatPinnedItem({
          open: view === "pinned",
          toggle: () => toggleChannelView(channel.id, "pinned"),
        }),
        members: chatMembersItem({
          open: view === "members",
          toggle: () => toggleChannelView(channel.id, "members"),
        }),
        extra: tools
          ? [
              {
                id: "activity",
                icon: chatToolInfo.activity.icon,
                label: chatToolInfo.activity.name,
                shortcut: shortcuts.activity || undefined,
                priority: 4,
                pressed: activity,
                onSelect: () => useSidePanel.getState().toggleActivity(),
              },
              ...(!sideShown
                ? [
                    {
                      id: "tools",
                      icon: Wrench,
                      label: "Tools",
                      priority: 3,
                      pressed: false,
                      onSelect: () => useSidePanel.getState().togglePanel(),
                    },
                  ]
                : []),
            ]
          : [],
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
  channel: SpaceChannelInfo;
  threadId?: string;
}) {
  const navigate = useNavigate();
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const agentId = channel.agent_id ?? "";
  const projectId = channel.project_id ?? "";
  const agents = usePersonalAgentsStore((state) => state.agents);
  const agentsLoading = usePersonalAgentsStore((state) => state.loading);
  const agentsAccount = usePersonalAgentsStore((state) => state.accountId);
  const unavailable = channel.agent_unavailable ?? (agentId ? undefined : "removed");
  const ownAgent =
    agents.find((item) => item.id === agentId && item.space_id === spaceId) ??
    agents.find((item) => item.id === agentId);
  const standIn = useMemo(
    () => (unavailable && !ownAgent ? standInAgent(spaceId, channel) : undefined),
    [unavailable, ownAgent, spaceId, channel],
  );
  const agent = ownAgent ?? standIn;
  useEffect(() => {
    if (me && agentsAccount !== me) void usePersonalAgentsStore.getState().load(me);
  }, [me, agentsAccount]);
  const channelPlace = useMemo<ChannelPlace>(
    () => ({ spaceId, channelId: channel.id, projectId, agentId }),
    [spaceId, channel.id, projectId, agentId],
  );
  useEffect(() => {
    if (agentId || unavailable) void loadChannel(channelPlace);
  }, [channelPlace, agentId, unavailable]);
  const entry = useThreadStore((state) => state.channels[channel.id]);
  const thread =
    entry?.threads.find((item) => item.id === threadId) ??
    (threadId ? undefined : entry?.threads.find((item) => item.main));
  const activeThreadId = thread?.id ?? threadId ?? "";
  const title = thread ? threadTitleOf(entry?.titles[thread.id], thread.main) : "";
  const place = useMemo<ThreadPlace | undefined>(
    () => (activeThreadId ? { ...channelPlace, threadId: activeThreadId } : undefined),
    [activeThreadId, channelPlace],
  );
  const [creating, setCreating] = useState<{ title: string } | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [editingMembers, setEditingMembers] = useState(false);
  const view = useOpenChannelView(channel.id);
  const searched = useChannelView((state) =>
    state.channelId === channel.id ? state.searched : "",
  );
  const members = useSpaceMembers(spaceId);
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
  const canSend = !unavailable && (!permissions || permissions.includes("messages.write"));
  const canManage = Boolean(permissions?.includes("channels.manage"));
  const canPin = Boolean(permissions?.includes("messages.manage")) || thread?.maker_user_id === me;
  const openThread = (id?: string) => navigate(agentThreadPath(spaceId, channel.id, id));
  const create = async (choice: NewThreadChoice) => {
    const made = await createThread(channelPlace, choice);
    openThread(made.id);
  };

  let body;
  if (!agentId && !unavailable) body = <EmptyState title="This channel's agent isn't available" />;
  else if (!agent && (agentsLoading || agentsAccount !== me))
    body = <PaneLoading label="Loading the agent" />;
  else if (!agent) body = <EmptyState title="This channel's agent isn't available" />;
  else if (!entry?.loaded && !threadId) body = <PaneLoading label="Loading the threads" />;
  else if (entry?.loaded && entry.error && !entry.threads.length)
    body = (
      <ErrorState
        title="This channel couldn't load"
        line={entry.error}
        action={{ label: "Try again", onClick: () => void loadChannel(channelPlace) }}
      />
    );
  else if (entry?.loaded && (!thread || !place))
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
  });

  if (body || !agent || !place)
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
        key={channel.id}
        agent={agent}
        conversations={[]}
        conversationId={place.threadId}
        channelId={channel.id}
        channelName={channel.title}
        channelColumn={channelColumn}
        tools={!unavailable}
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
            tools={!unavailable}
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
            key={place.threadId}
            place={place}
            agent={agent}
            title={title || channel.title}
            accountId={me}
            canSend={canSend}
            canApprove={Boolean(
              permissions?.includes("agents.approve") || permissions?.includes("administrator"),
            )}
            composer={unavailable ? () => <AgentUnavailableLine reason={unavailable} /> : undefined}
            onCreateThread={(text) =>
              setCreating({ title: text.trim().split("\n")[0]?.slice(0, 56) ?? "" })
            }
          />
        </div>
      </AgentWorkspaceFrame>
      {unavailable ? null : (
        <ChannelLock
          agent={agent}
          projectMember={channel.project_member}
          projectName={channel.project_name}
        />
      )}
      {creating ? (
        <NewThreadDialog
          initialTitle={creating.title}
          onCreate={create}
          onClose={() => setCreating(null)}
        />
      ) : null}
      {renaming && thread ? (
        <RenameItemDialog
          key={thread.id}
          title="Rename thread"
          initialName={title}
          onConfirm={(name) => renameThread(place, name)}
          onClose={() => setRenaming(false)}
        />
      ) : null}
      {editingMembers && thread ? (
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
