import { Archive, ArrowDown, ArrowUp, Download, Pencil, Plus, Trash2, Upload } from "lucide-react";
import { useState } from "react";
import {
  Button,
  Checkbox,
  ChoiceTile,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FramedBar,
  IconButton,
  Input,
  ListRow,
  MenuItem,
  OptionSelect,
  Popover,
  PopoverContent,
  PopoverTrigger,
  RowGroupStack,
  RowTools,
  SettingsRow,
  SettingsSection,
  Switch,
  TaskStatusMark,
  Text,
  Textarea,
  notify,
  projectIconNames,
  projectIcons,
  taskStatusName,
} from "@misty/ui";
import { pickFile } from "@/shared/lib/file_pick";
import { tasksApi } from "./tasks_api";
import { fieldIcons } from "./TaskFieldValue";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import {
  defaultColumns,
  type ColumnKind,
  type FieldKind,
  type ProjectField,
  type ProjectSetup,
  type SpaceProject,
  type SpaceTask,
  type TaskPriority,
  type TaskStatus,
} from "./task_types";

const kinds: ColumnKind[] = ["todo", "in_progress", "in_review", "done"];
const fieldKindNames: Record<FieldKind, string> = {
  text: "Text",
  number: "Number",
  date: "Date",
  select: "Dropdown",
  multiselect: "Dropdown, several",
  checkbox: "Checkbox",
};

const failed = (fallback: string) => (error: unknown) =>
  notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });

function SavedInput({
  label,
  value,
  maxLength,
  onSave,
  transform,
}: {
  label: string;
  value: string;
  maxLength: number;
  onSave(value: string): Promise<unknown>;
  transform?(value: string): string;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    if (draft === null) return;
    const next = draft.trim();
    setDraft(null);
    if (next && next !== value) void onSave(next).catch(failed(`The ${label.toLowerCase()} didn't save.`));
  };
  return (
    <div className="w-60">
      <Input
        aria-label={label}
        value={draft ?? value}
        maxLength={maxLength}
        onChange={(event) => setDraft(transform ? transform(event.target.value) : event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit();
          if (event.key === "Escape") setDraft(null);
        }}
      />
    </div>
  );
}

function FieldDialog({
  start,
  onSave,
  onClose,
}: {
  start?: ProjectField;
  onSave(field: Omit<ProjectField, "position">): Promise<unknown>;
  onClose(): void;
}) {
  const [name, setName] = useState(start?.name ?? "");
  const [kind, setKind] = useState<FieldKind>(start?.kind ?? "text");
  const [options, setOptions] = useState((start?.options ?? []).join("\n"));
  const [hidden, setHidden] = useState<string[]>(start?.hidden_options ?? []);
  const [required, setRequired] = useState(start?.required ?? false);
  const [fallback, setFallback] = useState(start?.default_value ?? "");
  const [error, setError] = useState("");
  const choice = kind === "select" || kind === "multiselect";
  const list = options
    .split("\n")
    .map((option) => option.trim())
    .filter((option, index, all) => option && all.indexOf(option) === index);
  const kindsAllowed: FieldKind[] = start
    ? start.kind === "select" || start.kind === "multiselect"
      ? ["select", "multiselect"]
      : [start.kind]
    : (Object.keys(fieldKindNames) as FieldKind[]);
  const save = async () => {
    if (!name.trim()) return;
    if (choice && !list.length) {
      setError("A dropdown needs at least one option.");
      return;
    }
    if (required && !fallback.trim()) {
      setError("A required field needs a default, given to tasks without a value.");
      return;
    }
    try {
      await onSave({
        id: start?.id ?? "",
        name: name.trim(),
        kind,
        options: choice ? list : [],
        hidden_options: choice ? hidden.filter((item) => list.includes(item)) : [],
        required,
        default_value: fallback.trim(),
      });
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The field couldn't be saved.");
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="lg">
        <DialogHeader>
          <DialogTitle>{start ? `Edit ${start.name}` : "New field"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="grid grid-cols-2 gap-3">
            <Field label="Name">
              <Input autoFocus value={name} maxLength={40} onChange={(event) => setName(event.target.value)} />
            </Field>
            <Field label="Type">
              <OptionSelect
                value={kind}
                disabled={kindsAllowed.length === 1}
                onValueChange={(value) => setKind(value as FieldKind)}
                options={kindsAllowed.map((value) => ({ value, label: fieldKindNames[value] }))}
              />
            </Field>
          </div>
          {choice ? (
            <Field label="Options, one a line">
              <Textarea rows={5} value={options} onChange={(event) => setOptions(event.target.value)} />
            </Field>
          ) : null}
          {choice && list.length ? (
            <SettingsSection title="Offered on new picks">
              {list.map((option) => (
                <SettingsRow key={option} label={option}>
                  <Switch
                    aria-label={`Offer ${option}`}
                    checked={!hidden.includes(option)}
                    onCheckedChange={(on) =>
                      setHidden((previous) => (on ? previous.filter((item) => item !== option) : [...previous, option]))
                    }
                  />
                </SettingsRow>
              ))}
            </SettingsSection>
          ) : null}
          <div className="grid grid-cols-2 gap-3">
            <Field label="Default">
              {choice ? (
                <OptionSelect
                  value={fallback}
                  onValueChange={setFallback}
                  options={[{ value: "", label: "None" }, ...list.map((option) => ({ value: kind === "multiselect" ? JSON.stringify([option]) : option, label: option }))]}
                />
              ) : kind === "checkbox" ? (
                <OptionSelect
                  value={fallback}
                  onValueChange={setFallback}
                  options={[
                    { value: "", label: "None" },
                    { value: "true", label: "Checked" },
                    { value: "false", label: "Unchecked" },
                  ]}
                />
              ) : (
                <Input
                  value={fallback}
                  placeholder={kind === "date" ? "YYYY-MM-DD" : undefined}
                  inputMode={kind === "number" ? "decimal" : undefined}
                  onChange={(event) => setFallback(event.target.value)}
                />
              )}
            </Field>
            <Field label="Required">
              <Checkbox checked={required} onCheckedChange={(on) => setRequired(on === true)} aria-label="Required" />
            </Field>
          </div>
          {error ? (
            <Text size="meta" tone="danger" wrap>
              {error}
            </Text>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!name.trim()} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function exportTasks(project: SpaceProject, tasks: SpaceTask[], labels: { id: string; name: string; tone: number }[]) {
  const body = {
    project: { name: project.name, key: project.key, description: project.description, exportedAt: new Date().toISOString() },
    tasks: tasks.map((task) => ({
      key: task.key,
      title: task.title,
      description: task.description,
      status: task.status,
      priority: task.priority,
      startDate: task.start_on ?? null,
      dueDate: task.due_on ?? null,
      labels: task.label_ids
        .map((id) => labels.find((label) => label.id === id))
        .filter(Boolean)
        .map((label) => ({ name: label?.name, color: label?.tone })),
    })),
  };
  const url = URL.createObjectURL(new Blob([JSON.stringify(body, null, 2)], { type: "application/json" }));
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `${project.key.toLowerCase()}-tasks-export.json`;
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

const statuses: TaskStatus[] = ["backlog", "todo", "in_progress", "in_review", "done", "canceled"];
const priorities: TaskPriority[] = ["none", "low", "medium", "high", "urgent"];

function statusFrom(raw: unknown): TaskStatus {
  const text = String(raw ?? "").toLowerCase().replace(/[\s-]+/g, "_");
  if (statuses.includes(text as TaskStatus)) return text as TaskStatus;
  if (text === "to_do" || text === "planned") return text === "planned" ? "backlog" : "todo";
  if (text === "archived") return "done";
  return "todo";
}

async function importTasks(spaceId: string, project: SpaceProject, labels: { id: string; name: string }[]) {
  const file = await pickFile({ accept: ".json" });
  if (!file) return;
  let parsed: { tasks?: unknown[] };
  try {
    parsed = JSON.parse(await file.text()) as { tasks?: unknown[] };
  } catch {
    notify({ message: "That file isn't JSON.", tone: "error" });
    return;
  }
  const rows = Array.isArray(parsed.tasks) ? parsed.tasks : [];
  let made = 0;
  let missed = 0;
  for (const raw of rows) {
    const row = (raw ?? {}) as Record<string, unknown>;
    const title = String(row.title ?? "").trim();
    if (!title) {
      missed++;
      continue;
    }
    const priority = String(row.priority ?? "none").replace("no-priority", "none") as TaskPriority;
    const day = (value: unknown) => (typeof value === "string" && /^\d{4}-\d{2}-\d{2}/.test(value) ? value.slice(0, 10) : undefined);
    const names = Array.isArray(row.labels) ? row.labels.map((label) => String((label as { name?: unknown })?.name ?? label).toLowerCase()) : [];
    try {
      await tasksApi.createTask(spaceId, {
        project_id: project.id,
        title: title.slice(0, 240),
        description: typeof row.description === "string" ? row.description : undefined,
        status: statusFrom(row.status),
        priority: priorities.includes(priority) ? priority : "none",
        start_on: day(row.startDate ?? row.start_on),
        due_on: day(row.dueDate ?? row.due_on),
        label_ids: labels.filter((label) => names.includes(label.name.toLowerCase())).map((label) => label.id),
      });
      made++;
    } catch {
      missed++;
    }
  }
  notify({ message: missed ? `${made} tasks imported, ${missed} couldn't be` : `${made} tasks imported` });
}

export function ProjectSettings({
  spaceId,
  project,
  setup,
  tasks,
  labels,
  people,
  me,
  onDone,
  onDelete,
}: {
  spaceId: string;
  project: SpaceProject;
  setup: ProjectSetup | undefined;
  tasks: SpaceTask[];
  people: TaskPeople;
  me: string;
  labels: { id: string; name: string; tone: number }[];
  onDone(): void;
  onDelete(): void;
}) {
  const [editing, setEditing] = useState<ProjectField | "new" | null>(null);
  const [iconOpen, setIconOpen] = useState(false);
  const columns = setup?.columns ?? defaultColumns;
  const fields = setup?.fields ?? [];
  const rules = setup?.rules ?? [];
  const manage = project.can_manage;
  const update = (input: Parameters<typeof tasksApi.updateSetup>[2]) =>
    tasksApi.updateSetup(spaceId, project.id, input).catch((error: unknown) => {
      failed("That change didn't save.")(error);
      throw error;
    });
  const saveColumns = (next: { id: string; name: string; kind: ColumnKind }[]) =>
    void update({ columns: next.map((column) => ({ id: column.id, name: column.name, kind: column.kind })) }).catch(() => undefined);
  const saveFields = (next: Omit<ProjectField, "position">[]) => update({ fields: next });
  const Icon = setup?.icon ? projectIcons[setup.icon] : undefined;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        start={
          <Text size="control" weight="semibold" tone="bright">
            {`${project.name} settings`}
          </Text>
        }
      >
        <Button variant="secondary" onClick={onDone}>
          Done
        </Button>
      </FramedBar>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
        <RowGroupStack>
          <SettingsSection title="General">
            <SettingsRow label="Name">
              <SavedInput label="Name" value={project.name} maxLength={80} onSave={(name) => tasksApi.updateProject(spaceId, project.id, { name })} />
            </SettingsRow>
            <SettingsRow label="Key" description={`Starts every task's key, such as ${project.key}-123`}>
              <SavedInput
                label="Key"
                value={project.key}
                maxLength={5}
                transform={(value) => value.toUpperCase().replace(/[^A-Z0-9]/g, "")}
                onSave={(key) => tasksApi.updateProject(spaceId, project.id, { key })}
              />
            </SettingsRow>
            <SettingsRow label="Description">
              <SavedInput
                label="Description"
                value={project.description}
                maxLength={4000}
                onSave={(description) => tasksApi.updateProject(spaceId, project.id, { description })}
              />
            </SettingsRow>
            <SettingsRow label="Icon">
              <Popover open={iconOpen} onOpenChange={setIconOpen}>
                <PopoverTrigger asChild>
                  <Button variant="secondary" icon={Icon} disabled={!manage}>
                    {Icon ? "Change" : "Choose"}
                  </Button>
                </PopoverTrigger>
                <PopoverContent size="lg" align="end">
                  <div role="radiogroup" aria-label="Project icon" className="grid grid-cols-8 gap-1">
                    {projectIconNames.map((name) => {
                      const Glyph = projectIcons[name];
                      return (
                        <ChoiceTile
                          key={name}
                          radio
                          label={name}
                          selected={setup?.icon === name}
                          onSelect={() => {
                            void update({ icon: setup?.icon === name ? "" : name }).catch(() => undefined);
                            setIconOpen(false);
                          }}
                        >
                          <Glyph />
                        </ChoiceTile>
                      );
                    })}
                  </div>
                </PopoverContent>
              </Popover>
            </SettingsRow>
            <SettingsRow label="Show subtasks among tasks" description="Each person can change this for themselves in Display.">
              <Switch
                aria-label="Show subtasks among tasks"
                disabled={!manage}
                checked={setup?.include_subtasks ?? true}
                onCheckedChange={(include_subtasks) => void update({ include_subtasks }).catch(() => undefined)}
              />
            </SettingsRow>
            <SettingsRow label="GitHub repository">
              <Text size="control" tone="muted">
                {project.github_repo || "None"}
              </Text>
            </SettingsRow>
            {project.github_repo ? (
              <SettingsRow
                label="Keep issues in step"
                description="Issues become tasks and tasks become issues, with their titles, descriptions, labels, state and comments, through the gh of whoever has Projects open."
              >
                <Switch
                  aria-label="Keep issues in step"
                  disabled={!manage}
                  checked={setup?.issue_sync ?? false}
                  onCheckedChange={(issue_sync) => void update({ issue_sync }).catch(() => undefined)}
                />
              </SettingsRow>
            ) : null}
          </SettingsSection>

          <SettingsSection title="Access">
            <SettingsRow
              label="Who can see it"
              description="The Space's owner and whoever may manage tasks always can. Tasks come off anyone who can't."
            >
              <OptionSelect
                value={setup?.access ?? "everyone"}
                disabled={!manage}
                onValueChange={(value) =>
                  void update(
                    value === "picked"
                      ? { access: "picked", members: setup?.members?.length ? setup.members : [me] }
                      : { access: "everyone" },
                  ).catch(() => undefined)
                }
                options={[
                  { value: "everyone", label: "Everyone in the Space" },
                  { value: "picked", label: "Only people picked" },
                ]}
              />
            </SettingsRow>
            {setup?.access === "picked"
              ? people.members.map((member) => {
                  const picked = (setup.members ?? []).includes(member.user_id);
                  return (
                    <SettingsRow
                      key={member.user_id}
                      sub
                      label={member.user_id === me ? `${member.name} (you)` : member.name}
                    >
                      <span className="flex items-center gap-3">
                        <PersonOrAgentFace userId={member.user_id} people={people} size="xs" />
                        <Checkbox
                          aria-label={`${member.name} can see it`}
                          checked={picked}
                          disabled={!manage || member.user_id === me}
                          onCheckedChange={(on) => {
                            const now = setup.members ?? [];
                            void update({
                              access: "picked",
                              members: on === true ? [...now, member.user_id] : now.filter((id) => id !== member.user_id),
                            }).catch(() => undefined);
                          }}
                        />
                      </span>
                    </SettingsRow>
                  );
                })
              : null}
          </SettingsSection>

          <SettingsSection
            title="Columns"
            action={
              manage
                ? {
                    label: "Add column",
                    icon: Plus,
                    onSelect: () => saveColumns([...columns, { id: "", name: "New column", kind: "todo" }]),
                  }
                : undefined
            }
          >
            {columns.map((column, index) => (
              <SettingsRow
                key={column.id || `new:${index}`}
                label={column.name}
                description={taskStatusName(column.kind)}
              >
                <div className="flex items-center gap-2">
                  <TaskStatusMark status={column.kind} />
                  {manage ? (
                    <>
                      <OptionSelect
                        value={column.kind}
                        onValueChange={(kind) =>
                          saveColumns(columns.map((item, at) => (at === index ? { ...item, kind: kind as ColumnKind } : item)))
                        }
                        options={kinds.map((kind) => ({ value: kind, label: `Counts as ${taskStatusName(kind).toLowerCase()}` }))}
                      />
                      <RowTools>
                        <RenameColumn
                          name={column.name}
                          onRename={(name) => saveColumns(columns.map((item, at) => (at === index ? { ...item, name } : item)))}
                        />
                        <IconButton
                          label="Move up"
                          disabled={index === 0}
                          onClick={() => {
                            const next = [...columns];
                            [next[index - 1], next[index]] = [next[index], next[index - 1]];
                            saveColumns(next);
                          }}
                        >
                          <ArrowUp />
                        </IconButton>
                        <IconButton
                          label="Move down"
                          disabled={index === columns.length - 1}
                          onClick={() => {
                            const next = [...columns];
                            [next[index + 1], next[index]] = [next[index], next[index + 1]];
                            saveColumns(next);
                          }}
                        >
                          <ArrowDown />
                        </IconButton>
                        <IconButton
                          label="Remove column"
                          disabled={columns.length <= 2}
                          onClick={() => saveColumns(columns.filter((_, at) => at !== index))}
                        >
                          <Trash2 />
                        </IconButton>
                      </RowTools>
                    </>
                  ) : null}
                </div>
              </SettingsRow>
            ))}
          </SettingsSection>

          <SettingsSection
            title="Fields"
            action={manage ? { label: "New field", icon: Plus, onSelect: () => setEditing("new") } : undefined}
          >
            {fields.length ? (
              fields.map((field) => {
                const Glyph = fieldIcons[field.kind];
                return (
                  <ListRow
                    key={field.id}
                    leading={Glyph}
                    label={field.name}
                    description={`${fieldKindNames[field.kind]}${field.required ? ", required" : ""}`}
                    menu={
                      manage ? (
                        <>
                          <MenuItem icon={Pencil} label="Edit" onSelect={() => setEditing(field)} />
                          <MenuItem
                            icon={Trash2}
                            label="Delete"
                            danger
                            onSelect={() =>
                              void saveFields(fields.filter((item) => item.id !== field.id)).catch(() => undefined)
                            }
                          />
                        </>
                      ) : undefined
                    }
                  />
                );
              })
            ) : (
              <ListRow label="No fields yet" />
            )}
          </SettingsSection>

          <SettingsSection title="Automations">
            {(["pr_opened", "pr_merged"] as const).map((event) => (
              <SettingsRow
                key={event}
                label={event === "pr_opened" ? "Pull request opened" : "Pull request merged"}
                description={project.github_repo ? undefined : "Link a repository to move tasks with its pull requests."}
                disabled={!project.github_repo || !manage}
              >
                <OptionSelect
                  value={rules.find((rule) => rule.event === event)?.column_id ?? ""}
                  disabled={!project.github_repo || !manage}
                  onValueChange={(picked) =>
                    void (async () => {
                      let columnId = picked;
                      if (picked.startsWith("kind:")) {
                        const saved = await update({
                          columns: columns.map((column) => ({ id: column.id, name: column.name, kind: column.kind })),
                        });
                        const at = columns.findIndex((column) => `kind:${column.kind}` === picked && !column.id);
                        columnId = saved.columns[at]?.id ?? "";
                      }
                      await update({
                        rules: [
                          ...rules.filter((rule) => rule.event !== event),
                          ...(columnId ? [{ event, column_id: columnId }] : []),
                        ],
                      });
                    })().catch(() => undefined)
                  }
                  options={[
                    { value: "", label: "Don't move" },
                    ...columns.map((column) => ({
                      value: column.id || `kind:${column.kind}`,
                      label: `Move to ${column.name}`,
                    })),
                  ]}
                />
              </SettingsRow>
            ))}
          </SettingsSection>

          <SettingsSection title="Tasks">
            <SettingsRow label="Export tasks" description="Every task in this project, as a JSON file.">
              <Button variant="secondary" icon={Download} onClick={() => exportTasks(project, tasks, labels)}>
                Export
              </Button>
            </SettingsRow>
            <SettingsRow label="Import tasks" description="Tasks from a JSON file, such as one exported from Kaneo or here.">
              <Button
                variant="secondary"
                icon={Upload}
                disabled={!manage}
                onClick={() => void importTasks(spaceId, project, labels)}
              >
                Import
              </Button>
            </SettingsRow>
          </SettingsSection>

          {manage ? (
            <SettingsSection title="Danger zone">
              <SettingsRow label="Archive project">
                <Button
                  variant="secondary"
                  icon={Archive}
                  onClick={() =>
                    void tasksApi
                      .updateProject(spaceId, project.id, { archived: true })
                      .then(onDone, failed("The project couldn't be archived."))
                  }
                >
                  Archive
                </Button>
              </SettingsRow>
              <SettingsRow label="Delete project">
                <Button variant="danger" icon={Trash2} onClick={onDelete}>
                  Delete
                </Button>
              </SettingsRow>
            </SettingsSection>
          ) : null}
        </RowGroupStack>
      </div>
      {editing ? (
        <FieldDialog
          start={editing === "new" ? undefined : editing}
          onSave={(field) =>
            saveFields(
              editing === "new" ? [...fields, field] : fields.map((item) => (item.id === field.id ? field : item)),
            )
          }
          onClose={() => setEditing(null)}
        />
      ) : null}
    </div>
  );
}

function RenameColumn({ name, onRename }: { name: string; onRename(name: string): void }) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(name);
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) setDraft(name);
      }}
    >
      <PopoverTrigger asChild>
        <IconButton label="Rename column">
          <Pencil />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent size="sm" align="end">
        <Input
          autoFocus
          aria-label="Column name"
          value={draft}
          maxLength={40}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && draft.trim()) {
              onRename(draft.trim());
              setOpen(false);
            }
          }}
        />
      </PopoverContent>
    </Popover>
  );
}
