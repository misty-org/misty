import { addDays, dayString, weekStartOf, type WeekStart } from "@misty-ui/shared/tasks";
import { labelChoiceIds } from "./taskLabels";
import { taskIsOpen, type SpaceTask, type TaskPriority, type TaskStatus } from "./taskTypes";

export type TaskSortField =
  | "manual"
  | "status"
  | "priority"
  | "assignee"
  | "due"
  | "created"
  | "updated"
  | "estimate"
  | "title"
  | "number";
export type TaskSort = { field: TaskSortField; descending: boolean };
export const manualSort: TaskSort = { field: "manual", descending: false };

export type BaseSubject =
  | "status"
  | "assignee"
  | "priority"
  | "labels"
  | "team"
  | "project"
  | "milestone"
  | "cycle"
  | "estimate"
  | "relation"
  | "due"
  | "start"
  | "creator"
  | "created"
  | "updated";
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
  | { kind: "on" | "before" | "after"; day: string }
  | { kind: "between"; from: string; to: string };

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

const statusOrder: Record<TaskStatus, number> = {
  triage: 0,
  in_review: 1,
  in_progress: 2,
  todo: 3,
  backlog: 4,
  done: 5,
  canceled: 6,
};

export const personKey = (userId: string | undefined) => (userId ? `user:${userId}` : "none");

export const assigneeKey = (task: Pick<SpaceTask, "assignee_user_id">) =>
  personKey(task.assignee_user_id);

/** The name a size has in a filter or a group. */
export const estimateKey = (task: Pick<SpaceTask, "estimate">) =>
  task.estimate === undefined || task.estimate === null ? "none" : String(task.estimate);

function week(offset: number, weekStart: WeekStart) {
  const first = addDays(weekStartOf(new Date(), weekStart), offset * 7);
  return { from: dayString(first), to: dayString(addDays(first, 6)) };
}

const weekOffsets: Record<string, number> = { last_week: -1, this_week: 0, next_week: 1 };

function dateMatches(day: string | undefined, filter: SubjectFilter, weekStart: WeekStart) {
  const checks: boolean[] = [];
  const now = dayString(new Date());
  for (const value of filter.values) {
    if (value === "none") checks.push(!day);
    else if (value === "today") checks.push(day === now);
    else if (value === "overdue") checks.push(Boolean(day && day < now));
    else if (value in weekOffsets) {
      const span = week(weekOffsets[value]!, weekStart);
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

/** How a task stands to others, as a filter names it. */
export function relationMatches(task: SpaceTask, value: string) {
  switch (value) {
    case "parent":
      return task.subtask_count > 0;
    case "subtask":
      return Boolean(task.parent_task_id);
    case "blocked":
      return Boolean(task.blocked_by_count);
    case "blocks":
      return Boolean(task.blocks_count);
    case "repeats":
      return Boolean(task.recurrence);
    default:
      return false;
  }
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
      hit = filter.values[filter.all ? "every" : "some"]((value) =>
        labelChoiceIds(value).some((id) => task.label_ids.includes(id)),
      );
      break;
    case "team":
      hit = filter.values.includes(task.team_id);
      break;
    case "project":
      hit = filter.values.includes(task.project_id || "none");
      break;
    case "milestone":
      hit = filter.values.includes(task.milestone_id || "none");
      break;
    case "cycle":
      hit = filter.values.includes(task.cycle_id || "none");
      break;
    case "estimate":
      hit = filter.values.includes(estimateKey(task));
      break;
    case "relation":
      hit = filter.values.some((value) => relationMatches(task, value));
      break;
    case "creator":
      hit = filter.values.includes(personKey(task.created_by_user_id));
      break;
    case "created":
      hit = dateMatches(dayString(new Date(task.created_at)), filter, weekStart);
      break;
    case "updated":
      hit = dateMatches(dayString(new Date(task.updated_at)), filter, weekStart);
      break;
    case "start":
      if (filter.negated && !task.start_on) return true;
      hit = dateMatches(task.start_on, filter, weekStart);
      break;
    case "due":
      if (filter.negated && !task.due_on) return true;
      // Finished work can't be late.
      hit = dateMatches(
        task.due_on,
        taskIsOpen(task)
          ? filter
          : { ...filter, values: filter.values.filter((value) => value !== "overdue") },
        weekStart,
      );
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

export function filterTasks(tasks: SpaceTask[], filter: TaskFilter, weekStart: WeekStart = 1) {
  return tasks.filter(
    (task) =>
      queryMatches(task, filter.query) &&
      filter.subjects.every((subject) => subjectMatches(task, subject, weekStart)),
  );
}

/** `nameOf` says who has a task, for a list sorted by assignee. */
export function sortTasks(
  tasks: SpaceTask[],
  sort: TaskSort,
  nameOf: (task: SpaceTask) => string = (task) => task.assignee_user_id ?? "",
) {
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
    case "status":
      return list.sort(
        (a, b) => direction * (statusOrder[a.status] - statusOrder[b.status]) || byRank(a, b),
      );
    case "assignee":
      return list.sort((a, b) => {
        const [first, second] = [nameOf(a), nameOf(b)];
        if (!first || !second) return first ? -1 : second ? 1 : byRank(a, b);
        return direction * first.localeCompare(second) || byRank(a, b);
      });
    case "created":
      return list.sort((a, b) => direction * a.created_at.localeCompare(b.created_at));
    case "updated":
      return list.sort((a, b) => direction * a.updated_at.localeCompare(b.updated_at));
    case "estimate":
      return list.sort((a, b) => {
        if (a.estimate === undefined || b.estimate === undefined)
          return a.estimate === b.estimate ? byRank(a, b) : a.estimate === undefined ? 1 : -1;
        return direction * (a.estimate - b.estimate) || byRank(a, b);
      });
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

/** Puts what is narrowed to in its fact's place, or takes it away when nothing is picked. */
export function setSubject(filter: TaskFilter, next: SubjectFilter): TaskFilter {
  const holds = Boolean(next.values.length || next.condition);
  const known = filter.subjects.some((item) => item.subject === next.subject);
  if (holds && !known) return { ...filter, subjects: [...filter.subjects, next] };
  return {
    ...filter,
    subjects: filter.subjects.flatMap((item) =>
      item.subject !== next.subject ? [item] : holds ? [next] : [],
    ),
  };
}
