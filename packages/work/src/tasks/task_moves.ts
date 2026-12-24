import { addDays, dayDate, dayString } from "@misty/ui/tasks";
import { statusChoiceChange } from "./task_columns";
import { plainDay } from "./task_dates";
import type { SpaceTask, TaskChange } from "./task_types";
import { manualSort, sortTasks } from "./task_view";

/** A task put in a column, before another one there or at its end. */
export function columnMove(
  task: SpaceTask,
  columnKey: string,
  inColumn: readonly SpaceTask[],
  beforeId: string | null,
): TaskChange {
  const others = sortTasks(
    inColumn.filter((item) => item.id !== task.id),
    manualSort,
  );
  const found = beforeId ? others.findIndex((item) => item.id === beforeId) : -1;
  const at = found < 0 ? others.length : found;
  return { ...statusChoiceChange(columnKey), after: others[at - 1]?.id ?? "" };
}

export type Nudge = "up" | "down" | "top" | "bottom";

/** A task moved by hand among the ones it is listed with, or nothing when it is there already. */
export function nudge(
  task: SpaceTask,
  listed: readonly SpaceTask[],
  to: Nudge,
): TaskChange | undefined {
  const siblings = listed.filter((item) => item.parent_task_id === task.parent_task_id);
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
