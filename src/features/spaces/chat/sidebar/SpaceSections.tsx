import { useEffect, useMemo } from "react";
import { Users } from "lucide-react";
import { useAuth } from "@/features/account";
import { agentThreadPath } from "@/features/agents";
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
  useSpacesStore,
  useSpaceConversations,
  turnOnSecondFactor,
  useBlockedBySecondFactor,
  useSpaceThreads,
  useVoicePresence,
  watchVoicePresence,
} from "@/features/spaces";
import {
  Avatar,
  AvatarFallback,
  CountMark,
  ErrorState,
  NavRow,
  NavRowLabel,
  spaceIcons,
  VoiceFaces,
} from "@misty/ui";
import { SidebarTextChannel } from "./SidebarTextChannel";
import { SidebarDirectChannel } from "./SidebarDirectChannel";
import { chatSectionClass, sidebarMarkSlotClass } from "./styles";

const ChannelIcon = spaceIcons.channel;
const VoiceIcon = spaceIcons.voice;

export function SpaceSections({
  space,
  route,
  open,
}: {
  space: Space;
  route: string;
  open(path: string, event?: React.MouseEvent): void;
}) {
  const { user } = useAuth();
  const { conversations, categories, error, retry } = useSpaceConversations(space.id);
  const needsSecondFactor = useBlockedBySecondFactor(
    space.id,
    Boolean(error) && !conversations.length,
    retry,
  );
  const visibleConversations = useMemo(
    () => conversations.filter((conversation) => conversation.kind !== "agent"),
    [conversations],
  );
  const layout = useMemo(
    () => channelLayout(visibleConversations, categories),
    [visibleConversations, categories],
  );
  const [path, query = ""] = route.split("?");
  const inChat = path.includes("/social/misty");
  const openConversation = inChat ? new URLSearchParams(query).get("conversation") : null;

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
  const openThreadId = inChat ? new URLSearchParams(query).get("thread") : null;
  const voiceRow = (conversation: (typeof conversations)[number]) => {
    const here = path === voicePath(space.id, conversation.id);
    const connected =
      activeVoice?.spaceId === space.id && activeVoice.channelId === conversation.id;
    const people = inVoice?.[conversation.id] ?? [];
    const openVoice = (event: React.MouseEvent) => {
      open(voicePath(space.id, conversation.id), event);
    };
    return (
      <div key={conversation.id}>
        <ChannelRowMenu
          spaceId={space.id}
          conversation={conversation}
          onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
        >
          <NavRow
            current={here}
            muted={noticesMuted(notices, space.id, conversation.id)}
            className="gap-(--ui-row-gap)"
            onClick={openVoice}
          >
            <span className={sidebarMarkSlotClass}>
              <VoiceIcon aria-hidden="true" />
            </span>
            <NavRowLabel bright={here || connected} className="flex-1">
              {conversation.title}
            </NavRowLabel>
            <VoiceFaces
              people={people.map((userId) => {
                const member = members?.find((candidate) => candidate.user_id === userId);
                const name = member?.name ?? "Someone";
                return {
                  name,
                  speaking: connected && speaking.includes(userId),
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

  const renderChannel = (
    conversation: (typeof conversations)[number],
    threads: typeof spaceThreads,
  ) => {
    if (conversation.kind === "voice") return voiceRow(conversation);
    if (conversation.kind === "agent") return null;
    if (channelAudience(conversation) === "direct") return directRow(conversation);
    const muted = noticesMuted(notices, space.id, conversation.id);
    const unread = muted ? 0 : (conversation.unread_count ?? 0);
    const here = openConversation === conversation.id;
    const row = (
      <NavRow
        key={conversation.id}
        current={here}
        muted={muted}
        className="gap-(--ui-row-gap)"
        onClick={(event) => open(conversationPath(space.id, conversation), event)}
      >
        <span className={sidebarMarkSlotClass}>
          {channelAudience(conversation) === "group" ? (
            <Users aria-hidden="true" />
          ) : (
            <ChannelIcon aria-hidden="true" />
          )}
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
        threads={threads}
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

  const conversationRow = (channel: SpaceConversation) => renderChannel(channel, spaceThreads);
  const everyoneMenuRow = (
    <NavRow
      current={everyoneOpen}
      muted={everyoneMuted}
      className="gap-(--ui-row-gap)"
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
  const channelError =
    error && !conversations.length ? (
      <ErrorState
        inline
        title="Channels couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    ) : null;

  if (channelError) return channelError;
  const defaultGroup = layout.categories.find((group) => group.category.default);
  const focusedVoice = conversations.find(
    (c) => c.kind === "voice" && path === voicePath(space.id, c.id),
  );
  const keepShown = [
    openConversation,
    focusedVoice?.id,
    activeVoice?.spaceId === space.id ? activeVoice.channelId : null,
  ];
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-x-hidden overflow-y-auto px-2 pt-1 pb-4 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
      {defaultGroup ? null : everyoneRow}
      {layout.loose.map(conversationRow)}
      <ChannelCategoryList
        spaceId={space.id}
        layout={layout}
        keepShown={keepShown}
        className="flex flex-none flex-col gap-3"
        sectionClassName={chatSectionClass}
        slots={(category) =>
          category.id === defaultGroup?.category.id
            ? { before: everyoneRow, keepBefore: everyoneOpen }
            : {}
        }
        row={conversationRow}
        onCreated={openCreated}
      />
    </div>
  );
}
