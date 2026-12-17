import type { ReactNode } from "react";
import { CountMark, NavGroupHeading, NavRow, NavRowLabel, Text } from "@misty/ui";
import {
  conversationName,
  type Space,
  type SpaceThread,
  type SpaceConversation,
  type channelLayout,
} from "@/features/spaces";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import { ConversationFilter, NoConversations, useConversationFilter } from "./ConversationFilter";
import { chatSectionClass } from "./styles";

const scrollListClass =
  "flex min-h-0 flex-1 flex-col gap-2.5 overflow-x-hidden overflow-y-auto px-2 pt-1 pb-4 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden";

export function TeamChannelFilter({
  enabled,
  space,
  me,
  layout,
  general,
  threads,
  onThread,
  currentThread,
  everyoneUnread,
  openGeneral,
  openCreated,
  row,
  children,
}: {
  enabled: boolean;
  space: Space;
  me?: string;
  layout: ReturnType<typeof channelLayout>;
  general: ReactNode;
  threads: SpaceThread[];
  currentThread: string | null;
  onThread(thread: SpaceThread, event?: React.MouseEvent): void;
  everyoneUnread: number;
  openGeneral(): void;
  openCreated(channel: SpaceConversation): void;
  row(channel: SpaceConversation): ReactNode;
  children: ReactNode;
}) {
  const filter = useConversationFilter();
  const notices = useMessageNotices((state) => state.value);
  if (!enabled) return <div className={scrollListClass}>{children}</div>;
  const filtered = filter.active;
  const generalName = space.general_channel_name || "general";
  const generalMatch = filtered && filter.match(everyoneUnread, generalName);
  const accessible = filtered
    ? [...layout.loose, ...layout.categories.flatMap((group) => group.channels)].filter(
        (channel) =>
          channel.kind !== "agent" &&
          channel.readable !== false &&
          !channel.archived_at &&
          (!channel.space_id || channel.space_id === space.id),
      )
    : [];
  const matching = accessible.filter((channel) =>
    filter.match(
      noticesMuted(notices, space.id, channel.id) ? 0 : (channel.unread_count ?? 0),
      conversationName(channel, me),
    ),
  );
  const textChannels = new Map(
    accessible
      .filter(
        (channel) =>
          channel.kind === "text" && !channel.left_at && channel.project_member !== false,
      )
      .map((channel) => [channel.id, channel]),
  );
  const threadMatches = filtered
    ? threads.flatMap((thread) => {
        const id = thread.root.conversation_id ?? "";
        const parent = textChannels.get(id);
        if (thread.root.space_id !== space.id || (id && !parent)) return [];
        const title =
          thread.root.content
            .map((span) => (span.type === "text" ? span.text : "@" + span.label))
            .join("")
            .replace(/\s+/g, " ")
            .trim() || "Message";
        const unread = noticesMuted(notices, space.id, id) ? 0 : thread.unread_count;
        return filter.match(unread, title)
          ? [
              {
                thread,
                title,
                unread,
                channel: parent ? conversationName(parent, me) : generalName,
              },
            ]
          : [];
      })
    : [];
  const firstThread = threadMatches[0]?.thread;
  const first = matching[0];
  const search = (
    <ConversationFilter
      filter={filter}
      label="Search channels and people"
      openFirst={
        generalMatch
          ? openGeneral
          : first
            ? () => openCreated(first)
            : firstThread
              ? () => onThread(firstThread)
              : undefined
      }
    />
  );
  if (filtered)
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        {search}
        <div className={scrollListClass}>
          {generalMatch || first ? (
            <div className={chatSectionClass}>
              {generalMatch && general}
              {matching.map(row)}
            </div>
          ) : null}
          {firstThread ? (
            <section className={chatSectionClass} aria-label="Matching threads">
              <NavGroupHeading name="Threads" />
              {threadMatches.map(({ thread, title, channel, unread }) => {
                const picked = currentThread === thread.root.id;
                return (
                  <NavRow
                    tall
                    key={thread.root.id}
                    current={picked}
                    onClick={(event) => onThread(thread, event)}
                    aria-label={title + " in " + channel}
                  >
                    <div className="grid min-w-0 flex-1">
                      <NavRowLabel bright={picked || unread > 0}>{title}</NavRowLabel>
                      <Text size="caption" tone="muted">
                        {channel}
                      </Text>
                    </div>
                    <CountMark count={unread} label={unread + " unread"} />
                  </NavRow>
                );
              })}
            </section>
          ) : null}
          {!generalMatch && !first && !firstThread ? <NoConversations filter={filter} /> : null}
        </div>
      </div>
    );
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {search}
      <div className={scrollListClass}>{children}</div>
    </div>
  );
}
