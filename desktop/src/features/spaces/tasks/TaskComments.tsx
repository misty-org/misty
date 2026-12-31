import {
  Check,
  Copy,
  CornerDownRight,
  ListTree,
  Paperclip,
  Pencil,
  RotateCcw,
  SmilePlus,
  Trash2,
} from "lucide-react";
import { useRef, useState } from "react";
import {
  AddReactionButton,
  Button,
  ChannelMessage,
  ChannelReactions,
  FileInput,
  IconButton,
  MessageTools,
  ReactionChip,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { ChatEmojiPicker } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import { who } from "@misty/work/tasks/taskActivity";
import type { TaskComment } from "@misty/work/tasks/taskTypes";
import type { UploadedTaskFile } from "@misty/work/tasks/taskWriting";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import { TaskTextEditor, type TaskEditorHandle } from "./TaskTextEditor";
import { failed } from "./taskErrors";
import type { KnownTask } from "./taskEditorExtensions";
import { tasksAPI } from "./tasksApi";

export const timeFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
const fullFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

/** What every comment on a task is written and read with. */
export interface CommentContext {
  spaceId: string;
  taskId: string;
  people: TaskPeople;
  me: string;
  knownTasks(): Map<string, KnownTask>;
  onOpenTask(task: KnownTask): void;
  onFiles(files: File[]): Promise<UploadedTaskFile[]>;
  onChanged(): void;
  onEdit(comment: TaskComment, body: string): void;
  onDelete(comment: TaskComment): void;
  /** Makes a subtask of what it says. */
  onSubtask(comment: TaskComment): void;
}

/** Writes a comment, or a reply to one. */
export function CommentComposer({
  context,
  parentId,
  autoFocus,
  onPosted,
}: {
  context: CommentContext;
  /** The comment it answers. */
  parentId?: string;
  autoFocus?: boolean;
  onPosted?(): void;
}) {
  const { spaceId, taskId, people } = context;
  const [sending, setSending] = useState(false);
  const [hasDraft, setHasDraft] = useState(false);
  const draft = useRef("");
  const editor = useRef<TaskEditorHandle>(null);
  const picker = useRef<HTMLInputElement>(null);
  const send = async () => {
    const body = draft.current.trim();
    if (!body || sending) return;
    setSending(true);
    try {
      await tasksAPI.comment(spaceId, taskId, body, parentId);
      draft.current = "";
      setHasDraft(false);
      editor.current?.clear();
      context.onChanged();
      onPosted?.();
    } catch (error) {
      failed("Your comment didn't post.")(error);
    } finally {
      setSending(false);
    }
  };
  const answers = Boolean(parentId);
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <TaskTextEditor
        ref={editor}
        spaceId={spaceId}
        markdown=""
        editable
        autoFocus={autoFocus}
        size="comment"
        label={answers ? "Reply" : "Comment"}
        placeholder={answers ? "Leave a reply…" : "Leave a comment…"}
        onFiles={context.onFiles}
        knownTasks={context.knownTasks}
        onOpenTask={context.onOpenTask}
        mentions={people.members.map((member) => ({
          id: member.user_id,
          name: member.name,
          face: <TaskPersonFace userId={member.user_id} people={people} size="glyph" />,
        }))}
        onChange={(markdown) => {
          draft.current = markdown;
          setHasDraft(Boolean(markdown.trim()));
        }}
        onSubmit={() => void send()}
        onEscape={() => {
          if (!draft.current.trim()) onPosted?.();
        }}
      />
      <FileInput
        ref={picker}
        multiple
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          event.target.value = "";
          void context.onFiles(files).then((made) => editor.current?.insertFiles(made));
        }}
      />
      <div className="flex items-center justify-end gap-1">
        <IconButton label="Attach files" onClick={() => picker.current?.click()}>
          <Paperclip />
        </IconButton>
        <Button variant="secondary" disabled={!hasDraft || sending} onClick={() => void send()}>
          {answers ? "Reply" : "Comment"}
        </Button>
      </div>
    </div>
  );
}

/** A comment's text. Its writer edits it in place, and leaving it, Escape or ⌘Enter keeps it. */
function CommentBody({
  context,
  comment,
  editing,
  onDone,
}: {
  context: CommentContext;
  comment: TaskComment;
  editing: boolean;
  /** Given the new text, where it changed. */
  onDone(body?: string): void;
}) {
  const draft = useRef(comment.body);
  const finish = () => {
    if (!editing) return;
    const body = draft.current.trim();
    onDone(body && body !== comment.body.trim() ? body : undefined);
  };
  return (
    <div
      onBlur={(event) => {
        // The text's own popups are drawn elsewhere, but React still counts them inside.
        if (!event.relatedTarget || event.currentTarget.contains(event.relatedTarget)) return;
        if (event.relatedTarget.closest("[data-radix-popper-content-wrapper]")) return;
        finish();
      }}
    >
      <TaskTextEditor
        key={`${comment.id}:${editing ? "edit" : (comment.edited_at ?? "")}`}
        spaceId={context.spaceId}
        markdown={comment.body}
        editable={editing}
        autoFocus={editing}
        size="comment"
        label={editing ? "Edit comment" : "Comment"}
        knownTasks={context.knownTasks}
        onOpenTask={context.onOpenTask}
        onChange={(markdown) => {
          draft.current = markdown;
        }}
        onSubmit={finish}
        onEscape={finish}
      />
    </div>
  );
}

function Comment({
  context,
  comment,
  onReply,
  onResolve,
}: {
  context: CommentContext;
  comment: TaskComment;
  /** Left out in a thread's replies, which are answered where the thread is. */
  onReply?(): void;
  onResolve?(): void;
}) {
  const { people, me } = context;
  const [editing, setEditing] = useState(false);
  const reactions = comment.reactions?.filter(({ user_ids }) => user_ids.length) ?? [];
  const react = (emoji: string) => {
    const mine = reactions.some((item) => item.emoji === emoji && item.user_ids.includes(me));
    void tasksAPI
      .react(context.spaceId, comment.id, emoji, !mine)
      .then(context.onChanged, failed("Your reaction didn't save."));
  };
  const at = new Date(comment.created_at);
  return (
    <ChannelMessage
      avatar={<TaskPersonFace userId={comment.author_user_id} people={people} size="sm" />}
      name={who(people, comment.author_user_id)}
      time={timeFormat.format(at)}
      timeFull={fullFormat.format(at)}
      dateTime={comment.created_at}
      editing={editing}
      tools={
        <MessageTools
          lead={
            <ChatEmojiPicker side="left" align="start" onSelect={react}>
              <IconButton label="Add reaction">
                <SmilePlus />
              </IconButton>
            </ChatEmojiPicker>
          }
          tools={[
            ...(onReply
              ? [
                  {
                    id: "reply",
                    icon: CornerDownRight,
                    label: "Reply",
                    quick: true,
                    onSelect: onReply,
                  },
                ]
              : []),
            ...(onResolve
              ? [
                  {
                    id: "resolve",
                    icon: comment.resolved_at ? RotateCcw : Check,
                    label: comment.resolved_at ? "Reopen thread" : "Resolve thread",
                    quick: true,
                    onSelect: onResolve,
                  },
                ]
              : []),
            ...(comment.can_edit
              ? [{ id: "edit", icon: Pencil, label: "Edit", onSelect: () => setEditing(true) }]
              : []),
            {
              id: "copy",
              icon: Copy,
              label: "Copy",
              onSelect: () => void navigator.clipboard.writeText(comment.body),
            },
            {
              id: "subtask",
              icon: ListTree,
              label: "Make a subtask",
              onSelect: () => context.onSubtask(comment),
            },
            ...(comment.can_edit
              ? [
                  {
                    id: "delete",
                    icon: Trash2,
                    label: "Delete",
                    danger: true,
                    onSelect: () => context.onDelete(comment),
                  },
                ]
              : []),
          ]}
        />
      }
      after={
        reactions.length && !editing ? (
          <ChannelReactions
            add={
              <ChatEmojiPicker side="right" align="start" onSelect={react}>
                <AddReactionButton />
              </ChatEmojiPicker>
            }
          >
            {reactions.map(({ emoji, user_ids }) => (
              <ReactionChip
                key={emoji}
                emoji={emoji}
                count={user_ids.length}
                mine={user_ids.includes(me)}
                onToggle={() => react(emoji)}
              />
            ))}
          </ChannelReactions>
        ) : undefined
      }
    >
      <CommentBody
        key={editing ? "edit" : "read"}
        context={context}
        comment={comment}
        editing={editing}
        onDone={(body) => {
          setEditing(false);
          if (body) context.onEdit(comment, body);
        }}
      />
    </ChannelMessage>
  );
}

/** A comment and what was answered to it. Once it is resolved it folds into one line. */
export function CommentThread({
  context,
  comment,
  replies,
}: {
  context: CommentContext;
  comment: TaskComment;
  replies: readonly TaskComment[];
}) {
  const { people } = context;
  const [replying, setReplying] = useState(false);
  const [shown, setShown] = useState(false);
  const resolved = Boolean(comment.resolved_at);
  const resolve = () =>
    void tasksAPI.resolveComment(context.spaceId, comment.id, !resolved).then(() => {
      setShown(false);
      context.onChanged();
    }, failed("That change didn't save."));
  if (resolved && !shown)
    return (
      <Surface
        tone="card"
        edge="hairline"
        radius="xl"
        className="flex min-h-9 items-center gap-2 px-3"
      >
        <Text bare tone="muted" className="flex">
          <Check aria-hidden="true" />
        </Text>
        <Text size="meta" tone="muted" className="min-w-0 flex-1">
          {`${who(people, comment.resolved_by_user_id)} resolved a thread by ${who(people, comment.author_user_id)}`}
        </Text>
        <Button variant="quiet" size="sm" onClick={() => setShown(true)}>
          Show
        </Button>
      </Surface>
    );
  return (
    <Surface tone="card" edge="hairline" radius="xl" className="flex flex-col gap-1 py-2">
      <Comment
        context={context}
        comment={comment}
        onReply={() => setReplying(true)}
        onResolve={resolve}
      />
      {replies.map((reply) => (
        <Comment key={reply.id} context={context} comment={reply} />
      ))}
      {replying ? (
        <div className="px-5 pb-1">
          <CommentComposer
            context={context}
            parentId={comment.id}
            autoFocus
            onPosted={() => setReplying(false)}
          />
        </div>
      ) : replies.length || resolved ? (
        <span className="flex gap-1 px-3">
          <Button variant="quiet" size="sm" onClick={() => setReplying(true)}>
            Reply
          </Button>
          {resolved ? (
            <Button variant="quiet" size="sm" onClick={resolve}>
              Reopen
            </Button>
          ) : null}
        </span>
      ) : null}
    </Surface>
  );
}
