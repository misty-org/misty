import { useEffect, useMemo, useState } from "react";
import { BellOff, MoreHorizontal, Settings, UserPlus, Users } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  ClosedMark,
  CountMark,
  DropdownMenu,
  DropdownMenuContent,
  ErrorState,
  LargeTitleHeader,
  MenuCheckItem,
  MenuItem,
  MenuTrigger,
  NavGroupHeading,
  NavList,
  NavRow,
  NavRowLabel,
  PaneLoading,
  PresenceFace,
  StackPage,
  VoiceFaces,
  spaceIcons,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { AgentAvatar } from "@/features/agents";
import {
  CallDock,
  joinVoiceChannel,
  useActiveVoiceChannel,
  useCallSpeaking,
} from "@/features/voice";
import {
  ChatAvatar,
  SpaceSettings,
  channelAudience,
  channelLayout,
  conversationName,
  directPeer,
  spaceNavigationName,
  useMemberPicture,
  useSpaceConversations,
  useSpaceEveryoneUnread,
  useSpacesStore,
  useVoicePresence,
  watchVoicePresence,
  type Space,
  type SpaceConversation,
  type SpaceSettingsPage,
} from "@/features/spaces";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { noticesMuted, setMutedWithNotice, useMessageNotices } from "@/shared/lib/message_notices";
import { personInitials } from "@/shared/lib/person_initials";
import { openMobilePlace } from "@/layouts/MobileLayout/mobile_navigation";
import { useSpaceAgent } from "@/layouts/MobileLayout/space_agents";
import { MissingSpace } from "./MissingSpace";

const ChannelIcon = spaceIcons.channel;
const VoiceIcon = spaceIcons.voice;

export function SpaceScreen({ spaceId }: { spaceId: string }) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  if (!space)
    return (
      <StackPage>
        <LargeTitleHeader title="Space" />
        <MissingSpace inline />
      </StackPage>
    );
  return <SpacePage space={space} />;
}

function SpaceMenu({
  space,
  onOpenSettings,
}: {
  space: Space;
  onOpenSettings: (page: SpaceSettingsPage) => void;
}) {
  const muted = useMessageNotices((state) => state.value.muted.includes(space.id));
  return (
    <DropdownMenu>
      <MenuTrigger label={`${spaceNavigationName(space)} actions`} icon={MoreHorizontal} iconOnly />
      <DropdownMenuContent align="end" aria-label={spaceNavigationName(space)}>
        <MenuItem icon={<Users />} label="Members" onSelect={() => onOpenSettings("people")} />
        <MenuItem
          icon={<UserPlus />}
          label="Roles & access"
          onSelect={() => onOpenSettings("roles")}
        />
        <MenuItem
          icon={<Settings />}
          label="Space settings"
          onSelect={() => onOpenSettings("overview")}
        />
        <MenuCheckItem
          icon={<BellOff />}
          label="Mute notifications"
          checked={muted}
          onSelect={() => setMutedWithNotice(space.id, !muted, "this Space")}
        />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function SpacePage({ space }: { space: Space }) {
  const [settingsPage, setSettingsPage] = useState<SpaceSettingsPage | null>(null);
  const { conversations, categories, error, retry } = useSpaceConversations(space.id);
  const layout = useMemo(
    () => channelLayout(conversations, categories),
    [conversations, categories],
  );
  useEffect(() => watchVoicePresence(space.id), [space.id]);
  const name = spaceNavigationName(space);
  const row = (conversation: SpaceConversation) => (
    <ChannelRow key={conversation.id} space={space} conversation={conversation} />
  );
  return (
    <StackPage>
      <LargeTitleHeader
        title={name}
        actions={<SpaceMenu space={space} onOpenSettings={setSettingsPage} />}
      />
      <div className="px-2 pb-2">
        <NavList>
          <NavRow
            tone="page"
            onClick={() =>
              openMobilePlace({ kind: "section", spaceId: space.id, section: "core" }, true)
            }
          >
            <spaceIcons.home aria-hidden="true" />
            <NavRowLabel className="min-w-0 flex-1">Core</NavRowLabel>
          </NavRow>
          <NavRow
            tone="page"
            onClick={() =>
              openMobilePlace({ kind: "section", spaceId: space.id, section: "tasks" }, true)
            }
          >
            <spaceIcons.projects aria-hidden="true" />
            <NavRowLabel className="min-w-0 flex-1">Projects</NavRowLabel>
          </NavRow>
          <NavRow
            tone="page"
            onClick={() =>
              openMobilePlace({ kind: "section", spaceId: space.id, section: "artifacts" }, true)
            }
          >
            <spaceIcons.artifacts aria-hidden="true" />
            <NavRowLabel className="min-w-0 flex-1">Library</NavRowLabel>
          </NavRow>
        </NavList>
      </div>
      {error && !conversations.length ? (
        <ErrorState
          inline
          title="Channels couldn’t load"
          line={error}
          action={{ label: "Try again", variant: "secondary", onClick: retry }}
        />
      ) : !conversations.length && !categories.length ? (
        <PaneLoading label="Loading channels" inline />
      ) : (
        <nav aria-label={`${name} channels`} className="flex flex-col gap-3 px-2 pb-4">
          {layout.loose.length ? <NavList>{layout.loose.map(row)}</NavList> : null}
          {layout.categories.map((group) =>
            group.channels.length || group.category.default ? (
              <section key={group.category.id} aria-label={group.category.name}>
                <NavGroupHeading name={group.category.name} tone="page" />
                <NavList>
                  {group.category.default ? <EveryoneRow space={space} /> : null}
                  {group.channels.map(row)}
                </NavList>
              </section>
            ) : null,
          )}
        </nav>
      )}
      <div className="px-2 pb-4">
        <CallDock />
      </div>
      <SpaceSettings space={space} page={settingsPage} onClose={() => setSettingsPage(null)} />
    </StackPage>
  );
}

function EveryoneRow({ space }: { space: Space }) {
  const notices = useMessageNotices((state) => state.value);
  const muted = noticesMuted(notices, space.id, "");
  const count = useSpaceEveryoneUnread(space.id);
  const unread = muted ? 0 : count;
  return (
    <NavRow
      tone="page"
      muted={muted}
      onClick={() => openMobilePlace({ kind: "channel", spaceId: space.id, conversationId: "" })}
    >
      <ChannelIcon aria-hidden="true" />
      <NavRowLabel bright={unread > 0} className="min-w-0 flex-1">
        everyone
      </NavRowLabel>
      <CountMark count={unread} label={`${unread} unread`} />
    </NavRow>
  );
}

function ChannelRow({ space, conversation }: { space: Space; conversation: SpaceConversation }) {
  if (conversation.kind === "voice") return <VoiceRow space={space} conversation={conversation} />;
  if (conversation.kind === "agent") return <AgentRow space={space} conversation={conversation} />;
  if (channelAudience(conversation) === "direct")
    return <DirectRow space={space} conversation={conversation} />;
  return <GroupRow space={space} conversation={conversation} />;
}

function useRowMuted(spaceId: string, conversationId: string) {
  return useMessageNotices((state) => noticesMuted(state.value, spaceId, conversationId));
}

function openChannel(space: Space, conversation: SpaceConversation) {
  openMobilePlace({ kind: "channel", spaceId: space.id, conversationId: conversation.id });
}

function GroupRow({ space, conversation }: { space: Space; conversation: SpaceConversation }) {
  const { user } = useAuth();
  const muted = useRowMuted(space.id, conversation.id);
  const unread = muted ? 0 : (conversation.unread_count ?? 0);
  return (
    <NavRow tone="page" muted={muted} onClick={() => openChannel(space, conversation)}>
      <ChannelIcon aria-hidden="true" />
      <NavRowLabel bright={unread > 0} className="min-w-0 flex-1">
        {conversationName(conversation, user?.id)}
      </NavRowLabel>
      <CountMark count={unread} label={`${unread} unread`} />
    </NavRow>
  );
}

function DirectRow({ space, conversation }: { space: Space; conversation: SpaceConversation }) {
  const { user } = useAuth();
  const muted = useRowMuted(space.id, conversation.id);
  const peer = directPeer(conversation, user?.id);
  const peerId = peer?.user_id ?? conversation.left_user_id ?? "";
  const member = useSpacesStore((state) =>
    state.membersBySpace[space.id]?.find((item) => item.user_id === peerId),
  );
  const presence = useAccountPresence((state) => state.byUser[peerId]);
  const picture = useMemberPicture(peerId, member?.avatar_version ?? 0);
  const name = conversationName(conversation, user?.id);
  const left = Boolean(conversation.left_at);
  const unread = muted ? 0 : (conversation.unread_count ?? 0);
  const face = (
    <ChatAvatar
      id={peerId || conversation.id}
      name={name}
      size="xs"
      src={picture ?? undefined}
      outline={avatarOutline(member?.avatar_decoration)}
    />
  );
  return (
    <NavRow face tone="page" muted={muted || left} onClick={() => openChannel(space, conversation)}>
      {left ? (
        face
      ) : (
        <PresenceFace presence={presence ?? "offline"} face="xs">
          {face}
        </PresenceFace>
      )}
      <NavRowLabel bright={!left && unread > 0} className="min-w-0 flex-1">
        {name}
      </NavRowLabel>
      <CountMark count={unread} label={`${unread} unread`} />
    </NavRow>
  );
}

function AgentRow({ space, conversation }: { space: Space; conversation: SpaceConversation }) {
  const { agent } = useSpaceAgent(space.id, conversation.agent_id);
  const single = channelAudience(conversation) === "single";
  return (
    <NavRow face tone="page" onClick={() => openChannel(space, conversation)}>
      <AgentAvatar agent={agent} face />
      <NavRowLabel className="min-w-0">{conversation.title}</NavRowLabel>
      {single ? <ClosedMark label="Only you" /> : null}
    </NavRow>
  );
}

function VoiceRow({ space, conversation }: { space: Space; conversation: SpaceConversation }) {
  const { user } = useAuth();
  const muted = useRowMuted(space.id, conversation.id);
  const inVoice = useVoicePresence((state) => state.bySpace[space.id]);
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const active = useActiveVoiceChannel();
  const speaking = useCallSpeaking();
  const here = active?.spaceId === space.id && active.channelId === conversation.id;
  const people = inVoice?.[conversation.id] ?? [];
  return (
    <NavRow
      tone="page"
      current={here}
      muted={muted}
      onClick={() => {
        if (user?.id && !here)
          void joinVoiceChannel(
            { spaceId: space.id, channelId: conversation.id, name: conversation.title },
            user.id,
          );
        openMobilePlace(
          { kind: "section", spaceId: space.id, section: "voice", itemId: conversation.id },
          true,
        );
      }}
    >
      <VoiceIcon aria-hidden="true" />
      <NavRowLabel bright={here} className="min-w-0 flex-1">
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
  );
}
