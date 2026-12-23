import { addDays, dayString, taskStatusName } from "@misty/ui/tasks";
import {
  defaultColumns,
  taskColumn,
  taskIsOpen,
  type ProjectColumn,
  type ProjectSetup,
  type SpaceProject,
  type SpaceTask,
} from "./task_types";

export interface TaskGroup {
  key: string;
  title: string;
  tasks: SpaceTask[];
  /** What its tasks are when they are only read once someone looks at them. */
  read?: "finished" | "archived";
}

export const columnKey = (column: ProjectColumn) => column.id || `kind:${column.kind}`;

export function taskColumnKey(task: SpaceTask, setup: ProjectSetup | undefined) {
  const column = taskColumn(task, setup);
  return column ? columnKey(column) : `kind:${task.status}`;
}

/** Tasks under when they are due. */
export function dueGroups(tasks: readonly SpaceTask[], now = new Date()): TaskGroup[] {
  const today = dayString(now);
  const weekEnd = dayString(addDays(now, 7));
  const due = (test: (day: string) => boolean) =>
    tasks.filter((task) => task.due_on !== undefined && test(task.due_on));
  return [
    { key: "due:overdue", title: "Overdue", tasks: due((day) => day < today) },
    { key: "due:today", title: "Today", tasks: due((day) => day === today) },
    { key: "due:week", title: "This week", tasks: due((day) => day > today && day <= weekEnd) },
    { key: "due:later", title: "Later", tasks: due((day) => day > weekEnd) },
    { key: "due:none", title: "No due date", tasks: tasks.filter((task) => !task.due_on) },
  ];
}

/** Tasks under the columns of their project, or the usual ones. */
export function columnGroups(tasks: readonly SpaceTask[], setup: ProjectSetup | undefined) {
  const planned = tasks.filter((task) => task.status !== "canceled" && task.status !== "backlog");
  return (setup?.columns ?? defaultColumns).map((column) => {
    const key = columnKey(column);
    return {
      key,
      title: column.name,
      kind: column.kind,
      tasks: planned.filter((task) => taskColumnKey(task, setup) === key),
    };
  });
}

/** Tasks under their projects. A project with none is left out. */
export const projectGroups = (tasks: readonly SpaceTask[], projects: readonly SpaceProject[]) =>
  projects
    .map((project) => ({
      key: `project:${project.id}`,
      title: project.name,
      projectId: project.id,
      tasks: tasks.filter((task) => task.project_id === project.id),
    }))
    .filter((group) => group.tasks.length);

/** Finished columns go under the ones with work left. */
export const finishedLast = <Column extends { kind: ProjectColumn["kind"] }>(columns: Column[]) => [
  ...columns.filter((column) => column.kind !== "done"),
  ...columns.filter((column) => column.kind === "done"),
];

/** A list's tasks under its headings: finished work and the backlog come last. */
export function taskGroups(
  tasks: readonly SpaceTask[],
  groupBy: "status" | "due" | "project",
  projects: readonly SpaceProject[],
  /** Given for one project's list, which has its own columns. */
  setup?: ProjectSetup,
): TaskGroup[] {
  const kept = tasks.filter((task) => !task.archived_at);
  const planned = kept.filter((task) => taskIsOpen(task) && task.status !== "backlog");
  if (groupBy === "due") return dueGroups(planned);
  if (groupBy === "project") return projectGroups(planned, projects);
  const outside = (status: "canceled" | "backlog"): TaskGroup => ({
    key: status,
    title: taskStatusName(status),
    tasks: kept.filter((task) => task.status === status),
    read: status === "canceled" ? "finished" : undefined,
  });
  return [
    ...finishedLast(columnGroups(kept, setup)).map((column): TaskGroup => ({
      ...column,
      read: column.kind === "done" ? "finished" : undefined,
    })),
    outside("canceled"),
    outside("backlog"),
    {
      key: "archived",
      title: "Archived",
      tasks: tasks.filter((task) => task.archived_at),
      read: "archived",
    },
  ];
}
