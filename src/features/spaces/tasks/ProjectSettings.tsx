import {
  Archive,
  Columns3,
  Download,
  Pencil,
  Plus,
  SlidersHorizontal,
  Tag,
  Trash2,
  Upload,
  Users,
} from "lucide-react";
import { useState } from "react";
import {
  Button,
  ChoiceTile,
  Input,
  ListRow,
  MenuItem,
  Popover,
  PopoverContent,
  PopoverTrigger,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Switch,
  Textarea,
  WorkspaceOverlay,
  projectIconNames,
  projectIcons,
  useConfirmDelete,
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
  type TaskLabel,
  type TaskTemplate,
} from "./task_types";
import { exportTasks, importTasks } from "./project_transfer";
import { failed } from "./task_errors";
import { FieldDialog, fieldKindNames } from "./ProjectFieldDialog";
import { ProjectColumnsSection } from "./ProjectColumnsSection";
import { ProjectMembersSection } from "./ProjectMembersSection";
import { ProjectRepositorySection } from "./ProjectRepositorySection";
import { TemplateDialog } from "./ProjectTemplateDialog";
import { LabelsPage } from "./LabelsPage";
import { orderedFields } from "./TaskDraftChips";
import {
  useSettingsDraft,
  useSettingsDraftsHost,
} from "@/features/spaces/components/SettingsDrafts";
import { DesktopSettingsFrame } from "@/features/settings";

type ProjectPage = "general" | "people" | "workflow" | "labels";

const projectPages = [
  { id: "general", label: "General", icon: SlidersHorizontal },
  { id: "people", label: "People", icon: Users },
  { id: "workflow", label: "Workflow", icon: Columns3 },
  { id: "labels", label: "Labels", icon: Tag },
] as const;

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
  const field = useSettingsDraft({ id: `project-${label}`, value, onSave });
  return (
    <div className="w-60">
      <Input
        aria-label={label}
        value={field.value}
        maxLength={maxLength}
        onChange={(event) =>
          field.change(transform ? transform(event.target.value) : event.target.value)
        }
        onKeyDown={(event) => {
          if (event.key === "Enter") field.submit();
        }}
      />
    </div>
  );
}

function SavedTextarea({
  label,
  value,
  maxLength,
  onSave,
}: {
  label: string;
  value: string;
  maxLength: number;
  onSave(value: string): Promise<unknown>;
}) {
  const field = useSettingsDraft({ id: `project-${label}`, value, onSave });
  return (
    <Textarea
      aria-label={label}
      value={field.value}
      maxLength={maxLength}
      rows={3}
      placeholder="Add a description for this project…"
      onChange={(event) => field.change(event.target.value)}
    />
  );
}

export function ProjectSettings({
  spaceId,
  project,
  setup,
  tasks,
  labels,
  onLabelMade,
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
  labels: TaskLabel[];
  onLabelMade(): void;
  onDone(): void;
  onDelete(): void;
}) {
  const [editing, setEditing] = useState<ProjectField | "new" | null>(null);
  const [iconOpen, setIconOpen] = useState(false);
  const [template, setTemplate] = useState<TaskTemplate | "new" | null>(null);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();
  const columns = setup?.columns ?? defaultColumns;
  const fields = setup?.fields ?? [];
  const templates = setup?.templates ?? [];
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
  const saveTemplates = (next: Omit<TaskTemplate, "position">[]) => update({ templates: next });
  const Icon = setup?.icon ? projectIcons[setup.icon] : undefined;
  const [page, setPage] = useState<ProjectPage>("general");
  const drafts = useSettingsDraftsHost(onDone);
  const name = `${project.name} preferences`;

  return (
    <WorkspaceOverlay open onClose={drafts.close} ariaLabel={name} size="compact">
      {drafts.provide(
        <DesktopSettingsFrame
          presentation="overlay"
          ariaLabel={name}
          title={projectPages.find((item) => item.id === page)?.label}
          activeId={page}
          navigationLabel="Preferences sections"
          items={projectPages}
          onSelect={setPage}
          onClose={drafts.close}
          saveBar={drafts.bar}
        >
          <RowGroupStack>
            {page === "general" ? (
              <>
                <SettingsSection>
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
                  <SettingsRow label="Description" stacked>
                    <SavedTextarea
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
                <ProjectRepositorySection
                  spaceId={spaceId}
                  project={project}
                  manage={manage}
                />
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
              </>
            ) : null}

            {page === "people" ? (
              <ProjectMembersSection spaceId={spaceId} project={project} people={people} me={me} />
            ) : null}

            {page === "workflow" ? (
              <>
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
                                <MenuItem
                                  icon={Pencil}
                                  label="Edit"
                                  onSelect={() => setEditing(field)}
                                />
                                <MenuItem
                                  icon={Trash2}
                                  label="Delete"
                                  danger
                                  onSelect={() =>
                                    void saveFields(
                                      fields.filter((item) => item.id !== field.id),
                                    ).catch(() => undefined)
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

                <SettingsSection
                  title="Templates"
                  action={
                    manage
                      ? { label: "New template", icon: Plus, onSelect: () => setTemplate("new") }
                      : undefined
                  }
                >
                  {templates.length ? (
                    templates.map((item) => (
                      <ListRow
                        key={item.id}
                        label={item.name}
                        description={item.title || undefined}
                        onOpen={manage ? () => setTemplate(item) : undefined}
                        menu={
                          manage ? (
                            <>
                              <MenuItem
                                icon={Pencil}
                                label="Edit"
                                onSelect={() => setTemplate(item)}
                              />
                              <MenuItem
                                icon={Trash2}
                                label="Delete"
                                danger
                                onSelect={() =>
                                  void confirm({
                                    title: `Delete ${item.name}?`,
                                    what: "Tasks already made from it stay as they are.",
                                    onConfirm: async () => {
                                      await saveTemplates(
                                        templates.filter((other) => other.id !== item.id),
                                      );
                                    },
                                  })
                                }
                              />
                            </>
                          ) : undefined
                        }
                      />
                    ))
                  ) : (
                    <ListRow label="No templates yet" />
                  )}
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
              </>
            ) : null}
            {page === "labels" ? (
              <LabelsPage spaceId={spaceId} labels={labels} tasks={tasks} onChanged={onLabelMade} />
            ) : null}
          </RowGroupStack>
        </DesktopSettingsFrame>,
      )}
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
      {template ? (
        <TemplateDialog
          spaceId={spaceId}
          start={template === "new" ? undefined : template}
          fields={orderedFields(fields)}
          labels={labels}
          onLabelMade={onLabelMade}
          onSave={(saved) =>
            saveTemplates(
              template === "new"
                ? [...templates, saved]
                : templates.map((item) => (item.id === saved.id ? saved : item)),
            )
          }
          onClose={() => setTemplate(null)}
        />
      ) : null}
      {confirmDialog}
    </WorkspaceOverlay>
  );
}
