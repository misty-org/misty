import { useRef, useState } from "react";
import { Copy, Pencil, Trash2 } from "lucide-react";
import {
  Button,
  ChannelMessage,
  ChoiceGroup,
  MessageTools,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { ProjectHealth, ProjectUpdate, SpaceProject } from "@misty/work/tasks/projectTypes";
import { healthNames, projectHealths } from "@misty/work/tasks/projectWords";
import { who } from "@misty/work/tasks/taskActivity";
import { TaskPersonFace } from "@/features/spaces/tasks/TaskFace";
import { TaskTextEditor } from "@/features/spaces/tasks/TaskTextEditor";
import { failed } from "@/features/spaces/tasks/taskErrors";
import { tasksAPI } from "@/features/spaces/tasks/tasksApi";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";
import { HealthMark } from "@/features/spaces/tasks/WorkOptions";

const dayFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const fullFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

/** Says how a project is going, and why. */
export function UpdateComposer({
  s,
  project,
  update,
  onDone,
}: {
  s: TasksPageState;
  project: SpaceProject;
  /** The update being changed, where it isn't a new one. */
  update?: ProjectUpdate;
  onDone(): void;
}) {
  const [health, setHealth] = useState<ProjectHealth>(
    update?.health ?? project.health ?? "on_track",
  );
  const [ready, setReady] = useState(Boolean(update));
  const [busy, setBusy] = useState(false);
  const body = useRef(update?.body ?? "");
  const post = async () => {
    if (busy || !body.current.trim()) return;
    setBusy(true);
    const words = { health, body: body.current.trim() };
    try {
      await (update
        ? tasksAPI.editProjectUpdate(s.place, update.id, words)
        : tasksAPI.writeProjectUpdate(s.place, project.id, words));
      s.work.reload(["updates", "projects"]);
      onDone();
    } catch (error) {
      failed("The update didn't post.")(error);
      setBusy(false);
    }
  };
  return (
    <Surface tone="card" edge="hairline" radius="xl" className="flex flex-col gap-3 p-3">
      <ChoiceGroup
        label="How it's going"
        value={health}
        onChange={setHealth}
        options={projectHealths.map((value) => ({ value, label: healthNames[value] }))}
      />
      <TaskTextEditor
        spaceId={s.place}
        markdown={update?.body ?? ""}
        editable
        autoFocus
        size="comment"
        label="Update"
        placeholder="What changed, and what's next?"
        onChange={(markdown) => {
          body.current = markdown;
          setReady(Boolean(markdown.trim()));
        }}
        onSubmit={() => void post()}
        onEscape={() => {
          if (!body.current.trim() || body.current === update?.body) onDone();
        }}
      />
      <div className="flex justify-end">
        <Button variant="primary" disabled={!ready || busy} onClick={() => void post()}>
          {update ? "Done" : "Post update"}
        </Button>
      </div>
    </Surface>
  );
}

/** One update, as a message from whoever wrote it. */
export function UpdateMessage({
  s,
  update,
  project,
  onProject,
}: {
  s: TasksPageState;
  update: ProjectUpdate;
  project: SpaceProject;
  /** Opens the project, where the update stands apart from it. */
  onProject?(): void;
}) {
  const [editing, setEditing] = useState(false);
  const people = s.people.everyone;
  const at = new Date(update.created_at);
  if (editing)
    return (
      <UpdateComposer s={s} project={project} update={update} onDone={() => setEditing(false)} />
    );
  return (
    <ChannelMessage
      className="-mx-3"
      avatar={<TaskPersonFace userId={update.author_user_id} people={people} size="sm" />}
      name={who(people, update.author_user_id)}
      badge={
        <span className="flex min-w-0 items-center gap-1.5">
          {onProject ? (
            <Button variant="quiet" size="sm" onClick={onProject}>
              {project.name}
            </Button>
          ) : null}
          <HealthMark health={update.health} />
          <Text size="meta" tone="muted">
            {healthNames[update.health]}
          </Text>
        </span>
      }
      time={dayFormat.format(at)}
      timeFull={fullFormat.format(at)}
      dateTime={update.created_at}
      tools={
        <MessageTools
          tools={[
            ...(update.can_edit
              ? [
                  {
                    id: "edit",
                    icon: Pencil,
                    label: "Edit",
                    quick: true,
                    onSelect: () => setEditing(true),
                  },
                ]
              : []),
            {
              id: "copy",
              icon: Copy,
              label: "Copy",
              onSelect: () => void navigator.clipboard.writeText(update.body),
            },
            ...(update.can_edit
              ? [
                  {
                    id: "delete",
                    icon: Trash2,
                    label: "Delete",
                    danger: true,
                    onSelect: () =>
                      void s.confirm({
                        title: "Delete update?",
                        what: "This update goes for good.",
                        onConfirm: async () => {
                          await tasksAPI.deleteProjectUpdate(s.place, update.id);
                          s.work.reload(["updates", "projects"]);
                        },
                      }),
                  },
                ]
              : []),
          ]}
        />
      }
    >
      <TaskTextEditor
        key={update.edited_at ?? update.id}
        spaceId={s.place}
        markdown={update.body}
        editable={false}
        size="comment"
        label="Update"
      />
    </ChannelMessage>
  );
}
