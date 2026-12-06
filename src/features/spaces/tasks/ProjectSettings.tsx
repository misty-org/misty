import { Archive, Download, Pencil, Plus, Trash2, Upload } from "lucide-react";
import { useState } from "react";
import {
  Button,
  ChoiceTile,
  FramedBar,
  Input,
  ListRow,
  MenuItem,
  OptionSelect,
  Popover,
  PopoverContent,
  PopoverTrigger,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  projectIconNames,
  projectIcons,
} from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { fieldIcons } from "./TaskFieldValue";
import { type TaskPeople } from "./TaskFace";
import {
  defaultColumns,
  type ColumnKind,
  type ProjectField,
  type ProjectSetup,
  type SpaceProject,
  type SpaceTask,
} from "./task_types";
import { exportTasks, importTasks } from "./project_transfer";
import { failed } from "./task_errors";
import { FieldDialog, fieldKindNames } from "./ProjectFieldDialog";
import { ProjectColumnsSection } from "./ProjectColumnsSection";
import { ProjectMembersSection } from "./ProjectMembersSection";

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
    if (next && next !== value)
      void onSave(next).catch(failed(`The ${label.toLowerCase()} didn't save.`));
  };
  return (
    <div className="w-60">
      <Input
        aria-label={label}
        value={draft ?? value}
        maxLength={maxLength}
        onChange={(event) =>
          setDraft(transform ? transform(event.target.value) : event.target.value)
        }
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit();
          if (event.key === "Escape") setDraft(null);
        }}
      />
    </div>
  );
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
  const update = (input: Parameters<typeof tasksAPI.updateSetup>[2]) =>
    tasksAPI.updateSetup(spaceId, project.id, input).catch((error: unknown) => {
      failed("That change didn't save.")(error);
      throw error;
    });
  const saveColumns = (next: { id: string; name: string; kind: ColumnKind }[]) =>
    void update({
      columns: next.map((column) => ({ id: column.id, name: column.name, kind: column.kind })),
    }).catch(() => undefined);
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
              <SavedInput
                label="Name"
                value={project.name}
                maxLength={80}
                onSave={(name) => tasksAPI.updateProject(spaceId, project.id, { name })}
              />
            </SettingsRow>
            <SettingsRow
              label="Key"
              description={`Starts every task's key, such as ${project.key}-123`}
            >
              <SavedInput
                label="Key"
                value={project.key}
                maxLength={5}
                transform={(value) => value.toUpperCase().replace(/[^A-Z0-9]/g, "")}
                onSave={(key) => tasksAPI.updateProject(spaceId, project.id, { key })}
              />
            </SettingsRow>
            <SettingsRow label="Description">
              <SavedInput
                label="Description"
                value={project.description}
                maxLength={4000}
                onSave={(description) =>
                  tasksAPI.updateProject(spaceId, project.id, { description })
                }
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
                  <div
                    role="radiogroup"
                    aria-label="Project icon"
                    className="grid grid-cols-8 gap-1"
                  >
                    {projectIconNames.map((name) => {
                      const Glyph = projectIcons[name];
                      return (
                        <ChoiceTile
                          key={name}
                          radio
                          label={name}
                          selected={setup?.icon === name}
                          onSelect={() => {
                            void update({ icon: setup?.icon === name ? "" : name }).catch(
                              () => undefined,
                            );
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
            <SettingsRow
              label="Show subtasks among tasks"
              description="Each person can change this for themselves in Display."
            >
              <Switch
                aria-label="Show subtasks among tasks"
                disabled={!manage}
                checked={setup?.include_subtasks ?? true}
                onCheckedChange={(include_subtasks) =>
                  void update({ include_subtasks }).catch(() => undefined)
                }
              />
            </SettingsRow>
          </SettingsSection>

          <ProjectMembersSection spaceId={spaceId} project={project} people={people} me={me} />

          <ProjectColumnsSection columns={columns} manage={manage} onSave={saveColumns} />

          <SettingsSection
            title="Fields"
            action={
              manage
                ? { label: "New field", icon: Plus, onSelect: () => setEditing("new") }
                : undefined
            }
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
                              void saveFields(fields.filter((item) => item.id !== field.id)).catch(
                                () => undefined,
                              )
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
            {(["branch_opened", "branch_merged"] as const).map((event) => (
              <SettingsRow
                key={event}
                label={
                  event === "branch_opened"
                    ? "A branch names the task"
                    : "Its branch is merged into main"
                }
                disabled={!manage}
              >
                <OptionSelect
                  value={rules.find((rule) => rule.event === event)?.column_id ?? ""}
                  disabled={!manage}
                  onValueChange={(picked) =>
                    void (async () => {
                      let columnId = picked;
                      if (picked.startsWith("kind:")) {
                        const saved = await update({
                          columns: columns.map((column) => ({
                            id: column.id,
                            name: column.name,
                            kind: column.kind,
                          })),
                        });
                        const at = columns.findIndex(
                          (column) => `kind:${column.kind}` === picked && !column.id,
                        );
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
            <SettingsRow
              label="Export tasks"
              description="Every task in this project, as a JSON file."
            >
              <Button
                variant="secondary"
                icon={Download}
                onClick={() => exportTasks(project, tasks, labels)}
              >
                Export
              </Button>
            </SettingsRow>
            <SettingsRow
              label="Import tasks"
              description="Tasks from a JSON file, such as one exported from Kaneo or here."
            >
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
                    void tasksAPI
                      .updateProject(spaceId, project.id, { archived: true })
                      .then(onDone, failed("The project couldn't be archived."))
                  }
                >
                  Archive
                </Button>
              </SettingsRow>
              <SettingsRow label="Delete project">
                <Button variant="danger" onClick={onDelete}>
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
              editing === "new"
                ? [...fields, field]
                : fields.map((item) => (item.id === field.id ? field : item)),
            )
          }
          onClose={() => setEditing(null)}
        />
      ) : null}
    </div>
  );
}
