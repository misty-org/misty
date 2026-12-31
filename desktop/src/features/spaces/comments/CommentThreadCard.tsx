import { useEffect, useRef } from "react";
import { Check, RotateCcw, Send, Trash2 } from "lucide-react";
import { Badge, IconButton, Pressable, RowTools, Surface, Text } from "@misty-ui/desktop";
import { TaskPersonFace, type TaskPeople } from "@/features/spaces/tasks/TaskFace";
import {
  describeAnchor,
  splitCommentMentions,
  type ArtifactCommentThread,
} from "./artifactCommentsApi";
import { CommentComposer } from "./CommentComposer";

export function formatRelativeTime(iso: string): string {
  const at = Date.parse(iso);
  if (!Number.isFinite(at)) return "";
  const minutes = Math.round((Date.now() - at) / 60_000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes}m`;
  if (minutes < 60 * 24) return `${Math.round(minutes / 60)}h`;
  return new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function personDisplayName(
  userId: string | undefined,
  fallback: string | undefined,
  people: TaskPeople,
): string {
  if (userId) {
    const member = people.members.find((item) => item.user_id === userId);
    if (member?.name) return member.name;
  }
  return fallback?.trim() || "Someone";
}

function CommentBody({ body }: { body: string }) {
  return (
    <Text as="p" size="control" wrap className="whitespace-pre-wrap break-words">
      {splitCommentMentions(body).map((part, index) =>
        part.mention ? (
          <Text key={index} as="span" size="control" weight="medium" className="text-tone-blue">
            {part.text}
          </Text>
        ) : (
          part.text
        ),
      )}
    </Text>
  );
}

function CommentEntry({
  userId,
  authorName,
  createdAt,
  body,
  people,
}: {
  userId?: string;
  authorName?: string;
  createdAt: string;
  body: string;
  people: TaskPeople;
}) {
  const display = personDisplayName(userId, authorName, people);
  return (
    <div className="flex min-w-0 gap-2">
      <TaskPersonFace userId={userId} people={people} size="xs" />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-1.5">
          <Text size="control" weight="medium">
            {display}
          </Text>
          <Text size="meta" tone="muted">
            {formatRelativeTime(createdAt)}
          </Text>
        </div>
        <CommentBody body={body} />
      </div>
    </div>
  );
}

export function CommentThreadCard({
  thread,
  pinNumber,
  selected,
  people,
  busy,
  onSelect,
  onReply,
  onToggleResolve,
  onDelete,
  onSendToAgent,
}: {
  thread: ArtifactCommentThread;
  pinNumber?: number;
  selected: boolean;
  people: TaskPeople;
  busy: boolean;
  onSelect(): void;
  onReply(body: string, mentions: string[]): Promise<void>;
  onToggleResolve(): Promise<void>;
  onDelete(): Promise<void>;
  onSendToAgent(): void;
}) {
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    if (selected) ref.current?.scrollIntoView?.({ block: "nearest" });
  }, [selected]);

  const anchorSummary = describeAnchor(thread.anchor);
  const resolved = thread.status === "resolved";

  return (
    <Surface
      ref={ref}
      tone={selected ? "active" : "card"}
      edge={selected ? "strong" : "hairline"}
      radius="lg"
      className="group/thread flex flex-col gap-2 p-2.5"
    >
      <div className="flex min-h-6 items-center gap-1.5">
        <Pressable
          type="button"
          className="flex min-w-0 flex-1 items-center gap-1.5 text-left"
          onClick={onSelect}
        >
          {pinNumber !== undefined ? (
            <Badge tone={resolved ? "green" : "blue"} className="shrink-0">
              #{pinNumber}
            </Badge>
          ) : null}
          <Text size="meta" tone="muted" className="flex-1">
            {anchorSummary || "Comment thread"}
          </Text>
          {resolved ? (
            <Badge tone="green" className="shrink-0">
              Resolved
            </Badge>
          ) : null}
        </Pressable>

        <span className="flex shrink-0 opacity-80 transition-opacity group-focus-within/thread:opacity-100 group-hover/thread:opacity-100">
          <RowTools>
            <IconButton label="Send to agent" disabled={busy} onClick={onSendToAgent}>
              <Send />
            </IconButton>
            <IconButton
              label={resolved ? "Reopen thread" : "Resolve thread"}
              disabled={busy}
              onClick={() => void onToggleResolve()}
            >
              {resolved ? <RotateCcw /> : <Check />}
            </IconButton>
            {thread.can_delete ? (
              <IconButton label="Delete thread" disabled={busy} onClick={() => void onDelete()}>
                <Trash2 />
              </IconButton>
            ) : null}
          </RowTools>
        </span>
      </div>

      <CommentEntry
        userId={thread.author_user_id}
        authorName={thread.author_name}
        createdAt={thread.created_at}
        body={thread.body}
        people={people}
      />

      {thread.replies.length ? (
        <div className="ml-3 flex flex-col gap-2 border-l pl-2.5">
          {thread.replies.map((reply) => (
            <CommentEntry
              key={reply.id}
              userId={reply.author_user_id}
              authorName={reply.author_name}
              createdAt={reply.created_at}
              body={reply.body}
              people={people}
            />
          ))}
        </div>
      ) : null}

      {selected ? (
        <div className="pt-1">
          <CommentComposer
            spaceId={thread.space_id}
            placeholder="Write a reply…"
            submitLabel="Reply"
            rows={1}
            autoFocus
            busy={busy}
            onSubmit={onReply}
          />
        </div>
      ) : (
        <Text bare as="div" size="caption" tone="muted" className="flex items-center gap-2 pt-0.5">
          {thread.replies.length ? (
            <span>
              {thread.replies.length} {thread.replies.length === 1 ? "reply" : "replies"}
            </span>
          ) : null}
          <Pressable type="button" wash="text" onClick={onSelect}>
            Reply
          </Pressable>
        </Text>
      )}
    </Surface>
  );
}
