import { useState } from "react";
import {
  Button,
  FaceStack,
  SectionHeading,
  Surface,
  Text,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { doer, said, who } from "@misty/core/tasks/taskActivity";
import type {
  SpaceTask,
  TaskActivity,
  TaskComment,
  TaskDetail,
  TaskLabel,
} from "@misty/core/tasks/taskTypes";
import type { UploadedTaskFile } from "@misty/core/tasks/taskWriting";
import { CommentComposer, CommentThread, timeFormat, type CommentContext } from "./TaskComments";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import { TaskTextHistory } from "./TaskTextHistory";
import { failed } from "./taskErrors";
import type { KnownTask } from "./taskEditorExtensions";
import { tasksAPI } from "./tasksApi";

/** A comment's first line, plain enough to be a title. */
const titleOf = (body: string) =>
  (body.split("\n").find((line) => line.trim()) ?? "")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/^[\s>#*+-]+|[*`~]+/g, "")
    .trim()
    .slice(0, 240);

type Item = { at: string; activity?: TaskActivity; comment?: TaskComment };

/** What happened to a task and what was said about it, in the order it did. */
export function TaskConversation({
  spaceId,
  task,
  detail,
  people,
  labels,
  me,
  followed,
  onFollow,
  onFiles,
  onPosted,
  onSubtask,
  onDescription,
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
  me: string;
  /** Whether the person hears about it. */
  followed: boolean;
  onFollow(followed: boolean): void;
  onFiles(files: File[]): Promise<UploadedTaskFile[]>;
  onPosted(): void;
  onSubtask(title: string, description?: string): Promise<unknown>;
  /** Puts an earlier description back. */
  onDescription(description: string): Promise<unknown>;
}) {
  const [showsTexts, setShowsTexts] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const known = new Set(detail.comments.map((comment) => comment.id));
  // A reply whose comment is gone stands on its own.
  const opens = detail.comments.filter(({ parent_id }) => !parent_id || !known.has(parent_id));
  const items: Item[] = [
    ...detail.activity.map((activity) => ({ at: activity.created_at, activity })),
    ...opens.map((comment) => ({ at: comment.created_at, comment })),
  ].sort((a, b) => a.at.localeCompare(b.at));

  const edit = async (comment: TaskComment, body: string, back = false) => {
    try {
      await tasksAPI.editComment(spaceId, comment.id, body);
      onPosted();
      if (back) return;
      notify({
        message: "Comment edited",
        action: { label: "Undo", onSelect: () => void edit(comment, comment.body, true) },
      });
    } catch (error) {
      failed("The comment didn't save.")(error);
    }
  };
  const context: CommentContext = {
    spaceId,
    taskId: task.id,
    people,
    me,
    knownTasks,
    onOpenTask,
    onFiles,
    onChanged: onPosted,
    onEdit: (comment, body) => void edit(comment, body),
    onSubtask: (comment) => {
      const title = titleOf(comment.body);
      const more = comment.body.trim() !== title;
      void onSubtask(title || "Comment", more ? comment.body : undefined).then(
        () => notify({ message: "Subtask added" }),
        failed("The subtask couldn't be made."),
      );
    },
    onDelete: (comment) => {
      const answered = detail.comments.some(({ parent_id }) => parent_id === comment.id);
      void confirm({
        title: "Delete comment?",
        what: answered ? "It and its replies go for good." : "This comment goes for good.",
        onConfirm: async () => {
          await tasksAPI.deleteComment(spaceId, comment.id);
          onPosted();
        },
      });
    },
  };
  const restore = (description: string) => {
    const before = task.description;
    void onDescription(description).then(
      () =>
        notify({
          message: "Description restored",
          action: {
            label: "Undo",
            onSelect: () => void onDescription(before).catch(() => undefined),
          },
        }),
      () => undefined,
    );
  };
  // The server's list is a moment behind the person's own press.
  const followers = detail.subscriber_ids.filter((id) => id !== me);
  const hearing = followed ? [...followers, me] : followers;

  return (
    <section className="flex flex-col gap-2" aria-label="Activity">
      <div className="flex min-w-0 items-center gap-2">
        <div className="min-w-0 flex-1">
          <SectionHeading
            title="Activity"
            as="h3"
            kind="label"
            action={{
              label: followed ? "Unsubscribe" : "Subscribe",
              showLabel: true,
              onSelect: () => onFollow(!followed),
            }}
          />
        </div>
        {hearing.length ? (
          <FaceStack
            label={hearing.length === 1 ? "1 subscriber" : `${hearing.length} subscribers`}
            people={hearing.map((id) => ({
              id,
              name: who(people, id),
              face: <TaskPersonFace userId={id} people={people} size="glyph" />,
            }))}
          />
        ) : null}
      </div>
      <div className="flex flex-col gap-2">
        {items.length ? null : (
          <Text size="meta" tone="muted">
            No activity yet
          </Text>
        )}
        {items.map(({ comment, activity }) =>
          comment ? (
            <CommentThread
              key={comment.id}
              context={context}
              comment={comment}
              replies={detail.comments.filter(({ parent_id }) => parent_id === comment.id)}
            />
          ) : activity ? (
            <div key={`a${activity.id}`} className="flex min-h-5 items-center gap-2">
              <TaskPersonFace userId={activity.actor_user_id} people={people} size="glyph" />
              <Text size="meta" tone="muted" className="min-w-0 flex-1">
                {`${doer(people, activity)} ${said(activity, people, labels)}`}
              </Text>
              {activity.kind === "description" ? (
                <Button variant="quiet" size="sm" onClick={() => setShowsTexts(true)}>
                  Earlier text
                </Button>
              ) : null}
              <Text size="meta" tone="muted" className="shrink-0">
                {timeFormat.format(new Date(activity.created_at))}
              </Text>
            </div>
          ) : null,
        )}
      </div>
      <Surface tone="card" edge="hairline" radius="xl" className="p-3" data-task-field="comment">
        <CommentComposer context={context} />
      </Surface>
      {showsTexts ? (
        <TaskTextHistory
          spaceId={spaceId}
          taskId={task.id}
          people={people}
          knownTasks={knownTasks}
          onOpenTask={onOpenTask}
          onRestore={restore}
          onClose={() => setShowsTexts(false)}
        />
      ) : null}
      {dialog}
    </section>
  );
}
