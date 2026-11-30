import type { SpaceTask, TaskPriority } from "./task_types";

export type TaskSort = "manual" | "priority" | "due" | "updated";

export interface TaskFilter {
  query: string;
  assignee: "" | "me" | "nobody";
  priorities: TaskPriority[];
  labels: string[];
}

export const noFilter: TaskFilter = { query: "", assignee: "", priorities: [], labels: [] };

const priorityOrder: Record<TaskPriority, number> = {
  urgent: 0,
  high: 1,
  medium: 2,
  low: 3,
  none: 4,
};

export function filterTasks(tasks: SpaceTask[], filter: TaskFilter, me: string) {
  const query = filter.query.trim().toLowerCase();
  return tasks.filter(
    (task) =>
      (!query ||
        task.title.toLowerCase().includes(query) ||
        task.key.toLowerCase().includes(query)) &&
      (filter.assignee !== "me" || task.assignee_user_id === me) &&
      (filter.assignee !== "nobody" || (!task.assignee_user_id && !task.assignee_agent_id)) &&
      (!filter.priorities.length || filter.priorities.includes(task.priority)) &&
      (!filter.labels.length || filter.labels.some((id) => task.label_ids.includes(id))),
  );
}

export function sortTasks(tasks: SpaceTask[], sort: TaskSort) {
  const list = [...tasks];
  switch (sort) {
    case "priority":
      return list.sort(
        (a, b) =>
          priorityOrder[a.priority] - priorityOrder[b.priority] || a.rank.localeCompare(b.rank),
      );
    case "due":
      return list.sort(
        (a, b) =>
          (a.due_on ?? "9999").localeCompare(b.due_on ?? "9999") || a.rank.localeCompare(b.rank),
      );
    case "updated":
      return list.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    default:
      return list.sort((a, b) => (a.rank < b.rank ? -1 : a.rank > b.rank ? 1 : 0));
  }
}

export function filterActive(filter: TaskFilter) {
  return Boolean(filter.assignee || filter.priorities.length || filter.labels.length);
}
