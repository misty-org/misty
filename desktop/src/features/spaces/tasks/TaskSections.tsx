import {
  Ban,
  CopyCheck,
  FileText,
  Image,
  Link2,
  OctagonAlert,
  Paperclip,
  Plus,
  Trash2,
} from "lucide-react";
import { useRef, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  Input,
  ListRow,
  MenuItem,
  Popover,
  PopoverContent,
  PopoverTrigger,
  RingMeter,
  SectionHeading,
  TaskRow,
  TaskStatusMark,
} from "@misty-ui/desktop";
import { pickFiles } from "@/shared/lib/filePick";
import { spaceAttachmentsAPI } from "@/features/spaces/api/attachments";
import { failed } from "./taskErrors";
import { tasksAPI } from "./tasksApi";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import { taskFacts } from "./TaskFacts";
import { isImageType } from "@misty/work/tasks/taskWriting";
import {
  relationKind,
  type SpaceTask,
  type TaskAttachment,
  type TaskLabel,
  type TaskRelation,
  type TaskRelationKind,
} from "@misty/work/tasks/taskTypes";

export function TaskSubtasks({
  subtasks,
  people,
  labels,
  editable,
  adding,
  onAdding,
  onCreate,
  onOpen,
  menu,
}: {
  subtasks: SpaceTask[];
  people: TaskPeople;
  labels: TaskLabel[];
  editable: boolean;
  adding: boolean;
  onAdding(adding: boolean): void;
  onCreate(title: string): Promise<unknown>;
  onOpen(task: SpaceTask): void;
  menu(task: SpaceTask): React.ReactNode;
}) {
  const setAdding = onAdding;
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const done = subtasks.filter((task) => task.status === "done").length;
  const counted = subtasks.filter((task) => task.status !== "canceled").length;
  const add = async () => {
    const title = draft.trim();
    if (!title || busy) return;
    setBusy(true);
    try {
      await onCreate(title);
      setDraft("");
    } catch (error) {
      failed("The subtask couldn't be made.")(error);
    } finally {
      setBusy(false);
    }
  };
  const step = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const keys: Record<string, number> = { j: 1, ArrowDown: 1, k: -1, ArrowUp: -1 };
    if (!(event.key in keys) || (event.target as HTMLElement).closest("input")) return;
    const rows = Array.from(list.current?.querySelectorAll<HTMLElement>("[data-task-open]") ?? []);
    const at = rows.indexOf(document.activeElement as HTMLElement);
    const next = rows[Math.min(rows.length - 1, Math.max(0, at + keys[event.key]))];
    if (next) {
      event.preventDefault();
      event.stopPropagation();
      next.focus();
    }
  };
  return (
    <section aria-label="Subtasks" className="flex flex-col" data-task-section="subtasks">
      <SectionHeading
        title="Subtasks"
        as="h3"
        kind="label"
        mark={counted ? <RingMeter value={done / counted} high={1} /> : undefined}
        count={counted ? undefined : 0}
        action={
          editable
            ? { label: "Add subtask", icon: Plus, onSelect: () => setAdding(true) }
            : undefined
        }
      />
      {subtasks.length ? (
        <div className="-mx-2 flex flex-col">
          <div ref={list} className="flex flex-col" onKeyDown={step}>
            {counted ? <span className="sr-only">{`${done} of ${counted} done`}</span> : null}
            {subtasks.map((task) => (
              <TaskRow
                key={task.id}
                {...taskFacts(task, people, labels)}
                status={task.status}
                onOpen={() => onOpen(task)}
                menu={() => menu(task)}
                data-task-id={task.id}
              />
            ))}
          </div>
        </div>
      ) : null}
      {adding ? (
        <div className="flex items-center gap-2 px-2 pt-1">
          <TaskStatusMark status="todo" bare />
          <Input
            variant="bare"
            autoFocus
            value={draft}
            placeholder="Subtask title…"
            aria-label="Subtask title"
            maxLength={240}
            disabled={busy}
            onChange={(event) => setDraft(event.target.value)}
            onBlur={() => {
              if (!draft.trim()) setAdding(false);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                void add();
              } else if (event.key === "Escape") {
                event.preventDefault();
                event.stopPropagation();
                setDraft("");
                setAdding(false);
              }
            }}
          />
          <Button
            variant="quiet"
            size="sm"
            disabled={!draft.trim() || busy}
            onClick={() => void add()}
          >
            Add
          </Button>
        </div>
      ) : null}
    </section>
  );
}

const relationGroups: { kind: TaskRelationKind; title: string; icon: typeof Ban }[] = [
  { kind: "blocked_by", title: "Blocked by", icon: Ban },
  { kind: "blocks", title: "Blocks", icon: OctagonAlert },
  { kind: "related", title: "Related", icon: Link2 },
  { kind: "duplicate", title: "Duplicate of", icon: CopyCheck },
  { kind: "duplicated_by", title: "Duplicated by", icon: CopyCheck },
];

export function RelationPicker({
  task,
  candidates,
  kind,
  onKind,
  onPick,
  trigger,
  open,
  onOpenChange,
}: {
  task: SpaceTask;
  candidates: SpaceTask[];
  kind: TaskRelationKind | "parent";
  onKind?(kind: TaskRelationKind): void;
  onPick(other: SpaceTask): void;
  trigger: React.ReactElement;
  open: boolean;
  onOpenChange(open: boolean): void;
}) {
  const options = candidates.filter((item) => item.id !== task.id);
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent kind="flush" size="lg" align="end">
        <Command label={kind === "parent" ? "Set parent task" : "Link a task"} loop>
          <CommandInput
            placeholder={kind === "parent" ? "Set parent task…" : "Find a task…"}
            aria-label={kind === "parent" ? "Set parent task" : "Find a task"}
          />
          <CommandList className="max-h-80 p-1">
            <CommandEmpty>No tasks match</CommandEmpty>
            {options.map((item) => (
              <CommandItem
                key={item.id}
                value={item.id}
                keywords={[item.key, item.title]}
                icon={<TaskStatusMark status={item.status} bare />}
                label={`${item.key} ${item.title}`}
                onSelect={() => {
                  onPick(item);
                  onOpenChange(false);
                }}
              />
            ))}
          </CommandList>
          {kind !== "parent" && onKind ? (
            <div className="p-1.5">
              <ChoiceGroup
                label="Kind of link"
                fill
                size="sm"
                value={kind}
                onChange={(value) => onKind(value)}
                options={relationGroups
                  .filter((group) => group.kind !== "duplicated_by")
                  .map((group) => ({ value: group.kind, label: group.title }))}
              />
            </div>
          ) : null}
        </Command>
      </PopoverContent>
    </Popover>
  );
}

export function TaskRelations({
  spaceId,
  task,
  relations,
  candidates,
  people,
  editable,
  picker,
  onPicker,
  onOpenTask,
  onSetParent,
  onDuplicateOf,
  onChanged,
}: {
  spaceId: string;
  task: SpaceTask;
  relations: TaskRelation[];
  candidates: SpaceTask[];
  people: TaskPeople;
  editable: boolean;
  picker: TaskRelationKind | "parent" | null;
  onPicker(kind: TaskRelationKind | "parent" | null): void;
  onOpenTask(taskId: string): void;
  onSetParent(other: SpaceTask): void;
  /** Closes this task as the same as another one. */
  onDuplicateOf(other: SpaceTask): void;
  onChanged(): void;
}) {
  const linked = new Set(relations.map((relation) => relation.task.id));
  const add = (other: SpaceTask) => {
    if (picker === "parent") {
      onSetParent(other);
      return;
    }
    if (picker === "duplicate") {
      onDuplicateOf(other);
      return;
    }
    void tasksAPI
      .addRelation(spaceId, task.id, other.id, picker ?? "related")
      .then(onChanged, failed("The link couldn't be added."));
  };
  const remove = (relation: TaskRelation) =>
    void tasksAPI
      .removeRelation(spaceId, task.id, relation.id)
      .then(onChanged, failed("The link couldn't be removed."));
  return (
    <section aria-label="Relations" className="flex flex-col" data-task-section="relations">
      <div className="flex items-center">
        <div className="min-w-0 flex-1">
          <SectionHeading title="Relations" as="h3" kind="label" count={relations.length} />
        </div>
        {editable ? (
          <RelationPicker
            task={task}
            candidates={candidates.filter(
              (item) =>
                (picker === "parent" ? item.id !== task.parent_task_id : !linked.has(item.id)) &&
                item.parent_task_id !== task.id,
            )}
            kind={picker ?? "related"}
            onKind={(kind) => onPicker(kind)}
            onPick={add}
            open={picker !== null}
            onOpenChange={(open) => onPicker(open ? (picker ?? "related") : null)}
            trigger={
              <Button variant="quiet" size="sm" icon={Plus} data-task-field="relations">
                Link task
              </Button>
            }
          />
        ) : null}
      </div>
      {relationGroups.map((group) => {
        const items = relations.filter((relation) => relationKind(relation) === group.kind);
        if (!items.length) return null;
        return (
          <div key={group.kind} className="flex flex-col">
            <SectionHeading title={group.title} as="h3" kind="label" />
            <div className="-mx-2 flex flex-col">
              {items.map((relation) => (
                <TaskRow
                  key={relation.id}
                  taskKey={relation.task.key}
                  title={relation.task.title}
                  status={relation.task.status}
                  priority={relation.task.priority}
                  assignee={
                    <TaskPersonFace userId={relation.task.assignee_user_id} people={people} />
                  }
                  onOpen={() => onOpenTask(relation.task.id)}
                  menu={
                    editable ? (
                      <MenuItem
                        icon={Trash2}
                        label="Remove link"
                        onSelect={() => remove(relation)}
                      />
                    ) : undefined
                  }
                />
              ))}
            </div>
          </div>
        );
      })}
    </section>
  );
}

function sizeWords(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}

export function TaskFiles({
  spaceId,
  task,
  attachments,
  editable,
  me,
  onUpload,
  onChanged,
}: {
  spaceId: string;
  task: SpaceTask;
  attachments: TaskAttachment[];
  editable: boolean;
  me: string;
  onUpload(files: File[]): void;
  onChanged(): void;
}) {
  const remove = (file: TaskAttachment) =>
    void tasksAPI
      .detach(spaceId, task.id, file.id)
      .then(onChanged, failed("The file couldn't be removed."));
  if (!attachments.length && !editable) return null;
  return (
    <section aria-label="Files" className="flex flex-col" data-task-section="files">
      <SectionHeading
        title="Files"
        as="h3"
        kind="label"
        count={attachments.length}
        action={
          editable
            ? {
                label: "Attach files",
                icon: Paperclip,
                onSelect: () =>
                  void pickFiles({ title: "Attach files", multiple: true }).then((list) => {
                    if (list.length) onUpload(list);
                  }),
              }
            : undefined
        }
      />
      {attachments.length ? (
        <div className="-mx-2 flex flex-col">
          {attachments.map((file) => (
            <ListRow
              key={file.id}
              leading={isImageType(file.mime_type) ? Image : FileText}
              label={file.name}
              description={sizeWords(file.byte_size)}
              onOpen={() =>
                void spaceAttachmentsAPI
                  .downloadAttachment(spaceId, file.id, file.name)
                  .catch(failed("The file couldn't be downloaded."))
              }
              menu={
                editable && (file.uploader_user_id === me || task.can_manage) ? (
                  <MenuItem icon={Trash2} label="Remove" danger onSelect={() => remove(file)} />
                ) : undefined
              }
            />
          ))}
        </div>
      ) : null}
    </section>
  );
}
