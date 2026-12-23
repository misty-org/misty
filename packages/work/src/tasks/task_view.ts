import { addDays, dayString, weekStartOf, type WeekStart } from "@misty/ui/tasks";
import type { SpaceTask, TaskPriority } from "./task_types";

export type TaskSortField = "manual" | "created" | "priority" | "due" | "title" | "number";
export type TaskSort = { field: TaskSortField; descending: boolean };
export const manualSort: TaskSort = { field: "manual", descending: false };

export type BaseSubject = "status" | "assignee" | "priority" | "labels" | "start" | "due";
export type FilterSubject = BaseSubject | `field:${string}`;

export const fieldSubject = (fieldId: string): FilterSubject => `field:${fieldId}`;
export const subjectField = (subject: FilterSubject) =>
  subject.startsWith("field:") ? subject.slice(6) : null;

function fieldPicks(raw: string) {
  if (!raw) return [];
  if (!raw.startsWith("[")) return [raw];
  try {
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed)
      ? parsed.filter((item): item is string => typeof item === "string")
      : [];
  } catch {
    return [raw];
  }
}

function fieldMatches(
  task: SpaceTask,
  fieldId: string,
  filter: SubjectFilter,
  weekStart: WeekStart,
) {
  const raw = task.fields?.[fieldId] ?? "";
  const picked = fieldPicks(raw);
  const checks = filter.values.map((value) => {
    if (value === "none") return !picked.length || raw === "false";
    if (value === "set") return picked.length > 0 && raw !== "false";
    if (value === "false") return raw !== "true";
    return picked.includes(value);
  });
  if (filter.condition)
    checks.push(dateMatches(raw || undefined, { ...filter, values: [] }, weekStart));
  return filter.all ? checks.every(Boolean) : checks.some(Boolean);
}

export type DateCondition =
  { kind: "on" | "before" | "after"; day: string } | { kind: "between"; from: string; to: string };

export interface SubjectFilter {
  subject: FilterSubject;
  values: string[];
  negated: boolean;
  all?: boolean;
  condition?: DateCondition;
}

export interface TaskFilter {
  query: string;
  subjects: SubjectFilter[];
}

export const noFilter: TaskFilter = { query: "", subjects: [] };

const priorityOrder: Record<TaskPriority, number> = {
  urgent: 0,
  high: 1,
  medium: 2,
  low: 3,
  none: 4,
};

export function assigneeKey(task: Pick<SpaceTask, "assignee_user_id">) {
  if (task.assignee_user_id) return `user:${task.assignee_user_id}`;
  return "none";
}

function week(offset: number, weekStart: WeekStart) {
  const first = addDays(weekStartOf(new Date(), weekStart), offset * 7);
  return { from: dayString(first), to: dayString(addDays(first, 6)) };
}

function dateMatches(day: string | undefined, filter: SubjectFilter, weekStart: WeekStart) {
  const checks: boolean[] = [];
  for (const value of filter.values) {
    if (value === "none") checks.push(!day);
    else if (value === "this_week" || value === "next_week") {
      const span = week(value === "this_week" ? 0 : 1, weekStart);
      checks.push(Boolean(day && day >= span.from && day <= span.to));
    }
  }
  const condition = filter.condition;
  if (condition) {
    if (!day) checks.push(false);
    else if (condition.kind === "on") checks.push(day === condition.day);
    else if (condition.kind === "before") checks.push(day < condition.day);
    else if (condition.kind === "after") checks.push(day > condition.day);
    else if (condition.kind === "between")
      checks.push(day >= condition.from && day <= condition.to);
  }
  return checks.some(Boolean);
}

function subjectMatches(task: SpaceTask, filter: SubjectFilter, weekStart: WeekStart): boolean {
  if (!filter.values.length && !filter.condition) return true;
  let hit: boolean;
  switch (filter.subject) {
    case "status":
      hit = filter.values.includes(task.status);
      break;
    case "priority":
      hit = filter.values.includes(task.priority);
      break;
    case "assignee":
      hit = filter.values.includes(assigneeKey(task));
      break;
    case "labels":
      hit = filter.all
        ? filter.values.every((id) => task.label_ids.includes(id))
        : filter.values.some((id) => task.label_ids.includes(id));
      break;
    case "start":
      if (filter.negated && !task.start_on) return true;
      hit = dateMatches(task.start_on, filter, weekStart);
      break;
    case "due":
      if (filter.negated && !task.due_on) return true;
      hit = dateMatches(task.due_on, filter, weekStart);
      break;
    default: {
      const fieldId = subjectField(filter.subject);
      hit = fieldId ? fieldMatches(task, fieldId, filter, weekStart) : true;
    }
  }
  return filter.negated ? !hit : hit;
}

export function queryMatches(task: SpaceTask, raw: string) {
  const query = raw.trim().toLowerCase();
  if (!query) return true;
  const number = query.replace(/^#/, "");
  return (
    task.title.toLowerCase().includes(query) ||
    task.description.toLowerCase().includes(query) ||
    task.key.toLowerCase() === query ||
    task.key.toLowerCase().startsWith(`${query}`) ||
    (/^\d+$/.test(number) && String(task.number) === number)
  );
}

/** Whether a task belongs to a list: the person's own, everyone's, or one project's by its ID. */
export const taskInScope = (task: SpaceTask, scope: string, me: string) =>
  scope === "all" || (scope === "mine" ? task.assignee_user_id === me : task.project_id === scope);

export function filterTasks(tasks: SpaceTask[], filter: TaskFilter, weekStart: WeekStart = 1) {
  return tasks.filter(
    (task) =>
      queryMatches(task, filter.query) &&
      filter.subjects.every((subject) => subjectMatches(task, subject, weekStart)),
  );
}

export function sortTasks(tasks: SpaceTask[], sort: TaskSort) {
  const list = [...tasks];
  const byRank = (a: SpaceTask, b: SpaceTask) => (a.rank < b.rank ? -1 : a.rank > b.rank ? 1 : 0);
  const direction = sort.descending ? -1 : 1;
  switch (sort.field) {
    case "priority":
      return list.sort(
        (a, b) =>
          direction * (priorityOrder[b.priority] - priorityOrder[a.priority]) || byRank(a, b),
      );
    case "due":
      return list.sort((a, b) => {
        if (!a.due_on && !b.due_on) return byRank(a, b);
        if (!a.due_on) return 1;
        if (!b.due_on) return -1;
        return direction * a.due_on.localeCompare(b.due_on) || byRank(a, b);
      });
    case "created":
      return list.sort((a, b) => direction * a.created_at.localeCompare(b.created_at));
    case "title":
      return list.sort((a, b) => direction * a.title.localeCompare(b.title));
    case "number":
      return list.sort((a, b) => direction * (a.number - b.number));
    default:
      return list.sort(byRank);
  }
}

export function filterCount(filter: TaskFilter) {
  return filter.subjects.filter((subject) => subject.values.length || subject.condition).length;
}

export function checklistOf(description: string) {
  const items = description.match(/^\s*[-*+]\s+\[( |x|X)\]/gm) ?? [];
  if (!items.length) return undefined;
  return { done: items.filter((item) => /\[(x|X)\]/.test(item)).length, total: items.length };
}

export function toggleValue(values: string[], value: string, on: boolean) {
  return on
    ? [...values.filter((item) => item !== value), value]
    : values.filter((item) => item !== value);
}

export function setSubject(filter: TaskFilter, next: SubjectFilter): TaskFilter {
  const rest = filter.subjects.filter((item) => item.subject !== next.subject);
  return {
    ...filter,
    subjects: next.values.length || next.condition ? [...rest, next] : rest,
  };
}
