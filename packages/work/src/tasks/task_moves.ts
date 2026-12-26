import { addDays, dayDate, dayString } from "@misty/ui/tasks";
import { plainDay } from "./task_dates";
import type { SpaceTask, TaskChange } from "./task_types";
import { manualSort, sortTasks } from "./task_view";

/**
 * A task put before another one of the tasks it lands among, or at their end. Each team keeps an
 * order of its own, so it goes after the nearest one there that is in its team.
 */
export function landing(
  task: SpaceTask,
  among: readonly SpaceTask[],
  beforeId: string | null,
): Pick<TaskChange, "after"> {
  const others = sortTasks(
    among.filter((item) => item.id !== task.id),
    manualSort,
  );
  const found = beforeId ? others.findIndex((item) => item.id === beforeId) : -1;
  const above = others.slice(0, found < 0 ? others.length : found);
  return { after: above.findLast((item) => item.team_id === task.team_id)?.id ?? "" };
}

export type Nudge = "up" | "down" | "top" | "bottom";

/** A task moved by hand among the ones it is listed with, or nothing when it is there already. */
export function nudge(
  task: SpaceTask,
  listed: readonly SpaceTask[],
  to: Nudge,
): TaskChange | undefined {
  const siblings = listed.filter(
    (item) => item.parent_task_id === task.parent_task_id && item.team_id === task.team_id,
  );
  const at = siblings.findIndex((item) => item.id === task.id);
  if (at < 0) return undefined;
  const rest = siblings.filter((item) => item.id !== task.id);
  const place = {
    top: 0,
    bottom: rest.length,
    up: Math.max(0, at - 1),
    down: Math.min(rest.length, at + 1),
  }[to];
  if (place === at) return undefined;
  return { after: rest[place - 1]?.id ?? "" };
}

/** What puts a task back to how it was before a change. */
export function undoing(
  task: SpaceTask,
  change: TaskChange,
  known: readonly SpaceTask[],
): TaskChange {
  const back: TaskChange = {};
  if (change.status !== undefined || change.column_id !== undefined) {
    const inColumn = task.column_id && !["triage", "backlog", "canceled"].includes(task.status);
    Object.assign(back, inColumn ? { column_id: task.column_id } : { status: task.status });
  }
  if (change.priority !== undefined) back.priority = task.priority;
  if (change.title !== undefined) back.title = task.title;
  if (change.description !== undefined) back.description = task.description;
  if (change.label_ids !== undefined) back.label_ids = task.label_ids;
  if (change.due_on !== undefined) back.due_on = task.due_on ?? "";
  if (change.start_on !== undefined) back.start_on = task.start_on ?? "";
  if (change.assignee_user_id !== undefined) back.assignee_user_id = task.assignee_user_id ?? "";
  if (change.parent_task_id !== undefined) back.parent_task_id = task.parent_task_id ?? "";
  if (change.project_id !== undefined) back.project_id = task.project_id ?? "";
  if (change.project_id !== undefined || change.milestone_id !== undefined)
    back.milestone_id = task.milestone_id ?? "";
  if (change.cycle_id !== undefined) back.cycle_id = task.cycle_id ?? "";
  if (change.estimate !== undefined) back.estimate = task.estimate ?? null;
  if (change.recurrence !== undefined) back.recurrence = task.recurrence ?? null;
  if (change.archived !== undefined) back.archived = Boolean(task.archived_at);
  if (change.fields)
    back.fields = Object.fromEntries(
      Object.keys(change.fields).map((id) => [id, task.fields[id] ?? ""]),
    );
  if (change.after !== undefined) {
    const own = sortTasks(
      known.filter((item) => item.team_id === task.team_id),
      manualSort,
    );
    back.after = own[own.findIndex((item) => item.id === task.id) - 1]?.id ?? "";
  }
  return back;
}

/** Every date a task has, so many days on. */
export function shiftDates(task: SpaceTask, days: number): TaskChange {
  const shift = (day: string) => dayString(addDays(dayDate(day), days));
  return {
    ...(task.start_on ? { start_on: shift(task.start_on) } : {}),
    ...(task.due_on ? { due_on: shift(task.due_on) } : {}),
  };
}

/** A task's new days. One that had no start and takes a single day still has none. */
export const reschedule = (task: SpaceTask, start: string, end: string): TaskChange => ({
  ...(task.start_on || start !== end ? { start_on: start } : {}),
  due_on: end,
});

/** The days a task takes, in order. One without dates takes none. */
export function taskSpan(task: SpaceTask) {
  const start = task.start_on ?? task.due_on;
  const end = task.due_on ?? task.start_on;
  if (!start || !end) return undefined;
  const [from, to] = start <= end ? [start, end] : [end, start];
  return { from, to };
}

export const spanWords = ({ from, to }: { from: string; to: string }) =>
  from === to ? plainDay(from) : `${plainDay(from)} – ${plainDay(to)}`;

/** A due date to pick in one press. */
export function dueChoices(now = new Date()) {
  const day = now.getDay();
  const back = (day + 6) % 7;
  const choices = [
    { label: "Today", day: dayString(now) },
    { label: "Tomorrow", day: dayString(addDays(now, 1)) },
    { label: "This weekend", day: dayString(day === 0 || day === 6 ? now : addDays(now, 6 - day)) },
    { label: "Next week", day: dayString(addDays(now, 7 - back)) },
  ];
  return choices.filter(
    (item, index) => choices.findIndex((other) => other.day === item.day) === index,
  );
}
