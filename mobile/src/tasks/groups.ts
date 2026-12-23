import { addDays, dayString, taskStatusName, type TaskStatus } from "@misty/ui-native";
import type { Project, Task, TaskFilter, TaskGrouping } from "@/model/task_types";
import { isOpen } from "@/model/task_store";

export type TaskGroup = { id: string; title: string; tasks: Task[] };

/** The order of a list's groups, as on the desktop: finished work and the backlog come last. */
const statusOrder: TaskStatus[] = ["todo", "in_progress", "in_review", "done", "canceled", "backlog"];

/** The groups that start folded. */
export const foldedAtFirst = ["done", "canceled", "archived"];

export const filterCount = (filter: TaskFilter) =>
  filter.priorities.length + filter.labelIds.length + filter.assigneeIds.length;

export function matches(task: Task, filter: TaskFilter) {
  return (
    (!filter.priorities.length || filter.priorities.includes(task.priority)) &&
    (!filter.labelIds.length || filter.labelIds.some((id) => task.labelIds.includes(id))) &&
    (!filter.assigneeIds.length || filter.assigneeIds.includes(task.assigneeId ?? "none"))
  );
}

/** A list's tasks under their headings. Groups with nothing in them are left out. */
export function groupsOf(tasks: readonly Task[], groupBy: TaskGrouping, projects: readonly Project[]): TaskGroup[] {
  const kept = tasks.filter((task) => !task.archived);
  const planned = kept.filter((task) => isOpen(task) && task.status !== "backlog");
  let groups: TaskGroup[];
  if (groupBy === "due") {
    const today = dayString(new Date());
    const weekEnd = dayString(addDays(new Date(), 7));
    const dated = planned.filter((task) => task.dueOn).sort((a, b) => a.dueOn!.localeCompare(b.dueOn!));
    groups = [
      { id: "overdue", title: "Overdue", tasks: dated.filter((task) => task.dueOn! < today) },
      { id: "today", title: "Today", tasks: dated.filter((task) => task.dueOn === today) },
      { id: "week", title: "This week", tasks: dated.filter((task) => task.dueOn! > today && task.dueOn! <= weekEnd) },
      { id: "later", title: "Later", tasks: dated.filter((task) => task.dueOn! > weekEnd) },
      { id: "undated", title: "No due date", tasks: planned.filter((task) => !task.dueOn) },
    ];
  } else if (groupBy === "project") {
    groups = projects.map((project) => ({
      id: project.id,
      title: project.name,
      tasks: planned.filter((task) => task.projectId === project.id),
    }));
  } else {
    groups = statusOrder.map((status) => ({
      id: status,
      title: taskStatusName(status),
      tasks: kept.filter((task) => task.status === status),
    }));
    groups.push({ id: "archived", title: "Archived", tasks: tasks.filter((task) => task.archived) });
  }
  return groups.filter((group) => group.tasks.length);
}
