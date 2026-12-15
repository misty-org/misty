import { useEffect, useState } from "react";
import {
  Avatar,
  AvatarFallback,
  ClosedMark,
  CountMark,
  DisclosureButton,
  NavBranch,
  NavRow,
  NavRowLabel,
  PresenceFace,
  StateMark,
  VoiceFaces,
  spaceIcons,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { AgentAvatar } from "@/features/agents";
import { VoiceLobbySheet, useActiveVoiceChannel, useCallSpeaking } from "@/features/voice";
import {
  ChatAvatar,
  SidebarTextThreads,
  channelAudience,
  conversationName,
  directPeer,
  spaceRequest,
  useMemberPicture,
  useSpaceEveryoneUnread,
  useSpacesStore,
  useVoicePresence,
  type Space,
  type SpaceConversation,
  type SpaceThread,
} from "@/features/spaces";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import { personInitials } from "@/shared/lib/person_initials";
import { openMobilePlace } from "@/mobile/shell/mobile_navigation";
import { useSpaceAgent } from "@/mobile/shell/space_agents";
import { ChannelRowContainer } from "./SpaceChannelRowMenu";

const ChannelIcon = spaceIcons.channel;
const VoiceIcon = spaceIcons.voice;
const firstThreads = 5;

type AgentThreadSummary = {
  id: string;
  main: boolean;
  open: boolean;
  title?: string;
  last_seq: number;
  read_seq: number;
  lease_user_id?: string | null;
  updated_at: string;
};

function useAgentChannelThreadList(spaceId: string, conversation: SpaceConversation) {
  const [threads, setThreads] = useState<AgentThreadSummary[]>([]);
  const readable = Boolean(conversation.readable);
  const reachable = readable && Boolean(conversation.agent_id || conversation.agent_unavailable);

  useEffect(() => {
    if (!reachable) return;
    let active = true;
    const path = `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversation.id)}/agent-threads`;
    void spaceRequest<{ threads?: AgentThreadSummary[] }>(path)
      .then((result) => {
        if (active && Array.isArray(result?.threads)) setThreads(result.threads);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [reachable, spaceId, conversation.id]);

  return {
    threads: threads
      .filter((item) => !item.main)
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at)),
    working: threads.some((item) => Boolean(item.lease_user_id)),
    unread: threads.some((item) => item.last_seq > item.read_seq),
  };
}

function useRowMuted(spaceId: string, conversationId: string) {
  return useMessageNotices((state) => noticesMuted(state.value, spaceId, conversationId));
}

function openChannel(space: Space, conversation: SpaceConversation) {
  openMobilePlace({ kind: "channel", spaceId: space.id, conversationId: conversation.id }, true);
}

export function EveryoneRow({ space, threads }: { space: Space; threads: SpaceThread[] }) {
  const notices = useMessageNotices((state) => state.value);
  const muted = noticesMuted(notices, space.id, "");
  const count = useSpaceEveryoneUnread(space.id);
  const unread = muted ? 0 : count;
  return (
    <div>
      <NavRow
        tone="page"
        muted={muted}
        onClick={() =>
          openMobilePlace({ kind: "channel", spaceId: space.id, conversationId: "" }, true)
        }
      >
        <ChannelIcon aria-hidden="true" />
        <NavRowLabel bright={unread > 0} className="min-w-0 flex-1">
          {space.general_channel_name || "general"}
        </NavRowLabel>
        <CountMark count={unread} label={`${unread} unread`} />
      </NavRow>
      <SidebarTextThreads
        threads={threads}
        conversationId=""
        openThread={null}
        onOpenThread={(rootId) =>
          openMobilePlace(
            { kind: "channel", spaceId: space.id, conversationId: "", threadId: rootId },
            true,
          )
        }
      />
    </div>
  );
}

export function ChannelRow({
  space,
  conversation,
  threads,
}: {
  space: Space;
  conversation: SpaceConversation;
  threads: SpaceThread[];
}) {
  if (conversation.kind === "voice") return <VoiceRow space={space} conversation={conversation} />;
  if (conversation.kind === "agent") return <AgentRow space={space} conversation={conversation} />;
  if (channelAudience(conversation) === "direct")
    return <DirectRow space={space} conversation={conversation} />;
  return <GroupRow space={space} conversation={conversation} threads={threads} />;
}

function GroupRow({
  space,
  conversation,
  threads,
}: {
  space: Space;
  conversation: SpaceConversation;
  threads: SpaceThread[];
}) {
  const { user } = useAuth();
  const muted = useRowMuted(space.id, conversation.id);
  const unread = muted ? 0 : (conversation.unread_count ?? 0);
  return (
    <div>
      <ChannelRowContainer space={space} conversation={conversation}>
        <NavRow tone="page" muted={muted} onClick={() => openChannel(space, conversation)}>
          <ChannelIcon aria-hidden="true" />
          <NavRowLabel bright={unread > 0} className="min-w-0 flex-1">
            {conversationName(conversation, user?.id)}
          </NavRowLabel>
          <CountMark count={unread} label={`${unread} unread`} />
        </NavRow>
      </ChannelRowContainer>
      <SidebarTextThreads
        threads={threads}
        conversationId={conversation.id}
        openThread={null}
        onOpenThread={(rootId) =>
          openMobilePlace(
            {
              kind: "channel",
              spaceId: space.id,
              conversationId: conversation.id,
              threadId: rootId,
            },
            true,
          )
        }
      />
    </div>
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
  const picture = useMemberPicture(peerId, member?.avatar_version ?? 0, member?.portrait_slot);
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
    <ChannelRowContainer space={space} conversation={conversation}>
      <NavRow
        face
        tone="page"
        muted={muted || left}
        onClick={() => openChannel(space, conversation)}
      >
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
    </ChannelRowContainer>
  );
}

function AgentRow({ space, conversation }: { space: Space; conversation: SpaceConversation }) {
  const { agent } = useSpaceAgent(space.id, conversation.agent_id);
  const single = channelAudience(conversation) === "single";
  const agentThreads = useAgentChannelThreadList(space.id, conversation);
  const [showAll, setShowAll] = useState(false);
  const shown = showAll ? agentThreads.threads : agentThreads.threads.slice(0, firstThreads);

  return (
    <div>
      <ChannelRowContainer space={space} conversation={conversation}>
        <NavRow face tone="page" onClick={() => openChannel(space, conversation)}>
          <AgentAvatar agent={agent} face />
          <NavRowLabel className="min-w-0">{conversation.title}</NavRowLabel>
          {single ? <ClosedMark label="Only you" /> : null}
          <span className="flex-1" />
          {agentThreads.working ? (
            <StateMark kind="working" label="Working" />
          ) : agentThreads.unread ? (
            <StateMark kind="results" />
          ) : null}
        </NavRow>
      </ChannelRowContainer>
      {shown.length > 0 ? (
        <NavBranch under="face">
          {shown.map((thread) => {
            const unread = thread.last_seq > thread.read_seq;
            return (
              <NavRow
                key={thread.id}
                nested="face"
                tone="page"
                className="text-meta"
                onClick={() =>
                  openMobilePlace(
                    {
                      kind: "channel",
                      spaceId: space.id,
                      conversationId: conversation.id,
                      threadId: thread.id,
                    },
                    true,
                  )
                }
              >
                <NavRowLabel bright={unread} className="min-w-0 text-meta">
                  {thread.title?.trim() || "Thread"}
                </NavRowLabel>
                {thread.open ? null : <ClosedMark />}
                <span className="flex-1" />
                {thread.lease_user_id ? (
                  <StateMark kind="working" label="Working" />
                ) : unread ? (
                  <StateMark kind="results" />
                ) : null}
              </NavRow>
            );
          })}
          {agentThreads.threads.length > firstThreads ? (
            <div className="pl-10">
              <DisclosureButton open={showAll} onClick={() => setShowAll((value) => !value)}>
                {showAll ? "Show fewer" : "Show all"}
              </DisclosureButton>
            </div>
          ) : null}
        </NavBranch>
      ) : null}
    </div>
  );
}

function VoiceRow({ space, conversation }: { space: Space; conversation: SpaceConversation }) {
  const muted = useRowMuted(space.id, conversation.id);
  const inVoice = useVoicePresence((state) => state.bySpace[space.id]);
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const active = useActiveVoiceChannel();
  const speaking = useCallSpeaking();
  const here = active?.spaceId === space.id && active.channelId === conversation.id;
  const people = inVoice?.[conversation.id] ?? [];
  const [lobbyOpen, setLobbyOpen] = useState(false);
  const openPage = () =>
    openMobilePlace(
      { kind: "section", spaceId: space.id, section: "voice", itemId: conversation.id },
      true,
    );
  return (
    <>
      <ChannelRowContainer space={space} conversation={conversation}>
        <NavRow
          tone="page"
          current={here}
          muted={muted}
          onClick={() => (here ? openPage() : setLobbyOpen(true))}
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
      </ChannelRowContainer>
      <VoiceLobbySheet
        channel={{ spaceId: space.id, channelId: conversation.id, name: conversation.title }}
        open={lobbyOpen}
        onOpenChange={setLobbyOpen}
        onJoined={openPage}
      />
    </>
  );
}
