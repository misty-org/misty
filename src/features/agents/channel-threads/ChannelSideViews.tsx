import { useEffect, useMemo, useState } from "react";
import { PinOff, Plus } from "lucide-react";
import {
  Button,
  ChannelMessage,
  ChannelMessageText,
  ClosedMark,
  EmptyState,
  ErrorState,
  IconButton,
  ListRow,
  MemberList,
  MemberRow,
  PaneLoading,
  notify,
  type FramedPageColumn,
  type RowState,
} from "@misty/ui";
import {
  ChatAvatar,
  ChatMemberList,
  ChatSearchHeader,
  ChatThreadsHeader,
  Highlighted,
  PinnedHeaderBar,
  useMemberPicture,
  useSpacesStore,
  type SpaceConversation,
} from "@/features/spaces";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { closeChannelView, jumpToThreadMessage, type ChannelView } from "./channel_view";
import { threadAPI } from "./thread_api";
import { threadTitleOf } from "./thread_actions";
import { loadChannel, loadOlder, refreshPins, useThreadStore } from "./thread_store";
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

export const threadUnread = (thread: AgentThreadRow) => thread.last_seq > thread.read_seq;

export interface ChannelPeople {
  me: string;
  nameOf(userId: string | null | undefined): string;
  versionOf(userId: string): number | undefined;
}

function textOf(message: OpenedMessage): string {
  if (message.failed) return unreadable;
  if (message.row.kind === "person") return message.text ?? "";
  return message.turn?.message.content ?? "";
}

function PersonFace({ userId, name, version }: { userId: string; name: string; version?: number }) {
  const picture = useMemberPicture(userId, version);
  return <ChatAvatar id={userId} name={name} size="lg" src={picture ?? undefined} />;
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
  onNewThread(): void;
}) {
  const entry = useThreadStore((state) => state.channels[channelId]);
  const threads = useMemo(
    () =>
      (entry?.threads ?? [])
        .filter((thread) => !thread.main)
        .sort((a, b) => b.updated_at.localeCompare(a.updated_at)),
    [entry?.threads],
  );
  if (!entry?.loaded) return <PaneLoading label="Threads" inline />;
  if (entry.error && !threads.length)
    return (
      <ErrorState
        inline
        title="Threads couldn’t load"
        line={entry.error}
        action={{
          label: "Try again",
          variant: "secondary",
          onClick: () => void loadChannel(entry.place),
        }}
      />
    );
  if (!threads.length)
    return (
      <EmptyState
        inline
        title="No threads yet"
        action={{ label: "New thread", variant: "secondary", onClick: onNewThread }}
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
  if (!entry?.pinsLoaded) return <PaneLoading label="Pinned messages" inline />;
  if (!entry.pinned.length) return <EmptyState inline title="Nothing pinned yet" />;
  const unpin = (message: OpenedMessage) =>
    void threadAPI
      .pin(place.spaceId, place.channelId, place.threadId, message.row.id, false)
      .then(() => refreshPins(place))
      .catch((reason: unknown) => notify({ message: errorText(reason), tone: "error" }));
  return (
    <section
      aria-label="Pinned messages"
      className="misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto pt-4 pb-4"
    >
      {entry.pinned.map(({ message }) => (
        <ThreadMessage
          key={message.row.id}
          message={message}
          agent={agent}
          people={people}
          tools={
            <>
              <Button
                size="sm"
                variant="quiet"
                onClick={() => void jumpToThreadMessage(place, message.row.seq, message.nonce)}
              >
                Jump
              </Button>
              {canPin ? (
                <IconButton label="Unpin message" onClick={() => unpin(message)}>
                  <PinOff />
                </IconButton>
              ) : null}
            </>
          }
        >
          {textOf(message)}
        </ThreadMessage>
      ))}
    </section>
  );
}

function AgentChannelMembers({
  spaceId,
  channel,
  projectId,
  agent,
  me,
}: {
  spaceId: string;
  channel: SpaceConversation;
  projectId: string;
  agent: AgentProfile;
  me: string;
}) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const [readers, setReaders] = useState<{ key: string; ids: Set<string> } | null>(null);
  const key = `${spaceId}:${projectId}`;
  useEffect(() => {
    let live = true;
    void threadAPI
      .projectMembers(spaceId, projectId)
      .then((answer) => {
        if (live)
          setReaders({ key, ids: new Set(answer.members.map((member) => member.user_id)) });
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
  const channelReaders = new Set(channel.participants.map((person) => person.user_id));
  return (
    <ChatMemberList
      space={space}
      spaceId={spaceId}
      currentUserId={me}
      visibleTo={(member) =>
        project.has(member.user_id) &&
        (!channelReaders.size || channelReaders.has(member.user_id))
      }
      lead={
        <div className="pt-5">
          <MemberRow avatar={<AgentAvatar agent={agent} face size="default" />} name={agent.name} />
        </div>
      }
    />
  );
}

const searchTerms = (query: string) => query.toLowerCase().split(/\s+/).filter(Boolean);

function useThreadSearch({
  place,
  agent,
  people,
  query,
}: {
  place?: ThreadPlace;
  agent?: AgentProfile;
  people: ChannelPeople;
  query: string;
}) {
  const entry = useThreadStore((state) =>
    place ? state.threads[place.threadId] : undefined,
  );
  const [newestFirst, setNewestFirst] = useState(true);
  const [loading, setLoading] = useState(false);
  const terms = useMemo(() => searchTerms(query), [query]);
  const found = useMemo(() => {
    if (!entry || !terms.length) return [];
    const kept = entry.messages.filter((message) => {
      const text = textOf(message).toLowerCase();
      return terms.every((term) => text.includes(term));
    });
    return newestFirst ? [...kept].reverse() : kept;
  }, [entry, terms, newestFirst]);
  const older = async () => {
    if (loading || !place) return;
    setLoading(true);
    try {
      await loadOlder(place);
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setLoading(false);
    }
  };
  const header = (
    <ChatSearchHeader
      count={entry?.loaded ? found.length : undefined}
      newestFirst={newestFirst}
      onToggleOrder={() => setNewestFirst((current) => !current)}
      onClose={closeChannelView}
    />
  );
  const more = entry?.hasOlder ? (
    <div className="flex justify-center p-4">
      <Button variant="secondary" disabled={loading} onClick={() => void older()}>
        Search older messages
      </Button>
    </div>
  ) : null;
  let content;
  if (!entry?.loaded || !place || !agent)
    content = <PaneLoading label="Search results" inline />;
  else if (!found.length)
    content = entry.hasOlder ? (
      <EmptyState
        inline
        title="Nothing matches yet"
        action={{
          label: "Search older messages",
          variant: "secondary",
          disabled: loading,
          onClick: () => void older(),
        }}
      />
    ) : (
      <EmptyState inline title="Nothing matches" />
    );
  else
    content = (
      <div className="misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto pt-1 pb-4">
        {found.map((message) => (
          <ThreadMessage
            key={message.row.id}
            message={message}
            agent={agent}
            people={people}
            onOpen={() => void jumpToThreadMessage(place, message.row.seq, message.nonce)}
          >
            <Highlighted text={textOf(message)} terms={terms} />
          </ThreadMessage>
        ))}
        {more}
      </div>
    );
  return {
    header,
    content: (
      <section aria-label="Search results" className="flex min-h-0 flex-1 flex-col">
        {content}
      </section>
    ),
  };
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
  query,
  onOpenThread,
  onNewThread,
}: {
  view: ChannelView | null;
  spaceId: string;
  channel: SpaceConversation;
  projectId: string;
  place?: ThreadPlace;
  agent?: AgentProfile;
  people: ChannelPeople;
  canPin: boolean;
  query: string;
  onOpenThread(threadId: string): void;
  onNewThread(): void;
}): FramedPageColumn | null {
  const search = useThreadSearch({ place, agent, people, query });
  if (!place || !agent) return null;
  if (view === "search")
    return {
      id: "search",
      label: "Resize the search results",
      width: 400,
      narrow: "cover",
      header: search.header,
      content: search.content,
    };
  if (view === "threads")
    return {
      id: "threads",
      label: "Resize the threads",
      width: 360,
      narrow: "cover",
      header: (
        <ChatThreadsHeader onClose={closeChannelView}>
          <IconButton label="New thread" onClick={onNewThread}>
            <Plus />
          </IconButton>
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
  if (view === "pinned")
    return {
      id: "pinned",
      label: "Resize the pinned messages",
      width: 360,
      narrow: "cover",
      header: <PinnedCountBar threadId={place.threadId} />,
      content: <AgentPinnedList place={place} agent={agent} people={people} canPin={canPin} />,
    };
  if (view === "members")
    return {
      id: "members",
      label: "Resize the member list",
      width: 240,
      narrow: "cover",
      content: (
        <AgentChannelMembers
          spaceId={spaceId}
          channel={channel}
          projectId={projectId}
          agent={agent}
          me={people.me}
        />
      ),
    };
  return null;
}

function PinnedCountBar({ threadId }: { threadId: string }) {
  const count = useThreadStore((state) => state.threads[threadId]?.pinned.length ?? 0);
  return <PinnedHeaderBar count={count} onClose={closeChannelView} />;
}
