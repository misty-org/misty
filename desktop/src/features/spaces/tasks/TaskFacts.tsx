import {
  SearchablePicker,
  TaskChip,
  TaskStatusMark,
  dayString,
  type TaskControls,
  type TaskFacts,
} from "@misty-ui/desktop";
import { Diamond, OctagonPause, Triangle } from "lucide-react";
import { CycleIcon, ProjectMark } from "./ToneIcon";
import { TaskFace, type TaskPeople } from "./TaskFace";
import { assigneeChange, assigneeValue } from "./TaskMenus";
import { assigneeOptions, priorityOptions, statusChoiceOptions } from "./TaskProperties";
import { TaskDatePicker, TaskLabelPicker } from "./TaskPickers";
import { statusChoiceChange, statusChoiceValue } from "@misty/core/tasks/taskColumns";
import { cycleName } from "@misty/core/tasks/cycles";
import { estimateName } from "@misty/core/tasks/estimates";
import type { SpaceProject, TeamCycle } from "@misty/core/tasks/projectTypes";
import { dueState, dueWords, fullDay, plainDay } from "@misty/core/tasks/taskDates";
import type { TaskAdded, TaskShown } from "@misty/core/tasks/taskDisplay";
import { checklistOf } from "@misty/core/tasks/taskView";
import { fieldWords } from "@misty/core/tasks/taskFields";
import { recurrenceWords } from "@misty/core/tasks/recurrence";
import {
  taskIsOpen,
  type TeamField,
  type TeamSetup,
  type SpaceTask,
  type TaskChange,
  type TaskLabel,
  type TaskPriority,
} from "@misty/core/tasks/taskTypes";

export function shortDue(due?: string, closed = false) {
  return due ? dueWords(due, closed) : undefined;
}

/** What a row's marks can be changed to. Each Space has its own people and labels. */
export interface TaskChipContext {
  peopleOf(task: SpaceTask): TaskPeople;
  labelsOf(task: SpaceTask): TaskLabel[];
  setupOf(task: SpaceTask): TeamSetup | undefined;
  projects: readonly SpaceProject[];
  cycles: readonly TeamCycle[];
  onChange(task: SpaceTask, change: TaskChange): void;
  onLabelMade(): void;
}

const momentWords: Record<TaskAdded, string> = { created: "Created", updated: "Updated" };

/** When a task was made or last changed, for the rows that show it. */
export const taskMoments = (task: SpaceTask, added: readonly TaskAdded[]) =>
  added.map((fact) => {
    const day = dayString(new Date(fact === "created" ? task.created_at : task.updated_at));
    const name = momentWords[fact];
    return { name, value: plainDay(day), label: `${name} ${fullDay(day)}` };
  });

function taskControls(
  task: SpaceTask,
  context: TaskChipContext,
  skipEmptyPriority = false,
): TaskControls {
  const change = (next: TaskChange) => context.onChange(task, next);
  const setup = context.setupOf(task);
  return {
    status: (mark) => (
      <SearchablePicker
        label="Status"
        value={statusChoiceValue(task, setup)}
        options={statusChoiceOptions(setup)}
        searchLabel="Change status…"
        emptyLabel="No status matches"
        onPick={(value) => change(statusChoiceChange(value))}
        trigger={<TaskChip label={`Status of ${task.key}`}>{mark}</TaskChip>}
      />
    ),
    ...(skipEmptyPriority && task.priority === "none"
      ? {}
      : {
          priority: (mark) => (
            <SearchablePicker
              label="Priority"
              value={task.priority}
              options={priorityOptions()}
              searchLabel="Change priority…"
              emptyLabel="No priority matches"
              onPick={(priority) => change({ priority: priority as TaskPriority })}
              trigger={<TaskChip label={`Priority of ${task.key}`}>{mark}</TaskChip>}
            />
          ),
        }),
    assignee: (face) => (
      <SearchablePicker
        label="Assignee"
        value={assigneeValue(task)}
        options={assigneeOptions(context.peopleOf(task))}
        searchLabel="Assign to…"
        emptyLabel="Nobody matches"
        onPick={(value) => change(assigneeChange(value))}
        trigger={<TaskChip label={`Assignee of ${task.key}`}>{face}</TaskChip>}
      />
    ),
    due: (text) => (
      <TaskDatePicker
        label="Due date"
        placeholder="Set due date…"
        value={task.due_on ?? ""}
        min={task.start_on}
        onChange={(day) => change({ due_on: day })}
        trigger={<TaskChip label={`Due date of ${task.key}`}>{text}</TaskChip>}
      />
    ),
    labels: (dots) => (
      <TaskLabelPicker
        spaceId={task.space_id}
        labels={context.labelsOf(task)}
        picked={task.label_ids}
        onCreated={context.onLabelMade}
        onToggle={(id, on) =>
          change({
            label_ids: on ? [...task.label_ids, id] : task.label_ids.filter((item) => item !== id),
          })
        }
        trigger={<TaskChip label={`Labels of ${task.key}`}>{dots}</TaskChip>}
      />
    ),
  };
}

/** What a task is planned in and how big it is, apart from what a list is about. */
export function taskPlaces(
  task: SpaceTask,
  { projects, cycles, setupOf }: Pick<TaskChipContext, "projects" | "cycles" | "setupOf">,
  leaves: (fact: TaskShown) => boolean,
) {
  const project = projects.find((item) => item.id === task.project_id);
  const milestone = project?.milestones.find((item) => item.id === task.milestone_id);
  const cycle = cycles.find((item) => item.id === task.cycle_id);
  const scale = setupOf(task)?.estimates;
  return [
    ...(task.blocked_by_count && taskIsOpen(task)
      ? [{ name: "Blocked", mark: <OctagonPause aria-hidden="true" /> }]
      : []),
    ...(project && !leaves("project")
      ? [{ name: project.name, mark: <ProjectMark project={project} /> }]
      : []),
    ...(cycle && !leaves("cycle")
      ? [{ name: cycleName(cycle), mark: <CycleIcon aria-hidden="true" /> }]
      : []),
    ...(scale && task.estimate && !leaves("estimate")
      ? [{ name: estimateName(task.estimate, scale), mark: <Triangle aria-hidden="true" /> }]
      : []),
    ...(milestone && !leaves("milestone")
      ? [{ name: milestone.name, mark: <Diamond aria-hidden="true" /> }]
      : []),
  ];
}

export function taskFacts(
  task: SpaceTask,
  people: TaskPeople,
  labels: TaskLabel[],
  options: {
    hidden?: TaskShown[];
    hiddenFields?: string[];
    fields?: TeamField[];
    chips?: TaskChipContext;
    checked?: boolean;
    subtasksOf?(task: SpaceTask): SpaceTask[];
    onOpenTask?(taskId: string): void;
    skipEmptyPriority?: boolean;
  } = {},
): TaskFacts {
  const hidden = new Set(options.hidden ?? []);
  const open = taskIsOpen(task);
  const tone = dueState(task.due_on, !open);
  return {
    taskKey: task.key,
    hideKey: hidden.has("key"),
    title: task.title,
    priority: task.priority,
    subtasks: task.subtask_count
      ? {
          done: task.subtasks_done,
          total: task.subtask_count,
          items: options.subtasksOf?.(task).map((child) => ({
            id: child.id,
            mark: <TaskStatusMark status={child.status} bare />,
            label: `${child.key} ${child.title}`,
            onSelect: options.onOpenTask ? () => options.onOpenTask?.(child.id) : undefined,
          })),
        }
      : undefined,
    checklist: hidden.has("checklist") ? undefined : checklistOf(task.description),
    labels: hidden.has("labels")
      ? undefined
      : task.label_ids
          .map((id) => labels.find((label) => label.id === id))
          .filter((label): label is TaskLabel => Boolean(label))
          .map((label) => ({ name: label.name, color: label.tone })),
    assignee: hidden.has("assignee") ? undefined : <TaskFace task={task} people={people} />,
    due: hidden.has("due") ? undefined : shortDue(task.due_on, !open),
    dueTone: tone === "overdue" ? "overdue" : tone === "soon" ? "soon" : undefined,
    dueLabel: task.due_on ? `Due ${fullDay(task.due_on)}` : undefined,
    checked: options.checked,
    repeats: task.recurrence ? recurrenceWords(task.recurrence) : undefined,
    fields: [
      ...(options.fields ?? [])
        .filter((field) => !options.hiddenFields?.includes(field.id))
        .map((field) => {
          const value = task.fields[field.id];
          if (!value || (field.kind === "checkbox" && value !== "true")) return null;
          return {
            name: field.name,
            value: field.kind === "checkbox" ? "" : fieldWords(field, value),
          };
        })
        .filter((field): field is { name: string; value: string } => Boolean(field)),
    ],
    controls: options.chips
      ? taskControls(task, options.chips, options.skipEmptyPriority)
      : undefined,
  };
}
