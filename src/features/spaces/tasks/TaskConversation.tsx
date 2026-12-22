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
  taskPriorityName,
  taskStatusName,
  useConfirmDelete,
  type TaskPriority,
  type TaskStatus,
} from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { useUserStore } from "@/features/account/core";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { TaskTextEditor, type TaskEditorHandle, type UploadedTaskFile } from "./TaskTextEditor";
import { plainDay } from "./task_dates";
import type { KnownTask } from "./task_editor_extensions";
import type { SpaceTask, TaskActivity, TaskComment, TaskDetail, TaskLabel } from "./task_types";

const timeFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
const fullFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

export function who(people: TaskPeople, userId?: string, agentId?: string, github?: string) {
  if (agentId) return people.agents.find((agent) => agent.id === agentId)?.name ?? "An agent";
  if (userId) return people.members.find((member) => member.user_id === userId)?.name ?? "Someone";
  return github ? `${github} on GitHub` : "Someone";
}

const relationWords: Record<string, string> = {
  blocks: "as blocking",
  blocked_by: "as blocked by",
  related: "as related to",
};

export function said(entry: TaskActivity, people: TaskPeople, labels: TaskLabel[]): string {
  const data = entry.data ?? {};
  const to = typeof data.to === "string" ? data.to : "";
  const from = typeof data.from === "string" ? data.from : "";
  switch (entry.kind) {
    case "created":
      if (typeof data.copied_from === "string") return `made this as a copy of ${data.copied_from}`;
      if (typeof data.repeats === "string") return `made this as the next of ${data.repeats}`;
      return "made this";
    case "column":
      return `moved it to ${String(data.to ?? "another column")}`;
    case "field":
      return data.to
        ? `set ${String(data.name)} to ${String(data.to)}`
        : `cleared ${String(data.name)}`;
    case "recurrence":
      return data.on ? "set it to repeat" : "stopped it repeating";
    case "time": {
      const total = Number(data.seconds ?? 0);
      const hours = Math.floor(total / 3600);
      const minutes = Math.round((total % 3600) / 60);
      return `logged ${hours ? `${hours}h ` : ""}${minutes}m`;
    }
    case "status":
      return typeof data.by_pr === "number"
        ? `moved it from ${taskStatusName(from as TaskStatus)} to ${taskStatusName(to as TaskStatus)} with #${data.by_pr}`
        : from
          ? `moved it from ${taskStatusName(from as TaskStatus)} to ${taskStatusName(to as TaskStatus)}`
          : `moved it to ${taskStatusName(to as TaskStatus)}`;
    case "priority":
      return from
        ? `changed the priority from ${taskPriorityName(from as TaskPriority)} to ${taskPriorityName(to as TaskPriority)}`
        : `set the priority to ${taskPriorityName(to as TaskPriority)}`;
    case "title":
      return from ? `renamed it from “${from}” to “${to}”` : "renamed it";
    case "description":
      return "changed the description";
    case "assignee": {
      const user = typeof data.user_id === "string" ? data.user_id : "";
      const agent = typeof data.agent_id === "string" ? data.agent_id : "";
      if (user && user === entry.actor_user_id) return "took it on";
      return user || agent
        ? `gave it to ${who(people, user, agent)}`
        : "took it off whoever had it";
    }
    case "labels": {
      const names = (Array.isArray(data.to) ? data.to : [])
        .map((id) => labels.find((label) => label.id === id)?.name)
        .filter(Boolean);
      return names.length ? `labeled it ${names.join(", ")}` : "took its labels off";
    }
    case "due":
      if (!to) return "took its due date off";
      return from
        ? `moved the due date from ${plainDay(from)} to ${plainDay(to)}`
        : `set it due ${plainDay(to)}`;
    case "start":
      if (!to) return "took its start date off";
      return from
        ? `moved the start from ${plainDay(from)} to ${plainDay(to)}`
        : `set it to start ${plainDay(to)}`;
    case "parent":
      return to ? "made it a subtask" : "made it a task of its own";
    case "relation": {
      const kind = typeof data.kind === "string" ? data.kind : "related";
      const task = typeof data.task === "string" ? data.task : "a task";
      return data.added ? `linked ${task} ${relationWords[kind] ?? "to it"}` : `unlinked ${task}`;
    }
    case "link": {
      const title =
        typeof data.title === "string" && data.title ? data.title : String(data.url ?? "a link");
      return data.added ? `added the link ${title}` : `removed the link ${title}`;
    }
    case "attachment": {
      const names = Array.isArray(data.names) ? data.names.join(", ") : "a file";
      return data.added ? `attached ${names}` : `removed ${names}`;
    }
    case "moved":
      return typeof data.to_project === "string"
        ? `moved it to ${data.to_project} from ${String(data.from ?? "another project")}`
        : "moved it from another project";
    case "pr_linked":
      return `linked #${data.number}`;
    case "pr_merged":
      return `merged #${data.number}`;
    case "pr_closed":
      return `closed #${data.number}`;
    case "pr_open":
      return `reopened #${data.number}`;
    case "archived":
      return "archived it";
    case "restored":
      return "brought it back";
    default:
      return "changed it";
  }
}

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
                  role: item.comment.author_agent_id ? "agent" : "human",
                  userId: item.comment.author_user_id,
                },
                viewerUserId,
              )}
              avatar={
                <PersonOrAgentFace
                  userId={item.comment.author_user_id}
                  agentId={item.comment.author_agent_id}
                  people={people}
                  size="sm"
                />
              }
              name={who(people, item.comment.author_user_id, item.comment.author_agent_id)}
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
              <PersonOrAgentFace
                userId={item.activity.actor_user_id}
                agentId={item.activity.actor_agent_id}
                people={people}
                size="glyph"
              />
              <Text size="meta" tone="muted" className="min-w-0 flex-1">
                {`${who(people, item.activity.actor_user_id, item.activity.actor_agent_id, item.activity.actor_github)} ${said(item.activity, people, labels)}`}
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
              face: <PersonOrAgentFace userId={member.user_id} people={people} size="glyph" />,
            })),
            ...people.agents.map((agent) => ({
              id: agent.id,
              name: agent.name,
              face: <PersonOrAgentFace agentId={agent.id} people={people} size="glyph" />,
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
