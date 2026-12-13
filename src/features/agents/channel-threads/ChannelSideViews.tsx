import { useEffect, useMemo, useState } from "react";
import { Pin, Plus } from "lucide-react";
import {
  ChannelMessage,
  ChannelMessageText,
  ClosedMark,
  EmptyState,
  ErrorState,
  IconButton,
  ListRow,
  MemberList,
  PaneLoading,
  PinnedMessageCard,
  PinnedMessageList,
  notify,
  type FramedPageColumn,
  type RowState,
} from "@misty/ui";
import {
  spaceChatParts,
  useMemberPicture,
} from "@/features/agents/spaces-gateway/space_chat_parts";
import {
  useSpaceInfo,
  type SpaceChannelInfo,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { closeChannelView, jumpToThreadMessage, type ChannelView } from "./channel_view";
import { threadAPI } from "./thread_api";
import { threadTitleOf } from "./thread_actions";
import { loadChannel, refreshPins, useThreadStore } from "./thread_store";
import type { AgentThreadRow, OpenedMessage, ThreadPlace } from "./thread_types";

const unreadable = "This message couldn't be opened on this computer.";
const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));
const stampFormat = new Intl.DateTimeFormat(undefined, {
  month: "numeric",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
const timeFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const dateFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

function formatPinTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const now = new Date();
  if (
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate()
  )
    return timeFormat.format(date);
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (
    date.getFullYear() === yesterday.getFullYear() &&
    date.getMonth() === yesterday.getMonth() &&
    date.getDate() === yesterday.getDate()
  )
    return "Yesterday";
  return dateFormat.format(date);
}

export const threadUnread = (thread: AgentThreadRow) => thread.last_seq > thread.read_seq;

export interface ChannelPeople {
  me: string;
  nameOf(userId: string | null | undefined): string;
  versionOf(userId: string): number | undefined;
}

function textOf(message: OpenedMessage): string {
  if (message.failed) return unreadable;
  if (message.row.kind === "person" || message.row.kind === "report") return message.text ?? "";
  return message.turn?.message.content ?? "";
}

function PersonFace({
  userId,
  name,
  version,
  size = "lg",
}: {
  userId: string;
  name: string;
  version?: number;
  size?: "xs" | "sm" | "default" | "lg";
}) {
  const picture = useMemberPicture(userId, version);
  const { ChatAvatar } = spaceChatParts.get();
  return <ChatAvatar id={userId} name={name} size={size} src={picture ?? undefined} />;
}

function ThreadMessage({
  message,
  agent,
  people,
  tools,
  onOpen,
  children,
}: {
  message: OpenedMessage;
  agent: AgentProfile;
  people: ChannelPeople;
  tools?: React.ReactNode;
  onOpen?(): void;
  children: React.ReactNode;
}) {
  const person = message.row.kind === "person";
  const name = person ? people.nameOf(message.row.sender_user_id) : agent.name;
  return (
    <ChannelMessage
      {...(onOpen
        ? {
            role: "button",
            tabIndex: 0,
            className: "cursor-pointer",
            onClick: onOpen,
            onKeyDown: (event: React.KeyboardEvent) => {
              if (event.key === "Enter") onOpen();
            },
          }
        : {})}
      name={name}
      avatar={
        person ? (
          <PersonFace
            userId={message.row.sender_user_id}
            name={name}
            version={people.versionOf(message.row.sender_user_id)}
          />
        ) : (
          <AgentAvatar agent={agent} face size="lg" />
        )
      }
      time={stampFormat.format(new Date(message.row.created_at))}
      dateTime={message.row.created_at}
      tools={tools}
    >
      <ChannelMessageText>{children}</ChannelMessageText>
    </ChannelMessage>
  );
}

function threadState(thread: AgentThreadRow): RowState {
  if (thread.lease_user_id) return { kind: "working" };
  if (threadUnread(thread)) return { kind: "results" };
  return { kind: "time", at: thread.updated_at };
}

function AgentThreadsList({
  channelId,
  openThreadId,
  onOpen,
  onNewThread,
}: {
  channelId: string;
  openThreadId: string;
  onOpen(threadId: string): void;
  onNewThread?(): void;
}) {
  const entry = useThreadStore((state) => state.channels[channelId]);
  const threads = useMemo(
    () =>
      (entry?.threads ?? [])
        .filter((thread) => !thread.main)
        .sort((a, b) => b.updated_at.localeCompare(a.updated_at)),
    [entry?.threads],
  );
  if (!entry?.loaded) return <PaneLoading label="Threads" />;
  if (entry.error && !threads.length)
    return (
      <ErrorState
        title="Threads couldn’t load"
        line={entry.error}
        action={{ label: "Try again", onClick: () => void loadChannel(entry.place) }}
      />
    );
  if (!threads.length)
    return (
      <EmptyState
        title="No threads yet"
        action={onNewThread ? { label: "New thread", onClick: onNewThread } : undefined}
      />
    );
  return (
    <section aria-label="Threads" className="min-h-0 flex-1 overflow-y-auto p-2">
      {threads.map((thread) => (
        <ListRow
          key={thread.id}
          label={threadTitleOf(entry.titles[thread.id], thread.main)}
          badge={thread.open ? undefined : <ClosedMark />}
          selected={thread.id === openThreadId}
          state={threadState(thread)}
          onOpen={() => onOpen(thread.id)}
        />
      ))}
    </section>
  );
}

function AgentPinnedList({
  place,
  agent,
  people,
  canPin,
}: {
  place: ThreadPlace;
  agent: AgentProfile;
  people: ChannelPeople;
  canPin: boolean;
}) {
  const entry = useThreadStore((state) => state.threads[place.threadId]);
  const loaded = Boolean(entry);
  useEffect(() => {
    if (loaded) void refreshPins(place).catch(() => undefined);
  }, [place, loaded]);
  if (!entry?.pinsLoaded) return <PaneLoading label="Pinned messages" />;
  if (!entry.pinned.length)
    return (
      <EmptyState
        icon={Pin}
        title="No pinned messages"
        line="Pin important decisions, links, or checklists from this channel to keep them easy to find."
        explain
      />
    );
  const unpin = (message: OpenedMessage) =>
    void threadAPI
      .pin(place.spaceId, place.channelId, place.threadId, message.row.id, false)
      .then(() => refreshPins(place))
      .catch((reason: unknown) => notify({ message: errorText(reason), tone: "error" }));
  return (
    <PinnedMessageList>
      {entry.pinned.map(({ message }) => {
        const person = message.row.kind === "person";
        const name = person ? people.nameOf(message.row.sender_user_id) : agent.name;
        return (
          <PinnedMessageCard
            key={message.row.id}
            name={name}
            avatar={
              person ? (
                <PersonFace
                  userId={message.row.sender_user_id}
                  name={name}
                  version={people.versionOf(message.row.sender_user_id)}
                  size="xs"
                />
              ) : (
                <AgentAvatar agent={agent} face size="xs" />
              )
            }
            time={formatPinTime(message.row.created_at)}
            dateTime={message.row.created_at}
            onJump={() => void jumpToThreadMessage(place, message.row.seq, message.nonce)}
            onUnpin={canPin ? () => unpin(message) : undefined}
          >
            {textOf(message)}
          </PinnedMessageCard>
        );
      })}
    </PinnedMessageList>
  );
}

function AgentChannelMembers({
  spaceId,
  channel,
  projectId,
  me,
}: {
  spaceId: string;
  channel: SpaceChannelInfo;
  projectId: string;
  me: string;
}) {
  const space = useSpaceInfo(spaceId);
  const [readers, setReaders] = useState<{ key: string; ids: Set<string> } | null>(null);
  const key = `${spaceId}:${projectId}`;
  useEffect(() => {
    let live = true;
    void threadAPI
      .projectMembers(spaceId, projectId)
      .then((answer) => {
        if (live) setReaders({ key, ids: new Set(answer.members.map((member) => member.user_id)) });
      })
      .catch(() => {
        if (live) setReaders({ key, ids: new Set() });
      });
    return () => {
      live = false;
    };
  }, [key, spaceId, projectId]);
  const project = readers?.key === key ? readers.ids : null;
  if (!space || !project) return <MemberList label="Members" loading />;
  const { ChatMemberList } = spaceChatParts.get();
  const channelReaders = new Set(channel.participants.map((person) => person.user_id));
  return (
    <ChatMemberList
      space={space}
      spaceId={spaceId}
      currentUserId={me}
      visibleTo={(member) =>
        project.has(member.user_id) && (!channelReaders.size || channelReaders.has(member.user_id))
      }
    />
  );
}

export function useChannelColumn({
  view,
  spaceId,
  channel,
  projectId,
  place,
  agent,
  people,
  canPin,
  onOpenThread,
  onNewThread,
}: {
  view: ChannelView | null;
  spaceId: string;
  channel: SpaceChannelInfo;
  projectId: string;
  place?: ThreadPlace;
  agent?: AgentProfile;
  people: ChannelPeople;
  canPin: boolean;
  onOpenThread(threadId: string): void;
  onNewThread?(): void;
}): FramedPageColumn | null {
  if (!place || !agent) return null;
  if (view === "threads") {
    const { ChatThreadsHeader } = spaceChatParts.get();
    return {
      id: "threads",
      label: "Resize the threads",
      width: 360,
      narrow: "cover",
      header: (
        <ChatThreadsHeader onClose={closeChannelView}>
          {onNewThread ? (
            <IconButton label="New thread" onClick={onNewThread}>
              <Plus />
            </IconButton>
          ) : null}
        </ChatThreadsHeader>
      ),
      content: (
        <AgentThreadsList
          channelId={channel.id}
          openThreadId={place.threadId}
          onOpen={onOpenThread}
          onNewThread={onNewThread}
        />
      ),
    };
  }
  if (view === "pinned")
    return {
      id: "pinned",
      label: "Resize the pinned messages",
      width: 340,
      narrow: "cover",
      header: <PinnedCountBar threadId={place.threadId} />,
      content: <AgentPinnedList place={place} agent={agent} people={people} canPin={canPin} />,
    };
  if (view === "members")
    return {
      id: "members",
      label: "Resize the member list",
      width: 268,
      narrow: "cover",
      content: (
        <AgentChannelMembers
          spaceId={spaceId}
          channel={channel}
          projectId={projectId}
          me={people.me}
        />
      ),
    };
  return null;
}

function PinnedCountBar({ threadId }: { threadId: string }) {
  const count = useThreadStore((state) => state.threads[threadId]?.pinned.length ?? 0);
  const { PinnedHeaderBar } = spaceChatParts.get();
  return <PinnedHeaderBar count={count} onClose={closeChannelView} />;
}
