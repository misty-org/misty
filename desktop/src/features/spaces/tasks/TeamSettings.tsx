import {
  Columns3,
  Download,
  Pencil,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  Tag,
  Trash2,
  Upload,
  Users,
} from "lucide-react";
import { useState } from "react";
import {
  Button,
  IconButton,
  Input,
  ListRow,
  MenuItem,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Switch,
  Textarea,
  WorkspaceOverlay,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { tasksAPI } from "./tasksApi";
import { fieldIcons } from "./TaskFieldValue";
import { type TaskPeople } from "./TaskFace";
import {
  defaultColumns,
  type ColumnKind,
  type TeamField,
  type TeamSetup,
  type SpaceTeam,
  type SpaceTask,
  type TaskLabel,
  type TaskTemplate,
} from "@misty/core/tasks/taskTypes";
import { exportTasks, importTasks } from "./teamTransfer";
import { failed } from "./taskErrors";
import { withSaved } from "@misty/core/tasks/teamSetup";
import { typedTeamKey } from "@misty/core/tasks/teamSource";
import { fieldKindNames, orderedFields } from "@misty/core/tasks/taskFields";
import { FieldDialog } from "./TeamFieldDialog";
import { TeamColumnsSection } from "./TeamColumnsSection";
import { TeamMembersSection } from "./TeamMembersSection";
import { ProjectRepositorySection } from "@features/spaces/code-review/ProjectRepositorySection";
import { TemplateDialog } from "./TeamTemplateDialog";
import { LabelsList } from "@features/spaces/code-review/LabelsList";
import { TeamPlanningSection } from "./TeamPlanningSection";
import { ToneIconPicker } from "./ToneIconPicker";
import { TeamMark } from "./ToneIcon";
import {
  useSettingsDraft,
  useSettingsDraftsHost,
} from "@features/spaces/components/SettingsDrafts";
import { PlaceRules } from "@features/spaces/permissions";
import { DesktopSettingsFrame } from "@features/settings";

type TeamPage = "general" | "people" | "planning" | "workflow" | "labels";

const teamPages = [
  { id: "general", label: "General", icon: SlidersHorizontal },
  { id: "people", label: "People", icon: Users },
  { id: "planning", label: "Planning", icon: RefreshCw },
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
  const field = useSettingsDraft({ id: `team-${label}`, value, onSave });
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
  const field = useSettingsDraft({ id: `team-${label}`, value, onSave });
  return (
    <Textarea
      aria-label={label}
      value={field.value}
      maxLength={maxLength}
      rows={3}
      placeholder="Add a description for this team…"
      onChange={(event) => field.change(event.target.value)}
    />
  );
}

export function TeamSettings({
  spaceId,
  team,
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
  team: SpaceTeam;
  setup: TeamSetup | undefined;
  tasks: SpaceTask[];
  people: TaskPeople;
  me: string;
  labels: TaskLabel[];
  onLabelMade(): void;
  onDone(): void;
  onDelete(): void;
}) {
  const [editing, setEditing] = useState<TeamField | "new" | null>(null);
  const [makingLabel, setMakingLabel] = useState(false);
  const [template, setTemplate] = useState<TaskTemplate | "new" | null>(null);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();
  const columns = setup?.columns ?? defaultColumns;
  const fields = setup?.fields ?? [];
  const templates = setup?.templates ?? [];
  const manage = team.can_manage;
  const update = (input: Parameters<typeof tasksAPI.updateSetup>[2]) =>
    tasksAPI.updateSetup(spaceId, team.id, input).catch((error: unknown) => {
      failed("That change didn't save.")(error);
      throw error;
    });
  const saveColumns = (next: { id: string; name: string; kind: ColumnKind }[]) =>
    void update({
      columns: next.map((column) => ({ id: column.id, name: column.name, kind: column.kind })),
    }).catch(() => undefined);
  const saveFields = (next: Omit<TeamField, "position">[]) => update({ fields: next });
  const saveTemplates = (next: Omit<TaskTemplate, "position">[]) => update({ templates: next });
  const [page, setPage] = useState<TeamPage>("general");
  const drafts = useSettingsDraftsHost(onDone);
  const name = `${team.name} preferences`;

  return (
    <WorkspaceOverlay open onClose={drafts.close} ariaLabel={name} size="compact">
      {drafts.provide(
        <DesktopSettingsFrame
          presentation="overlay"
          ariaLabel={name}
          title={teamPages.find((item) => item.id === page)?.label}
          activeId={page}
          navigationLabel="Preferences sections"
          items={teamPages}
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
                      value={team.name}
                      maxLength={80}
                      onSave={(name) => tasksAPI.updateTeam(spaceId, team.id, { name })}
                    />
                  </SettingsRow>
                  <SettingsRow
                    label="Key"
                    description={`Starts every task's key, such as ${team.key}-123`}
                  >
                    <SavedInput
                      label="Key"
                      value={team.key}
                      maxLength={5}
                      transform={typedTeamKey}
                      onSave={(key) => tasksAPI.updateTeam(spaceId, team.id, { key })}
                    />
                  </SettingsRow>
                  <SettingsRow label="Description" stacked>
                    <SavedTextarea
                      label="Description"
                      value={team.description}
                      maxLength={4000}
                      onSave={(description) =>
                        tasksAPI.updateTeam(spaceId, team.id, { description })
                      }
                    />
                  </SettingsRow>
                  <SettingsRow label="Icon">
                    <ToneIconPicker
                      label="Team"
                      icon={setup?.icon ?? ""}
                      tone={setup?.tone ?? 0}
                      onPick={(next) => void update(next).catch(() => undefined)}
                      trigger={
                        <IconButton
                          label="Team icon"
                          variant="secondary"
                          disabled={!manage || !setup}
                        >
                          <TeamMark setups={setup ? [setup] : []} teamId={team.id} />
                        </IconButton>
                      }
                    />
                  </SettingsRow>
                  <SettingsRow
                    label="Private"
                    description={
                      team.private
                        ? "Only its members see the team and its tasks."
                        : "Everyone in the Space can see the team and join it."
                    }
                  >
                    <Switch
                      aria-label="Private"
                      disabled={!manage}
                      checked={team.private}
                      onCheckedChange={(on) =>
                        void tasksAPI
                          .updateTeam(spaceId, team.id, { private: on })
                          .catch(failed("That change didn't save."))
                      }
                    />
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
                <PlaceRules
                  key={String(team.private)}
                  spaceId={spaceId}
                  kind="team"
                  placeId={team.id}
                />
                <ProjectRepositorySection spaceId={spaceId} team={team} manage={manage} />
                {manage ? (
                  <SettingsSection title="Danger zone">
                    <SettingsRow label="Archive team">
                      <Button
                        variant="secondary"
                        onClick={() =>
                          void tasksAPI
                            .updateTeam(spaceId, team.id, { archived: true })
                            .then(onDone, failed("The team couldn't be archived."))
                        }
                      >
                        Archive
                      </Button>
                    </SettingsRow>
                    <SettingsRow label="Delete team">
                      <Button variant="danger" onClick={onDelete}>
                        Delete
                      </Button>
                    </SettingsRow>
                  </SettingsSection>
                ) : null}
              </>
            ) : null}

            {page === "people" ? (
              <TeamMembersSection spaceId={spaceId} team={team} people={people} me={me} />
            ) : null}

            {page === "planning" ? (
              <TeamPlanningSection setup={setup} manage={manage} onChange={update} />
            ) : null}

            {page === "workflow" ? (
              <>
                <TeamColumnsSection columns={columns} manage={manage} onSave={saveColumns} />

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
                    description="Every task in this team, as a JSON file."
                  >
                    <Button
                      variant="secondary"
                      icon={Download}
                      onClick={() => exportTasks(team, tasks, labels)}
                    >
                      Export
                    </Button>
                  </SettingsRow>
                  <SettingsRow
                    label="Import tasks"
                    description="Tasks from a JSON file, such as one exported from here."
                  >
                    <Button
                      variant="secondary"
                      icon={Upload}
                      disabled={!manage}
                      onClick={() => void importTasks(spaceId, team, labels)}
                    >
                      Import
                    </Button>
                  </SettingsRow>
                </SettingsSection>
              </>
            ) : null}
            {page === "labels" ? (
              <SettingsSection
                title="Labels"
                description="Every team in the Space shares these."
                action={{ label: "New label", icon: Plus, onSelect: () => setMakingLabel(true) }}
              >
                <LabelsList
                  spaceId={spaceId}
                  labels={labels}
                  tasks={tasks}
                  making={makingLabel}
                  onMaking={setMakingLabel}
                  onChanged={onLabelMade}
                />
              </SettingsSection>
            ) : null}
          </RowGroupStack>
        </DesktopSettingsFrame>,
      )}
      {editing ? (
        <FieldDialog
          start={editing === "new" ? undefined : editing}
          onSave={(field) => saveFields(withSaved<Omit<TeamField, "position">>(fields, field))}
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
            saveTemplates(withSaved<Omit<TaskTemplate, "position">>(templates, saved))
          }
          onClose={() => setTemplate(null)}
        />
      ) : null}
      {confirmDialog}
    </WorkspaceOverlay>
  );
}
