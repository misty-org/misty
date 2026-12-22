import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Link2, Wrench } from "lucide-react";
import {
  ChannelHeader,
  composerViewportClass,
  EmptyState,
  ErrorState,
  PaneLoading,
  Surface,
} from "@misty/ui";
import { spaceChatParts } from "@/features/agents/spaces-gateway/space_chat_parts";
import {
  useSpaceInfo,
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
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { GuestLinksController } from "./GuestLinksController";
import { guestTarget } from "./guest_links";
import { privateAgentChannel } from "./private_agent_channel";
import {
  SideChatAccess,
  stageSideQuote,
} from "@/features/agents/conversations/view/side_chat_drafts";
import { AgentThreadConversation } from "./AgentThreadConversation";
import { NewThreadDialog, type NewThreadChoice } from "./NewThreadDialog";
import { usePrivateThreadActions } from "./PrivateThreadActions";
import { selectedOtherDevice } from "./attachment_access";
import { useChannelDevicesStore } from "./channel_hosting";
import { idleWorkspace } from "./thread_workspace";
import { useThreadNavigation } from "./ThreadNavigation";
import { useThreadUnread } from "./thread_read";
import { useChannelColumn, type ChannelPeople } from "./ChannelSideViews";
import { toggleChannelView, useOpenChannelView, type ChannelView } from "./channel_view";
import { useNewThreadShortcut } from "./use_new_thread_shortcut";
import { createThread, threadTitleOf } from "./thread_actions";
import { loadChannel, useThreadStore, type ChannelPlace } from "./thread_store";
import type { AgentThreadRow, ThreadPlace } from "./thread_types";
import type { AgentProfile } from "@/shared/schemas";

function ThreadBar({
  spaceId,
  channel,
  agent,
  thread,
  title,
  view,
  tools,
  navigation,
}: {
  spaceId: string;
  channel: SpaceChannelInfo;
  agent: AgentProfile;
  thread?: AgentThreadRow;
  title: string;
  view: ChannelView | null;
  tools: boolean;
  navigation: ReturnType<typeof useThreadNavigation>["actions"];
}) {
  const space = useSpaceInfo(spaceId);
  const personal = space?.is_personal;
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const shown = useWorkspaceViewShown();
  const target =
    shown && tools && hasTauriInternals() && !isMobileApp()
      ? guestTarget(me, space, channel, thread)
      : undefined;
  const scope = target
    ? JSON.stringify([me, spaceId, channel.id, thread?.id, target.administrator])
    : undefined;
  const [guest, setGuest] = useState<string>();
  const closeGuest = useCallback(() => setGuest(undefined), []);
  useEffect(() => {
    if (guest && scope !== guest) closeGuest();
  }, [scope, guest, closeGuest]);
  const sideShown = useSidePanel(sidePanelShown);
  const activity = useSidePanel((state) => state.activity);
  const shortcuts = useToolShortcuts();
  const mute = useMuted(spaceId, chatMuteId(spaceId, channel.id), "this chat");
  const threadUnread = useThreadUnread();
  const threadsUnread = useThreadStore(
    (state) =>
      state.channels[channel.id]?.threads.filter(
        (item) => !item.main && threadUnread(item, channel.project_id ?? ""),
      ).length ?? 0,
  );
  const {
    ChatSearchBox,
    chatBarActions,
    chatMembersItem,
    chatMuteItem,
    chatPinnedItem,
    chatThreadsItem,
  } = spaceChatParts.get();
  return (
    <>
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
          mute: { ...chatMuteItem(mute), overflow: "always" },
          pinned: {
            ...chatPinnedItem({
              open: view === "pinned",
              toggle: () => toggleChannelView(channel.id, "pinned"),
            }),
            overflow: "always",
          },
          members: personal
            ? undefined
            : chatMembersItem({
                open: view === "members",
                toggle: () => toggleChannelView(channel.id, "members"),
              }),
          extra: tools
            ? [
                ...navigation,
                ...(scope
                  ? [
                      {
                        id: "guest-links",
                        icon: Link2,
                        label: "Share with guest",
                        priority: 2,
                        overflow: "always" as const,
                        onSelect: () => setGuest(scope),
                      },
                    ]
                  : []),
                {
                  id: "activity",
                  icon: chatToolInfo.activity.icon,
                  label: chatToolInfo.activity.name,
                  shortcut: shortcuts.activity || undefined,
                  priority: 4,
                  pressed: activity,
                  onSelect: () => useSidePanel.getState().toggleActivity(),
                },
                ...(!sideShown || activity
                  ? [
                      {
                        id: "tools",
                        icon: Wrench,
                        label: "Toolkit",
                        shortcut: shortcuts.toolkit || undefined,
                        priority: 3,
                        pressed: false,
                        onSelect: () => useSidePanel.getState().togglePanel(),
                      },
                    ]
                  : []),
              ]
            : [],
        })}
        end={<ChatSearchBox findKey={channel.id} />}
      />
      {target && guest && guest === scope && (
        <GuestLinksController
          key={scope}
          target={target}
          spaceName={space?.name || "Space"}
          threadName={thread?.main ? channel.title : channel.title + " / " + title}
          onClose={closeGuest}
        />
      )}
    </>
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
  const [creating, setCreating] = useState<{
    title: string;
    valid?(): boolean;
    scope?: ThreadPlace;
  } | null>(null);
  const openView = useOpenChannelView(channel.id);
  const ownerSpace = useSpaceInfo(spaceId);
  const personal = ownerSpace?.is_personal;
  const idle = useThreadStore((state) => idleWorkspace(state.threads[activeThreadId]));
  const localDevice = useChannelDevicesStore((state) =>
    selectedOtherDevice(state, channel.id) ? undefined : state.localDeviceId,
  );
  const view = personal && openView === "members" ? null : openView;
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
  const permissions = channel.permissions;
  const canSend = !unavailable && (!permissions || permissions.includes("messages.write"));
  const canPin = Boolean(permissions?.includes("messages.manage")) || thread?.maker_user_id === me;
  const openThread = (id?: string) => navigate(agentThreadPath(spaceId, channel.id, id));
  const desktopReady =
    canSend &&
    !!thread &&
    !!agent?.enabled &&
    agentsAccount === me &&
    hasTauriInternals() &&
    !isMobileApp();
  const draftArea = useNewThreadShortcut(me, place, desktopReady && !creating, (valid) =>
    setCreating({ title: "", valid, scope: place }),
  );
  const navigation = useThreadNavigation({
    account: me,
    place,
    root: draftArea,
    enabled:
      hasTauriInternals() &&
      !isMobileApp() &&
      !!channel.readable &&
      !unavailable &&
      !!agent &&
      agentsAccount === me &&
      !creating,
    title: channel.title,
    onOpen: openThread,
  });
  const privateActions = usePrivateThreadActions({
    account: me,
    workspaceDevice:
      personal === true && ownerSpace?.owner_user_id === me ? localDevice : undefined,
    workspaceIdle: idle,
    place,
    agent,
    root: draftArea,
    project: channel.project_name ?? "",
    enabled: desktopReady && !creating && privateAgentChannel(channel, spaceId, me),
  });
  const create = async (choice: NewThreadChoice) => {
    if (creating?.valid && (!desktopReady || creating.scope !== place || !creating.valid()))
      throw Error("This channel changed. Close this dialog and reopen New thread.");
    const made = await createThread(channelPlace, choice, creating?.valid);
    if (!creating?.valid || creating.valid()) openThread(made.id);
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
    onOpenThread: openThread,
    onNewThread: canSend ? () => setCreating({ title: "" }) : undefined,
  });

  if (body || !agent || !place)
    return (
      <Surface as="main" tone="workspace" className="flex h-full min-h-0 min-w-0">
        {body}
      </Surface>
    );

  const sideAccess = {
    openThread,
    origin: place,
    account: me,
    writable: canSend && Boolean(agent.enabled),
    single: privateAgentChannel(channel, spaceId, me),
  };
  return (
    <Surface
      as="main"
      tone="workspace"
      className="@container/agents relative flex h-full min-h-0 min-w-0 overflow-hidden"
    >
      {navigation.dialog}
      {privateActions.dialog}
      <SideChatAccess.Provider value={sideAccess}>
        <AgentWorkspaceFrame
          key={channel.id}
          agent={agent}
          conversations={[]}
          conversationId={place.threadId}
          reviewOwner={{ account: me, spaceId, personal: !!personal }}
          channelId={channel.id}
          channelName={channel.title}
          channelColumn={channelColumn}
          tools={!unavailable}
          header={
            <ThreadBar
              navigation={[...navigation.actions, ...privateActions.actions]}
              spaceId={spaceId}
              channel={channel}
              agent={agent}
              thread={thread}
              title={title}
              view={view}
              tools={!unavailable}
            />
          }
        >
          <div
            ref={draftArea}
            key={place.threadId}
            className={`agents-chat ${composerViewportClass} min-w-90 [&>:not(.agent-conversation)]:shrink-0`}
          >
            <AgentThreadConversation
              key={place.threadId}
              place={place}
              agent={agent}
              title={title || channel.title}
              accountId={me}
              findKey={channel.id}
              guestChannel={desktopReady && channel.audience === "space" ? channel : undefined}
              privateChannel={sideAccess.single}
              canSend={canSend}
              onAskInSideChat={
                sideAccess.single && sideAccess.writable
                  ? (text, alternate) => stageSideQuote(sideAccess, text, alternate)
                  : undefined
              }
              canApprove={Boolean(
                permissions?.includes("agents.approve") || permissions?.includes("administrator"),
              )}
              composer={
                unavailable ? () => <AgentUnavailableLine reason={unavailable} /> : undefined
              }
              onCreateThread={(text) =>
                setCreating({ title: text.trim().split("\n")[0]?.slice(0, 56) ?? "" })
              }
            />
          </div>
        </AgentWorkspaceFrame>
      </SideChatAccess.Provider>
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
    </Surface>
  );
}
