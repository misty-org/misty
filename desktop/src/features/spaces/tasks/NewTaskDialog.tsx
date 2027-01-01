import { useState } from "react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  PriorityMark,
  SearchablePicker,
  Switch,
  TaskStatusMark,
  Text,
  Textarea,
  taskPriorityName,
} from "@misty-ui/desktop";
import {
  CalendarDays,
  CalendarRange,
  FolderKanban,
  LayoutTemplate,
  MoreHorizontal,
  Repeat,
} from "lucide-react";
import { tasksAPI } from "./tasksApi";
import { TaskDatePicker } from "./TaskPickers";
import { TaskRepeatPicker } from "./TaskRepeat";
import { TaskTextEditor } from "./TaskTextEditor";
import { ChipRow, FieldChip, LabelsChip } from "./TaskDraftChips";
import { assigneeName, TaskPersonFace, type TaskPeople } from "./TaskFace";
import { assigneeChange, assigneeValue } from "./TaskMenus";
import { assigneeOptions, priorityOptions, statusChoiceOptions } from "./TaskProperties";
import { PlanPickers } from "./TaskPlanProperties";
import { teamIcon, teamOptions, type SpaceName } from "./TeamOptions";
import { recurrenceWords } from "@misty/core/tasks/recurrence";
import {
  statusChoiceChange,
  statusChoiceName,
  statusChoiceValue,
} from "@misty/core/tasks/taskColumns";
import {
  changedDraft,
  draftedTask,
  templatedDraft,
  type TaskDraft,
} from "@misty/core/tasks/taskDraft";
import { orderedFields } from "@misty/core/tasks/taskFields";
import { plainDay } from "@misty/core/tasks/taskDates";
import type { SpaceProject, TeamCycle } from "@misty/core/tasks/projectTypes";
import type {
  TeamSetup,
  SpaceTeam,
  SpaceTask,
  TaskChange,
  TaskLabel,
  TaskPriority,
  TaskTemplate,
} from "@misty/core/tasks/taskTypes";

export interface NewTaskStart {
  /** Where it is made while there is no team yet. */
  spaceId: string;
  /** Empty when there is no team yet: making the task makes one. */
  teamId: string;
  preset: TaskChange;
  parent?: SpaceTask;
}

/** What the team is called that the first task of a Space goes in. */
const firstTeam = "Tasks";

const emptyDraft = (teamId: string): TaskDraft => ({
  team_id: teamId,
  title: "",
  description: "",
  status: "todo",
  priority: "none",
  label_ids: [],
  fields: {},
});

export function NewTaskDialog({
  start,
  teams,
  setups,
  spaces,
  peopleOf,
  labels: everyLabel,
  projects,
  cycles,
  onLabelMade,
  onClose,
  onMade,
}: {
  start: NewTaskStart;
  teams: readonly SpaceTeam[];
  setups: TeamSetup[];
  spaces: readonly SpaceName[];
  peopleOf(spaceId: string): TaskPeople;
  labels: TaskLabel[];
  projects: readonly SpaceProject[];
  cycles: readonly TeamCycle[];
  onLabelMade(): void;
  onClose(): void;
  onMade(task: SpaceTask): void;
}) {
  const setupOf = (teamId: string) => setups.find((item) => item.team_id === teamId);
  const [draft, setDraft] = useState(() =>
    changedDraft(emptyDraft(start.teamId), start.preset, setupOf(start.teamId)),
  );
  const [templateId, setTemplateId] = useState("");
  const [startingText, setStartingText] = useState("");
  const [another, setAnother] = useState(false);
  /** The less used facts, folded behind "More" until one of them is set. */
  const [showsAll, setShowsAll] = useState(false);
  const [editorKey, setEditorKey] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [discarding, setDiscarding] = useState(false);
  const team = teams.find((item) => item.id === draft.team_id);
  const spaceId = team?.space_id ?? start.spaceId;
  const setup = setupOf(draft.team_id);
  const people = peopleOf(spaceId);
  const labels = everyLabel.filter((label) => label.space_id === spaceId);
  const templates = setup?.templates ?? [];
  const template = templates.find((item) => item.id === templateId);
  const change = (next: TaskChange) => setDraft((now) => changedDraft(now, next, setup));
  const typed = draft.title.trim();
  const dirty = Boolean(
    (typed && typed !== template?.title) ||
    (draft.description.trim() && draft.description.trim() !== startingText.trim()),
  );
  const close = () => (dirty ? setDiscarding(true) : onClose());

  const redraw = (description: string) => {
    setStartingText(description);
    setEditorKey((key) => key + 1);
  };
  const applyTemplate = (next: TaskTemplate | undefined) => {
    setTemplateId(next?.id ?? "");
    setDraft((now) => templatedDraft(now, next));
    redraw(next?.description ?? "");
  };
  /** Keeps what the other team can have too: its own columns and fields stay behind. */
  const pickTeam = (teamId: string) => {
    const next = teams.find((item) => item.id === teamId);
    if (!next || next.id === draft.team_id) return;
    const names = new Set(
      labels.filter((label) => draft.label_ids.includes(label.id)).map((label) => label.name),
    );
    const own = everyLabel.filter((label) => label.space_id === next.space_id);
    const { members } = peopleOf(next.space_id);
    const project = projects.find((item) => item.id === draft.project_id);
    setTemplateId("");
    setDraft((now) => ({
      ...now,
      team_id: next.id,
      column_id: undefined,
      cycle_id: undefined,
      ...(project?.team_ids.includes(next.id)
        ? {}
        : { project_id: undefined, milestone_id: undefined }),
      fields: {},
      label_ids: own.filter((label) => names.has(label.name)).map((label) => label.id),
      assignee_user_id: members.some((member) => member.user_id === now.assignee_user_id)
        ? now.assignee_user_id
        : undefined,
    }));
  };

  const create = async () => {
    if (!typed || busy) return;
    setBusy(true);
    setError("");
    try {
      let target = draft;
      if (!target.team_id) {
        const made = await tasksAPI.createTeam(spaceId, { name: firstTeam });
        target = { ...draft, team_id: made.id };
        // Trying again must not make a second team.
        setDraft(target);
      }
      const made = await tasksAPI.createTask(spaceId, draftedTask(target, setup, start.parent?.id));
      onMade(made);
      if (!another) {
        onClose();
        return;
      }
      setDraft({
        ...target,
        title: template?.title ?? "",
        description: template?.description ?? "",
      });
      redraw(template?.description ?? "");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The task couldn't be made. Try again.");
    } finally {
      setBusy(false);
    }
  };

  const status = statusChoiceValue(draft, setup);
  const fields = orderedFields(setup?.fields);
  return (
    <>
      <Dialog open onOpenChange={(open) => (open ? undefined : close())}>
        <DialogContent size="lg" placement="top">
          <DialogHeader>
            <div className="flex min-w-0 items-center gap-2">
              {start.parent || !teams.length ? null : (
                <SearchablePicker
                  label="Team"
                  value={draft.team_id}
                  options={teamOptions(teams, setups, spaces)}
                  searchLabel="Search teams"
                  emptyLabel="No teams match"
                  onPick={pickTeam}
                  trigger={
                    <Button
                      variant="secondary"
                      size="sm"
                      aria-label="Team"
                      icon={team ? teamIcon(setups, team.id) : FolderKanban}
                    >
                      {team?.name ?? "Pick a team"}
                    </Button>
                  }
                />
              )}
              <DialogTitle>
                {start.parent ? `New subtask of ${start.parent.key}` : "New task"}
              </DialogTitle>
            </div>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <Textarea
              variant="title"
              rows={1}
              autoFocus
              value={draft.title}
              placeholder="Task title"
              aria-label="Task title"
              maxLength={240}
              onChange={(event) => change({ title: event.target.value.replace(/\n/g, "") })}
              onKeyDown={(event) => {
                if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
                event.preventDefault();
                if (!event.shiftKey) void create();
              }}
            />
            <div className="min-h-16">
              <TaskTextEditor
                key={editorKey}
                spaceId={spaceId}
                markdown={startingText}
                editable
                size="task"
                label="Description"
                placeholder="Add description…"
                onChange={(description) => change({ description })}
                onSubmit={() => void create()}
              />
            </div>
            <ChipRow>
              <SearchablePicker
                label="Status"
                value={status}
                options={statusChoiceOptions(setup)}
                searchLabel="Pick a status…"
                emptyLabel="No status matches"
                onPick={(value) => change(statusChoiceChange(value))}
                trigger={
                  <Button
                    variant="secondary"
                    size="sm"
                    aria-label="Status"
                    icon={<TaskStatusMark status={draft.status} bare />}
                  >
                    {statusChoiceName(draft, setup)}
                  </Button>
                }
              />
              <SearchablePicker
                label="Priority"
                value={draft.priority}
                options={priorityOptions()}
                searchLabel="Pick a priority…"
                emptyLabel="No priority matches"
                onPick={(priority) => change({ priority: priority as TaskPriority })}
                trigger={
                  <Button
                    variant="secondary"
                    size="sm"
                    aria-label="Priority"
                    icon={<PriorityMark priority={draft.priority} bare />}
                  >
                    {draft.priority === "none" ? "Priority" : taskPriorityName(draft.priority)}
                  </Button>
                }
              />
              <SearchablePicker
                label="Assignee"
                value={assigneeValue(draft)}
                options={assigneeOptions(people)}
                searchLabel="Assign to…"
                emptyLabel="Nobody matches"
                onPick={(value) => change(assigneeChange(value))}
                trigger={
                  <Button
                    variant="secondary"
                    size="sm"
                    aria-label="Assignee"
                    icon={
                      <TaskPersonFace
                        userId={draft.assignee_user_id}
                        people={people}
                        size="glyph"
                      />
                    }
                  >
                    {assigneeName(draft, people) || "Assign"}
                  </Button>
                }
              />
              <LabelsChip
                spaceId={spaceId}
                labels={labels}
                picked={draft.label_ids}
                onChange={(label_ids) => change({ label_ids })}
                onLabelMade={onLabelMade}
              />
              <PlanPickers
                task={draft}
                setup={setup}
                projects={projects}
                cycles={cycles}
                onChange={change}
                button={({ field, label, icon, empty, value }) => (
                  <Button key={field} variant="secondary" size="sm" aria-label={label} icon={icon}>
                    {empty ? label : value}
                  </Button>
                )}
              />
              <TaskDatePicker
                label="Due date"
                placeholder="Set due date…"
                value={draft.due_on ?? ""}
                min={draft.start_on}
                onChange={(due_on) => change({ due_on })}
                trigger={
                  <Button variant="secondary" size="sm" icon={CalendarDays}>
                    {draft.due_on ? `Due ${plainDay(draft.due_on)}` : "Due date"}
                  </Button>
                }
              />
              {showsAll || draft.start_on ? (
                <TaskDatePicker
                  label="Start date"
                  placeholder="Set start date…"
                  value={draft.start_on ?? ""}
                  max={draft.due_on}
                  onChange={(start_on) => change({ start_on })}
                  trigger={
                    <Button variant="secondary" size="sm" icon={CalendarRange}>
                      {draft.start_on ? `Starts ${plainDay(draft.start_on)}` : "Start date"}
                    </Button>
                  }
                />
              ) : null}
              {showsAll || draft.recurrence ? (
                <TaskRepeatPicker
                  value={draft.recurrence}
                  onChange={(recurrence) => change({ recurrence })}
                  trigger={
                    <Button variant="secondary" size="sm" icon={Repeat}>
                      {draft.recurrence ? recurrenceWords(draft.recurrence) : "Repeat"}
                    </Button>
                  }
                />
              ) : null}
              {fields
                .filter((field) => showsAll || field.required || draft.fields[field.id])
                .map((field) => (
                  <FieldChip
                    key={field.id}
                    field={field}
                    value={draft.fields[field.id] ?? ""}
                    onChange={(next) => change({ fields: { [field.id]: next } })}
                  />
                ))}
              {templates.length && (showsAll || template) ? (
                <SearchablePicker
                  label="Template"
                  value={templateId}
                  options={[
                    { value: "", id: "no-template", label: "No template" },
                    ...templates.map((item) => ({ value: item.id, label: item.name })),
                  ]}
                  searchLabel="Search templates"
                  emptyLabel="No templates match"
                  onPick={(id) => applyTemplate(templates.find((item) => item.id === id))}
                  trigger={
                    <Button
                      variant="secondary"
                      size="sm"
                      aria-label="Template"
                      icon={LayoutTemplate}
                    >
                      {template?.name ?? "Template"}
                    </Button>
                  }
                />
              ) : null}
              {showsAll ? null : (
                <Button
                  variant="secondary"
                  size="sm"
                  icon={MoreHorizontal}
                  onClick={() => setShowsAll(true)}
                >
                  More
                </Button>
              )}
            </ChipRow>
            <FieldError id="new-task-error" message={error || undefined} />
          </DialogBody>
          <DialogFooter
            start={
              <label className="flex items-center gap-2">
                <Switch checked={another} onCheckedChange={setAnother} aria-label="Create more" />
                <Text size="meta" tone="muted">
                  Create more
                </Text>
              </label>
            }
          >
            <Button variant="primary" disabled={!typed || busy} onClick={() => void create()}>
              Create task
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <AlertDialog open={discarding} onOpenChange={setDiscarding}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard task?</AlertDialogTitle>
            <AlertDialogDescription>What you wrote goes away.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction variant="danger" onClick={onClose}>
              Discard
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
