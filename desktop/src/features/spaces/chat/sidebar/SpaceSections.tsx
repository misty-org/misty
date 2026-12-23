import { useEffect, useMemo } from "react";
import { useAuth } from "@/features/account";
import { voicePath } from "@/shared/lib/voice_path";
import { voiceActivity } from "@/features/spaces/calls_port";
import { personInitials } from "@/shared/lib/person_initials";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import type { Space, SpaceConversation } from "@/features/spaces";
import {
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
import { isPrivateAudience } from "@/features/spaces/api/channel_audience";
import { spaceThreadPath } from "@/features/spaces/chat/chat_route";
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
    () => conversations.filter((conversation) => !isPrivateAudience(conversation)),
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
        : conversationPath(space.id, created),
    );
  const notices = useMessageNotices((state) => state.value);
  const everyoneMuted = noticesMuted(notices, space.id, "");
  const everyoneCount = useSpaceEveryoneUnread(space.id);
  const everyoneUnread = everyoneMuted ? 0 : everyoneCount;
  const everyoneOpen = inChat && !openConversation;
  useEffect(() => watchVoicePresence(space.id), [space.id]);
  const inVoice = useVoicePresence((state) => state.bySpace[space.id]);
  const activeVoice = voiceActivity.get().useActiveVoiceChannel();
  const speaking = voiceActivity.get().useCallSpeaking();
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

  const renderChannel = (
    conversation: (typeof conversations)[number],
    threads: typeof spaceThreads,
  ) => {
    if (conversation.kind === "voice") return voiceRow(conversation);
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
        conversationId={conversation.id}
        threads={threads}
        openThread={here ? openThreadId : null}
        row={
          <ChannelRowMenu
            spaceId={space.id}
            conversation={conversation}
            onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
          >
            {row}
          </ChannelRowMenu>
        }
        onOpenThread={(rootId, event) =>
          open(spaceThreadPath(space.id, conversation.id, rootId), event)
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
      conversationId=""
      threads={spaceThreads}
      openThread={everyoneOpen ? openThreadId : null}
      onOpenThread={(rootId, event) => open(spaceThreadPath(space.id, "", rootId), event)}
      row={<ChannelRowMenu spaceId={space.id}>{everyoneMenuRow}</ChannelRowMenu>}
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
