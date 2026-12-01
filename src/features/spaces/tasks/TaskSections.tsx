import { Ban, Copy, FileText, Image, Link2, OctagonAlert, Paperclip, Plus, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FileInput,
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
  notify,
} from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { spaceAttachmentsApi } from "../api/attachments";
import { tasksApi } from "./tasks_api";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { taskFacts } from "./TaskFacts";
import { isImageType } from "./task_files";
import {
  relationKind,
  type SpaceTask,
  type TaskAttachment,
  type TaskLabel,
  type TaskLink,
  type TaskRelation,
  type TaskRelationKind,
} from "./task_types";

const failed = (fallback: string) => (error: unknown) =>
  notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });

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
        mark={counted ? <RingMeter value={done / counted} high={1} /> : undefined}
        count={counted ? undefined : 0}
        action={
          editable
            ? { label: "Add subtask", icon: Plus, onSelect: () => setAdding(true) }
            : undefined
        }
      />
      <div ref={list} className="flex flex-col" onKeyDown={step}>
        {counted ? (
          <span className="sr-only">{`${done} of ${counted} done`}</span>
        ) : null}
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
          <Button variant="quiet" size="sm" disabled={!draft.trim() || busy} onClick={() => void add()}>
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
];

export const relationNames: Record<TaskRelationKind, string> = {
  blocked_by: "Blocked by",
  blocks: "Blocks",
  related: "Related",
};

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
                options={relationGroups.map((group) => ({ value: group.kind, label: group.title }))}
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
  onChanged(): void;
}) {
  const linked = new Set(relations.map((relation) => relation.task.id));
  const add = (other: SpaceTask) => {
    if (picker === "parent") {
      onSetParent(other);
      return;
    }
    void tasksApi
      .addRelation(spaceId, task.id, other.id, picker ?? "related")
      .then(onChanged, failed("The link couldn't be added."));
  };
  const remove = (relation: TaskRelation) =>
    void tasksApi
      .removeRelation(spaceId, task.id, relation.id)
      .then(onChanged, failed("The link couldn't be removed."));
  return (
    <section aria-label="Relations" className="flex flex-col" data-task-section="relations">
      <div className="flex items-center">
        <div className="min-w-0 flex-1">
          <SectionHeading title="Relations" as="h3" count={relations.length} />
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
            {items.map((relation) => (
              <TaskRow
                key={relation.id}
                taskKey={relation.task.key}
                title={relation.task.title}
                status={relation.task.status}
                priority={relation.task.priority}
                assignee={
                  <PersonOrAgentFace
                    userId={relation.task.assignee_user_id}
                    agentId={relation.task.assignee_agent_id}
                    people={people}
                  />
                }
                onOpen={() => onOpenTask(relation.task.id)}
                menu={
                  editable ? (
                    <MenuItem icon={Trash2} label="Remove link" onSelect={() => remove(relation)} />
                  ) : undefined
                }
              />
            ))}
          </div>
        );
      })}
    </section>
  );
}

function linkHost(url: string) {
  try {
    const parsed = new URL(url);
    if (parsed.protocol === "http:" || parsed.protocol === "https:")
      return parsed.host.replace(/^www\./, "");
    return parsed.protocol.replace(/:$/, "");
  } catch {
    return url;
  }
}

export function AddLinkDialog({
  onAdd,
  onClose,
}: {
  onAdd(url: string, title: string): Promise<unknown>;
  onClose(): void;
}) {
  const [url, setUrl] = useState("");
  const [title, setTitle] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    const raw = url.trim();
    if (!raw || busy) return;
    const href = /^[a-z][a-z0-9+.-]*:/i.test(raw) ? raw : `https://${raw}`;
    setBusy(true);
    setError("");
    try {
      await onAdd(href, title.trim());
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The link couldn't be added.");
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Add link</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Link" error={error || undefined}>
            <Input
              autoFocus
              value={url}
              placeholder="https://"
              onChange={(event) => setUrl(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void submit();
              }}
            />
          </Field>
          <Field label="Title">
            <Input
              value={title}
              maxLength={200}
              onChange={(event) => setTitle(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void submit();
              }}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!url.trim() || busy} onClick={() => void submit()}>
            Add link
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function TaskLinks({
  spaceId,
  task,
  links,
  editable,
  onAdd,
  onChanged,
}: {
  spaceId: string;
  task: SpaceTask;
  links: TaskLink[];
  editable: boolean;
  onAdd(): void;
  onChanged(): void;
}) {
  const remove = (link: TaskLink) =>
    void tasksApi
      .removeLink(spaceId, task.id, link.id)
      .then(onChanged, failed("The link couldn't be removed."));
  const copy = (link: TaskLink) =>
    void navigator.clipboard.writeText(link.url).then(
      () => notify({ message: "Link copied" }),
      () => notify({ message: "The link couldn't be copied", tone: "error" }),
    );
  if (!links.length && !editable) return null;
  return (
    <section aria-label="Links" className="flex flex-col" data-task-section="links">
      <SectionHeading
        title="Links"
        as="h3"
        count={links.length}
        action={editable ? { label: "Add link", icon: Plus, onSelect: onAdd } : undefined}
      />
      {links.map((link) => (
        <ListRow
          key={link.id}
          label={link.title || linkHost(link.url)}
          description={link.title ? linkHost(link.url) : undefined}
          onOpen={() => void openExternalLink(link.url)}
          menu={
            <>
              <MenuItem icon={Copy} label="Copy link" onSelect={() => copy(link)} />
              {editable ? (
                <MenuItem icon={Trash2} label="Remove" danger onSelect={() => remove(link)} />
              ) : null}
            </>
          }
        />
      ))}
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
  const picker = useRef<HTMLInputElement>(null);
  const remove = (file: TaskAttachment) =>
    void tasksApi
      .detach(spaceId, task.id, file.id)
      .then(onChanged, failed("The file couldn't be removed."));
  if (!attachments.length && !editable) return null;
  return (
    <section aria-label="Files" className="flex flex-col" data-task-section="files">
      <SectionHeading
        title="Files"
        as="h3"
        count={attachments.length}
        action={
          editable
            ? { label: "Attach files", icon: Paperclip, onSelect: () => picker.current?.click() }
            : undefined
        }
      />
      <FileInput
        ref={picker}
        multiple
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          event.target.value = "";
          if (files.length) onUpload(files);
        }}
      />
      {attachments.map((file) => (
        <ListRow
          key={file.id}
          leading={isImageType(file.mime_type) ? Image : FileText}
          label={file.name}
          description={sizeWords(file.byte_size)}
          onOpen={() =>
            void spaceAttachmentsApi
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
    </section>
  );
}
