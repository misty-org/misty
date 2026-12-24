import {
  SearchablePicker,
  TaskChip,
  TaskStatusMark,
  type TaskControls,
  type TaskFacts,
} from "@misty/ui";
import { TaskFace, type TaskPeople } from "./TaskFace";
import { assigneeChange, assigneeValue } from "./TaskMenus";
import { assigneeOptions, priorityOptions } from "./TaskProperties";
import { TaskDatePicker, TaskLabelPicker } from "./TaskPickers";
import { dueState, dueWords, fullDay } from "@misty/work/tasks/task_dates";
import type { TaskShown } from "@misty/work/tasks/task_display";
import { checklistOf } from "@misty/work/tasks/task_view";
import { fieldWords } from "@misty/work/tasks/task_fields";
import { recurrenceWords } from "@misty/work/tasks/recurrence";
import {
  taskIsOpen,
  type ProjectField,
  type ProjectSetup,
  type SpaceTask,
  type TaskChange,
  type TaskLabel,
  type TaskPriority,
} from "@misty/work/tasks/task_types";

export function shortDue(due?: string, closed = false) {
  return due ? dueWords(due, closed) : undefined;
}

export interface TaskChipContext {
  spaceId: string;
  people: TaskPeople;
  labels: TaskLabel[];
  setups?: ProjectSetup[];
  onChange(task: SpaceTask, change: TaskChange): void;
  onLabelMade(): void;
}

function taskControls(
  task: SpaceTask,
  context: TaskChipContext,
  skipEmptyPriority = false,
): TaskControls {
  const change = (next: TaskChange) => context.onChange(task, next);
  return {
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
        options={assigneeOptions(
          context.people,
          context.setups?.find((setup) => setup.project_id === task.project_id),
        )}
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
        spaceId={context.spaceId}
        labels={context.labels}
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

export function taskFacts(
  task: SpaceTask,
  people: TaskPeople,
  labels: TaskLabel[],
  options: {
    hidden?: TaskShown[];
    hiddenFields?: string[];
    fields?: ProjectField[];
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
    fields: (options.fields ?? [])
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
    controls: options.chips
      ? taskControls(task, options.chips, options.skipEmptyPriority)
      : undefined,
  };
}
