import { useEffect, useMemo, type ReactNode } from "react";
import { useAuth } from "@/features/account";
import {
  agentThreadPath,
  placeChatsWithoutSpace,
  useAgentAccountId,
  useChatSectionsStore,
  useMistyStore,
  usePersonalAgentsStore,
} from "@/features/agents";
import { dockLeaves, useWorkspaceStore, type WorkspaceView } from "@/features/app-windows";
import { useActiveVoiceChannel, useCallSpeaking, voicePath } from "@/features/voice";
import { personInitials } from "@/shared/lib/person_initials";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import type { Space, SpaceConversation } from "@/features/spaces";
import {
  channelAudience,
  ChannelRowMenu,
  conversationName,
  conversationPath,
  spaceChatPath,
  useSpaceEveryoneUnread,
  channelLayout,
  ChannelCategoryList,
  SpaceSelector,
  useSpacesStore,
  useSpaceConversations,
  turnOnSecondFactor,
  useBlockedBySecondFactor,
  useSpaceThreads,
  useVoicePresence,
  useWindowSpace,
  watchVoicePresence,
} from "@/features/spaces";
import {
  Avatar,
  AvatarFallback,
  CountMark,
  ErrorState,
  NavRow,
  NavRowLabel,
  PaneLoading,
  spaceIcons,
  VoiceFaces,
} from "@misty/ui";
import { SidebarAgentChannel, type SidebarAgentPlace } from "./SidebarAgentChannel";
import { SidebarTextChannel } from "./SidebarTextChannel";
import { SidebarDirectChannel } from "./SidebarDirectChannel";
import { SidebarPlaces } from "./SidebarPlaces";
import { SpaceSwitcher } from "./SpaceSwitcher";
import { SpaceInvitations } from "@/features/spaces";
import { chatSectionClass, sidebarMarkSlotClass } from "./styles";
import { openSidebarRoute } from "./space_navigation";

const ChannelIcon = spaceIcons.channel;
const VoiceIcon = spaceIcons.voice;

export function useFocusedRoute(): string {
  return useWorkspaceStore((state) => {
    const pane = dockLeaves(state.layout.root).find(
      (leaf) => leaf.id === state.layout.focusedPaneId,
    );
    return pane?.views.find((view) => view.id === pane.activeViewId)?.route ?? "";
  });
}

function SpaceSections({
  space,
  route,
  onOpen,
}: {
  space: Space;
  route: string;
  onOpen(view: WorkspaceView): void;
}) {
  const { user } = useAuth();
  const { conversations, categories, error, retry } = useSpaceConversations(space.id);
  const needsSecondFactor = useBlockedBySecondFactor(
    space.id,
    Boolean(error) && !conversations.length,
    retry,
  );
  const layout = useMemo(
    () => channelLayout(conversations, categories),
    [conversations, categories],
  );
  const [path, query = ""] = route.split("?");
  const inChat = path.includes("/social/misty");
  const openConversation = inChat ? new URLSearchParams(query).get("conversation") : null;
  const open = (target: string, event?: React.MouseEvent) =>
    openSidebarRoute(target, onOpen, event);
  const openCreated = (created: SpaceConversation) =>
    open(
      created.kind === "voice"
        ? voicePath(space.id, created.id)
        : created.kind === "agent"
          ? agentThreadPath(space.id, created.id)
          : conversationPath(space.id, created),
    );
  const notices = useMessageNotices((state) => state.value);
  const everyoneMuted = noticesMuted(notices, space.id, "");
  const everyoneCount = useSpaceEveryoneUnread(space.id);
  const everyoneUnread = everyoneMuted ? 0 : everyoneCount;
  const everyoneOpen = inChat && !openConversation;
  useEffect(() => watchVoicePresence(space.id), [space.id]);
  const inVoice = useVoicePresence((state) => state.bySpace[space.id]);
  const activeVoice = useActiveVoiceChannel();
  const speaking = useCallSpeaking();
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const spaceThreads = useSpaceThreads(space.id);
  const agents = usePersonalAgentsStore((state) => state.agents);
  const openThreadId = inChat ? new URLSearchParams(query).get("thread") : null;
  const agentPlace: SidebarAgentPlace = {
    conversation: openConversation,
    thread: openThreadId,
  };

  const agentRow = (conversation: SpaceConversation) => {
    const here = openConversation === conversation.id;
    return (
      <SidebarAgentChannel
        key={conversation.id}
        spaceId={space.id}
        conversation={conversation}
        agent={agents.find(
          (agent) => agent.id === conversation.agent_id && agent.space_id === space.id,
        )}
        here={agentPlace}
        menu={(row, threadAction) => (
          <ChannelRowMenu
            threadAction={threadAction}
            spaceId={space.id}
            conversation={conversation}
            onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
          >
            {row}
          </ChannelRowMenu>
        )}
        onOpen={(threadId, event) =>
          open(agentThreadPath(space.id, conversation.id, threadId), event)
        }
        onOpenClosed={(event) => open(conversationPath(space.id, conversation), event)}
      />
    );
  };

  const voiceRow = (conversation: (typeof conversations)[number]) => {
    const here = activeVoice?.spaceId === space.id && activeVoice.channelId === conversation.id;
    const people = inVoice?.[conversation.id] ?? [];
    const openVoice = (event: React.MouseEvent) => {
      open(voicePath(space.id, conversation.id), event);
    };
    return (
      <div key={conversation.id}>
        <ChannelRowMenu spaceId={space.id} conversation={conversation} onDeleted={() => undefined}>
          <NavRow
            current={here}
            muted={noticesMuted(notices, space.id, conversation.id)}
            className="gap-2.5"
            onClick={openVoice}
          >
            <span className={sidebarMarkSlotClass}>
              <VoiceIcon aria-hidden="true" />
            </span>
            <NavRowLabel bright={here} className="flex-1">
              {conversation.title}
            </NavRowLabel>
            <VoiceFaces
              people={people.map((userId) => {
                const member = members?.find((candidate) => candidate.user_id === userId);
                const name = member?.name ?? "Someone";
                return {
                  name,
                  speaking: here && speaking.includes(userId),
                  avatar: (
                    <Avatar size="xs" outline={avatarOutline(member?.avatar_decoration)}>
                      <AvatarFallback>{personInitials(name)}</AvatarFallback>
                    </Avatar>
                  ),
                };
              })}
            />
          </NavRow>
        </ChannelRowMenu>
      </div>
    );
  };

  const directRow = (conversation: SpaceConversation) => {
    const here = openConversation === conversation.id;
    return (
      <SidebarDirectChannel
        key={conversation.id}
        spaceId={space.id}
        conversation={conversation}
        me={user?.id}
        here={here}
        muted={noticesMuted(notices, space.id, conversation.id)}
        menu={(row) => (
          <ChannelRowMenu
            spaceId={space.id}
            conversation={conversation}
            onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
          >
            {row}
          </ChannelRowMenu>
        )}
        onOpen={(event) => open(conversationPath(space.id, conversation), event)}
      />
    );
  };

  const conversationRow = (conversation: (typeof conversations)[number]) => {
    if (conversation.kind === "voice") return voiceRow(conversation);
    if (conversation.kind === "agent") return agentRow(conversation);
    if (channelAudience(conversation) === "direct") return directRow(conversation);
    const muted = noticesMuted(notices, space.id, conversation.id);
    const unread = muted ? 0 : (conversation.unread_count ?? 0);
    const here = openConversation === conversation.id;
    const row = (
      <NavRow
        key={conversation.id}
        current={here}
        muted={muted}
        className="gap-2.5"
        onClick={(event) => open(conversationPath(space.id, conversation), event)}
      >
        <span className={sidebarMarkSlotClass}>
          <ChannelIcon aria-hidden="true" />
        </span>
        <NavRowLabel bright={unread > 0 || here} className="flex-1">
          {conversationName(conversation, user?.id)}
        </NavRowLabel>
        <CountMark count={unread} label={`${unread} unread`} />
      </NavRow>
    );
    return (
      <SidebarTextChannel
        key={conversation.id}
        spaceId={space.id}
        conversationId={conversation.id}
        threads={spaceThreads}
        openThread={here ? openThreadId : null}
        row={row}
        menu={(channel, threadAction) => (
          <ChannelRowMenu
            spaceId={space.id}
            conversation={conversation}
            threadAction={threadAction}
            onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
          >
            {channel}
          </ChannelRowMenu>
        )}
        onOpenThread={(rootId, event) =>
          open(agentThreadPath(space.id, conversation.id, rootId), event)
        }
      />
    );
  };

  const everyoneMenuRow = (
    <NavRow
      current={everyoneOpen}
      muted={everyoneMuted}
      className="gap-2.5"
      onClick={(event) => open(spaceChatPath(space.id), event)}
    >
      <span className={sidebarMarkSlotClass}>
        <ChannelIcon aria-hidden="true" />
      </span>
      <NavRowLabel bright={everyoneUnread > 0 || everyoneOpen} className="flex-1">
        {space.general_channel_name || "general"}
      </NavRowLabel>
      <CountMark count={everyoneUnread} label={`${everyoneUnread} unread`} />
    </NavRow>
  );

  const everyoneRow = (
    <SidebarTextChannel
      spaceId={space.id}
      conversationId=""
      threads={spaceThreads}
      openThread={everyoneOpen ? openThreadId : null}
      onOpenThread={(rootId, event) => open(agentThreadPath(space.id, "", rootId), event)}
      row={everyoneMenuRow}
      menu={(channel, threadAction) => (
        <ChannelRowMenu spaceId={space.id} threadAction={threadAction}>
          {channel}
        </ChannelRowMenu>
      )}
    />
  );

  if (needsSecondFactor)
    return (
      <ErrorState
        inline
        title={`${space.name} asks for two-factor authentication`}
        line="Turn it on for your account to open this Space."
        action={{
          label: turnOnSecondFactor.label,
          variant: "secondary",
          onClick: turnOnSecondFactor.onSelect,
        }}
      />
    );
  if (error && !conversations.length)
    return (
      <ErrorState
        inline
        title="Channels couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    );

  const defaultGroup = layout.categories.find((group) => group.category.default);
  return (
    <>
      {defaultGroup ? null : everyoneRow}
      {layout.loose.map(conversationRow)}
      <ChannelCategoryList
        spaceId={space.id}
        layout={layout}
        keepShown={[
          openConversation,
          activeVoice?.spaceId === space.id ? activeVoice.channelId : null,
        ]}
        className="flex flex-none flex-col gap-3"
        sectionClassName={chatSectionClass}
        slots={(category) =>
          category.id === defaultGroup?.category.id ? { before: everyoneRow } : {}
        }
        row={conversationRow}
        onCreated={openCreated}
      />
    </>
  );
}

function SidebarHead({ children }: { children: ReactNode }) {
  return (
    <div
      className="-mx-3 flex h-(--ui-header) flex-none items-center gap-1.5 px-3"
      data-misty-window-drag-block="true"
    >
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  );
}

function NoSpace({ onOpen }: { onOpen(view: WorkspaceView): void }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <nav
        className="mt-3 flex flex-none flex-col gap-0.5"
        aria-label="Places"
        data-misty-window-drag-block="true"
      >
        <SidebarPlaces onOpen={onOpen} />
      </nav>
      <div className="mt-1.5 flex-none">
        <SpaceInvitations />
      </div>
    </div>
  );
}

export function SpaceNavigator({ onOpen }: { onOpen(view: WorkspaceView): void }) {
  const accountId = useAgentAccountId();
  const space = useWindowSpace();
  const hasSpaces = useSpacesStore((state) => state.spaces.length > 0);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const { sessionExpired } = useAuth();
  const spacesPending = useSpacesStore((state) => !sessionExpired && state.loading && !state.error);
  const route = useFocusedRoute();
  useEffect(() => {
    void useChatSectionsStore
      .getState()
      .load(accountId)
      .catch(() => undefined);
    const chats = useMistyStore.getState();
    chats.setAccount(accountId);
    void Promise.all([usePersonalAgentsStore.getState().load(accountId), chats.loadConversations()])
      .then(() => placeChatsWithoutSpace())
      .catch(() => undefined);
  }, [accountId]);

  if (ready && !hasSpaces) return <NoSpace onOpen={onOpen} />;

  return (
    <SpaceSidebarLayout
      heading={space ? <SpaceSelector space={space} /> : null}
      places={<SidebarPlaces onOpen={onOpen} />}
    >
      {space ? (
        <SpaceSections space={space} route={route} onOpen={onOpen} />
      ) : spacesPending ? (
        <PaneLoading label="Loading Spaces" inline />
      ) : null}
    </SpaceSidebarLayout>
  );
}

export function SpaceSidebarLayout({
  heading,
  conversationLabel = "Space conversations",
  places,
  children,
}: {
  heading: ReactNode;
  conversationLabel?: string;
  places: ReactNode;
  children: ReactNode;
}) {
  return (
    <>
      <SidebarHead>{heading}</SidebarHead>
      <nav
        className="flex flex-none flex-col gap-0.5"
        aria-label="Places"
        data-misty-window-drag-block="true"
      >
        {places}
      </nav>
      {/* Keep the scroll clip outside the rounded row fills so WebKit clears their edges. */}
      <nav
        className="-mx-3 mt-3 flex min-h-0 flex-1 flex-col gap-2.5 overflow-x-hidden overflow-y-auto px-3 pb-16 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        aria-label={conversationLabel}
        data-misty-window-drag-block="true"
      >
        <SpaceInvitations />
        {children}
      </nav>
      <SpaceSwitcher />
    </>
  );
}
