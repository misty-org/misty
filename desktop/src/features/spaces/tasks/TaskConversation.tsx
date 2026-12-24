import { Copy, Paperclip, Pencil, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  Button,
  ChannelMessage,
  FileInput,
  IconButton,
  isOutgoingConversationMessage,
  MessageTools,
  SectionHeading,
  Surface,
  Text,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { useUserStore } from "@/features/account/core";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import type { UploadedTaskFile } from "@misty/work/tasks/task_writing";
import { TaskTextEditor, type TaskEditorHandle } from "./TaskTextEditor";
import { said, who } from "@misty/work/tasks/task_activity";
import type { KnownTask } from "./task_editor_extensions";
import type {
  SpaceTask,
  TaskActivity,
  TaskComment,
  TaskDetail,
  TaskLabel,
} from "@misty/work/tasks/task_types";

const timeFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
const fullFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

type Item = { at: string; activity?: TaskActivity; comment?: TaskComment };

function CommentBody({
  spaceId,
  comment,
  editing,
  onSave,
  onCancel,
  knownTasks,
  onOpenTask,
}: {
  knownTasks(): Map<string, KnownTask>;
  onOpenTask(task: KnownTask): void;
  spaceId: string;
  comment: TaskComment;
  editing: boolean;
  onSave(body: string): Promise<unknown>;
  onCancel(): void;
}) {
  const draft = useRef(comment.body);
  const editor = useRef<TaskEditorHandle>(null);
  useEffect(() => {
    if (editing) draft.current = comment.body;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editing]);
  if (!editing)
    return (
      <TaskTextEditor
        key={`${comment.id}:${comment.edited_at ?? ""}`}
        spaceId={spaceId}
        markdown={comment.body}
        editable={false}
        size="comment"
        label="Comment"
        knownTasks={knownTasks}
        onOpenTask={onOpenTask}
      />
    );
  const save = () => {
    const body = draft.current.trim();
    if (!body) return;
    void onSave(body);
  };
  return (
    <div className="flex flex-col gap-2">
      <TaskTextEditor
        ref={editor}
        key={`${comment.id}:edit`}
        spaceId={spaceId}
        markdown={comment.body}
        editable
        autoFocus
        size="comment"
        label="Edit comment"
        onChange={(markdown) => {
          draft.current = markdown;
        }}
        onSubmit={save}
        onEscape={onCancel}
      />
      <div className="flex justify-end gap-1">
        <Button variant="quiet" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button variant="secondary" size="sm" onClick={save}>
          Save
        </Button>
      </div>
    </div>
  );
}

export function TaskConversation({
  spaceId,
  task,
  detail,
  people,
  labels,
  onFiles,
  onPosted,
  knownTasks,
  onOpenTask,
}: {
  knownTasks(): Map<string, KnownTask>;
  onOpenTask(task: KnownTask): void;
  spaceId: string;
  task: SpaceTask;
  detail: TaskDetail;
  people: TaskPeople;
  labels: TaskLabel[];
  onFiles(files: File[]): Promise<UploadedTaskFile[]>;
  onPosted(): void;
}) {
  const viewerUserId = useUserStore((state) => state.me?.id || state.accountId);
  const [sending, setSending] = useState(false);
  const [hasDraft, setHasDraft] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const draft = useRef("");
  const composer = useRef<TaskEditorHandle>(null);
  const picker = useRef<HTMLInputElement>(null);
  const { confirm, dialog } = useConfirmDelete();
  const items: Item[] = [
    ...detail.activity.map((activity) => ({ at: activity.created_at, activity })),
    ...detail.comments.map((comment) => ({ at: comment.created_at, comment })),
  ].sort((a, b) => a.at.localeCompare(b.at));

  const send = async () => {
    const body = draft.current.trim();
    if (!body || sending) return;
    setSending(true);
    try {
      await tasksAPI.comment(spaceId, task.id, body);
      draft.current = "";
      setHasDraft(false);
      composer.current?.clear();
      onPosted();
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Your comment didn't post.",
        tone: "error",
      });
    } finally {
      setSending(false);
    }
  };
  const edit = (comment: TaskComment, body: string) =>
    tasksAPI.editComment(spaceId, comment.id, body).then(
      () => {
        setEditing(null);
        onPosted();
      },
      (error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "The comment didn't save.",
          tone: "error",
        }),
    );
  const remove = (comment: TaskComment) =>
    void confirm({
      title: "Delete comment?",
      what: "This comment goes for good.",
      onConfirm: async () => {
        await tasksAPI.deleteComment(spaceId, comment.id);
        onPosted();
      },
    });

  return (
    <section className="flex flex-col gap-1" aria-label="Activity">
      <SectionHeading title="Activity" as="h3" />
      <div className="flex flex-col">
        {items.length ? null : (
          <Text size="meta" tone="muted" className="px-2">
            No activity yet
          </Text>
        )}
        {items.map((item) =>
          item.comment ? (
            <ChannelMessage
              key={item.comment.id}
              outgoing={isOutgoingConversationMessage(
                {
                  role: "human",
                  userId: item.comment.author_user_id,
                },
                viewerUserId,
              )}
              avatar={
                <TaskPersonFace userId={item.comment.author_user_id} people={people} size="sm" />
              }
              name={who(people, item.comment.author_user_id)}
              time={timeFormat.format(new Date(item.comment.created_at))}
              timeFull={fullFormat.format(new Date(item.comment.created_at))}
              dateTime={item.comment.created_at}
              editing={editing === item.comment.id}
              tools={
                <MessageTools
                  tools={[
                    ...(item.comment.can_edit
                      ? [
                          {
                            id: "edit",
                            icon: Pencil,
                            label: "Edit",
                            quick: true,
                            onSelect: () => setEditing(item.comment?.id ?? null),
                          },
                        ]
                      : []),
                    {
                      id: "copy",
                      icon: Copy,
                      label: "Copy",
                      onSelect: () => void navigator.clipboard.writeText(item.comment?.body ?? ""),
                    },
                    ...(item.comment.can_edit
                      ? [
                          {
                            id: "delete",
                            icon: Trash2,
                            label: "Delete",
                            danger: true,
                            onSelect: () => item.comment && remove(item.comment),
                          },
                        ]
                      : []),
                  ]}
                />
              }
            >
              <CommentBody
                spaceId={spaceId}
                comment={item.comment}
                editing={editing === item.comment.id}
                onSave={(body) => (item.comment ? edit(item.comment, body) : Promise.resolve())}
                onCancel={() => setEditing(null)}
                knownTasks={knownTasks}
                onOpenTask={onOpenTask}
              />
            </ChannelMessage>
          ) : item.activity ? (
            <div key={`a${item.activity.id}`} className="flex min-h-7 items-center gap-2 px-2">
              <TaskPersonFace userId={item.activity.actor_user_id} people={people} size="glyph" />
              <Text size="meta" tone="muted" className="min-w-0 flex-1">
                {`${who(people, item.activity.actor_user_id, item.activity.actor_github)} ${said(item.activity, people, labels)}`}
              </Text>
              <Text size="meta" tone="muted" className="shrink-0">
                {timeFormat.format(new Date(item.activity.created_at))}
              </Text>
            </div>
          ) : null,
        )}
      </div>
      <Surface
        tone="card"
        edge="hairline"
        radius="xl"
        className="mt-2 flex flex-col gap-2 p-3"
        data-task-field="comment"
      >
        <TaskTextEditor
          ref={composer}
          spaceId={spaceId}
          markdown=""
          editable
          size="comment"
          label="Comment"
          placeholder="Leave a comment…"
          onFiles={onFiles}
          knownTasks={knownTasks}
          onOpenTask={onOpenTask}
          mentions={[
            ...people.members.map((member) => ({
              id: member.user_id,
              name: member.name,
              face: <TaskPersonFace userId={member.user_id} people={people} size="glyph" />,
            })),
          ]}
          onChange={(markdown) => {
            draft.current = markdown;
            setHasDraft(Boolean(markdown.trim()));
          }}
          onSubmit={() => void send()}
        />
        <FileInput
          ref={picker}
          multiple
          onChange={(event) => {
            const files = Array.from(event.target.files ?? []);
            event.target.value = "";
            void onFiles(files).then((made) => composer.current?.insertFiles(made));
          }}
        />
        <div className="flex items-center justify-end gap-1">
          <IconButton label="Attach files" onClick={() => picker.current?.click()}>
            <Paperclip />
          </IconButton>
          <Button variant="secondary" disabled={!hasDraft || sending} onClick={() => void send()}>
            Comment
          </Button>
        </div>
      </Surface>
      {dialog}
    </section>
  );
}
