import { Search } from "lucide-react";
import { useEffect, useMemo } from "react";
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
import {
  joinVoiceChannel,
  useActiveVoiceChannel,
  useCallSpeaking,
  voicePath,
} from "@/features/direct";
import { personInitials } from "@/shared/lib/person_initials";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import type { Space, SpaceConversation } from "@/features/spaces";
import {
  ChannelRowMenu,
  conversationName,
  conversationPath,
  GlobalCreateSpaceDialog,
  spaceChatPath,
  useSpaceEveryoneUnread,
  channelLayout,
  ChannelCategoryList,
  SpaceSelector,
  useSpacesStore,
  useSpaceConversations,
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
import { SidebarPlaces } from "./SidebarPlaces";
import {
  SpacePictureMark,
  SpaceSwitchItems,
  SpaceSwitcher,
  useOtherSpacesMark,
} from "./SpaceSwitcher";
import { SpaceInvitations } from "./SpaceInvitations";
import { SidebarRow as Row } from "./SidebarRow";
import { chatSectionClass, sidebarMarkSlotClass } from "./styles";
import { useSearchDialog } from "./search/search_store";
import { openWorkspaceRoute } from "./space_navigation";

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
  const layout = useMemo(
    () => channelLayout(conversations, categories),
    [conversations, categories],
  );
  const [path, query = ""] = route.split("?");
  const inChat = path.includes("/social/misty");
  const openConversation = inChat ? new URLSearchParams(query).get("conversation") : null;
  const open = (target: string) => openWorkspaceRoute(target, onOpen);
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
  const agents = usePersonalAgentsStore((state) => state.agents);
  const agentPlace: SidebarAgentPlace = {
    conversation: openConversation,
    thread: inChat ? new URLSearchParams(query).get("thread") : null,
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
        menu={(row) => (
          <ChannelRowMenu
            spaceId={space.id}
            conversation={conversation}
            onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
          >
            {row}
          </ChannelRowMenu>
        )}
        onOpen={(threadId) => open(agentThreadPath(space.id, conversation.id, threadId))}
        onOpenClosed={() => open(conversationPath(space.id, conversation))}
      />
    );
  };

  const voiceRow = (conversation: (typeof conversations)[number]) => {
    const here = activeVoice?.spaceId === space.id && activeVoice.channelId === conversation.id;
    const people = inVoice?.[conversation.id] ?? [];
    const join = () => {
      open(voicePath(space.id, conversation.id));
      if (user?.id && !here)
        void joinVoiceChannel(
          { spaceId: space.id, channelId: conversation.id, name: conversation.title },
          user.id,
        );
    };
    return (
      <div key={conversation.id}>
        <ChannelRowMenu spaceId={space.id} conversation={conversation} onDeleted={() => undefined}>
          <NavRow
            current={here}
            muted={noticesMuted(notices, space.id, conversation.id)}
            onClick={join}
          >
            <span className={sidebarMarkSlotClass} data-glyphs="large">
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

  const conversationRow = (conversation: (typeof conversations)[number]) => {
    if (conversation.kind === "voice") return voiceRow(conversation);
    if (conversation.kind === "agent") return agentRow(conversation);
    const muted = noticesMuted(notices, space.id, conversation.id);
    const unread = muted ? 0 : (conversation.unread_count ?? 0);
    const here = openConversation === conversation.id;
    const row = (
      <NavRow
        key={conversation.id}
        current={here}
        muted={muted}
        onClick={() => open(conversationPath(space.id, conversation))}
      >
        <span className={sidebarMarkSlotClass} data-glyphs="large">
          <ChannelIcon aria-hidden="true" />
        </span>
        <NavRowLabel bright={unread > 0} className="flex-1">
          {conversationName(conversation, user?.id)}
        </NavRowLabel>
        <CountMark count={unread} label={`${unread} unread`} />
      </NavRow>
    );
    return (
      <ChannelRowMenu
        key={conversation.id}
        spaceId={space.id}
        conversation={conversation}
        onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
      >
        {row}
      </ChannelRowMenu>
    );
  };

  const everyoneRow = (
    <ChannelRowMenu spaceId={space.id}>
      <NavRow
        current={everyoneOpen}
        muted={everyoneMuted}
        onClick={() => open(spaceChatPath(space.id))}
      >
        <span className={sidebarMarkSlotClass} data-glyphs="large">
          <ChannelIcon aria-hidden="true" />
        </span>
        <NavRowLabel bright={everyoneUnread > 0} className="flex-1">
          everyone
        </NavRowLabel>
        <CountMark count={everyoneUnread} label={`${everyoneUnread} unread`} />
      </NavRow>
    </ChannelRowMenu>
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

  return (
    <ChannelCategoryList
      spaceId={space.id}
      layout={layout}
      keepShown={[
        openConversation,
        activeVoice?.spaceId === space.id ? activeVoice.channelId : null,
      ]}
      className="flex flex-none flex-col gap-2"
      sectionClassName={chatSectionClass}
      slots={(category) => (category.default ? { before: everyoneRow } : {})}
      row={conversationRow}
      onCreated={openCreated}
    />
  );
}

function SearchRow() {
  return (
    <Row
      label="Search"
      icon={<Search aria-hidden="true" />}
      command="workspace.new_tab"
      onOpen={() => useSearchDialog.getState().setOpen(true)}
    />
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
        <SearchRow />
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
  const othersMark = useOtherSpacesMark();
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
    <>
      <div className="mt-3 flex flex-none flex-col" data-misty-window-drag-block="true">
        {space ? (
          <GlobalCreateSpaceDialog>
            {(create) => (
              <SpaceSelector
                space={space}
                spaces={<SpaceSwitchItems onCreate={create} />}
                pictureMark={<SpacePictureMark mark={othersMark} />}
              />
            )}
          </GlobalCreateSpaceDialog>
        ) : null}
      </div>
      <nav
        className="mt-1.5 flex flex-none flex-col gap-0.5"
        aria-label="Places"
        data-misty-window-drag-block="true"
      >
        <SearchRow />
        <SidebarPlaces onOpen={onOpen} />
      </nav>
      <nav
        className="mt-2 flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        aria-label="Space conversations"
        data-misty-window-drag-block="true"
      >
        {space ? (
          <>
            <SpaceInvitations />
            <SpaceSections space={space} route={route} onOpen={onOpen} />
          </>
        ) : spacesPending ? (
          <PaneLoading label="Loading Spaces" inline />
        ) : null}
      </nav>
      <SpaceSwitcher />
    </>
  );
}
