import { useEffect } from "react";
import { addDays, dayString, type ScheduledTask } from "@misty/ui";
import { type BoardColumn } from "./TaskBoardView";
import { assigneeName } from "./TaskFace";
import { type TaskListGroup } from "./TaskList";
import { plainDay } from "@misty/work/tasks/task_dates";
import { defaultColumns, type SpaceTask, type TaskStatus } from "@misty/work/tasks/task_types";
import {
  columnGroups,
  columnKey,
  dueGroups,
  projectGroups,
  taskColumnKey,
} from "@misty/work/tasks/task_groups";
import type { TasksPageState } from "./use_tasks_page_state";

export function useTaskPageGroups(s: TasksPageState) {
  const {
    data,
    people,
    scope,
    setCreating,
    projects,
    project,
    scopeId,
    closedPage,
    archivedList,
    layout,
    openTasks,
    closedTasks,
    archivedTasks,
    allKnown,
    startTask,
    startColumn,
    archiveAll,
    display,
  } = s;
  const setup = project ? data.setups.find((item) => item.project_id === project.id) : undefined;
  const columnList = setup?.columns ?? defaultColumns;
  const keyOf = (task: SpaceTask) => taskColumnKey(task, setup);
  const boardOpen = openTasks.filter((task) => task.status !== "backlog");
  const boardDone = closedTasks?.filter((task) => task.status === "done") ?? [];
  const boardColumns: BoardColumn[] = columnGroups([...boardOpen, ...boardDone], setup).map(
    ({ key, title, kind, tasks }) => ({
      id: key,
      title,
      kind,
      tasks,
      count:
        kind === "done" && project && columnList.filter((item) => item.kind === "done").length === 1
          ? project.done_count
          : tasks.length,
    }),
  );
  const listGroups: TaskListGroup[] = [
    ...boardColumns
      .filter((column) => column.kind !== "done")
      .map((column) => ({
        key: column.id,
        status: column.kind,
        title: column.title,
        tasks: column.tasks,
        onAdd: () => startColumn(column),
      })),
    ...boardColumns
      .filter((column) => column.kind === "done")
      .map((column) => ({
        key: column.id === "kind:done" ? "closed" : column.id,
        status: "done" as TaskStatus,
        title: column.title,
        tasks: column.tasks,
        loaded: Boolean(closedTasks),
        onOpenGroup: () => void data.loadClosed(scopeId).catch(() => undefined),
        onArchiveDone: column.tasks.length ? () => archiveAll(column.tasks) : undefined,
        more: closedPage?.next
          ? { onMore: () => void data.loadClosed(scopeId, true).catch(() => undefined) }
          : undefined,
      })),
    {
      key: "canceled",
      status: "canceled" as TaskStatus,
      title: "Canceled",
      tasks: closedTasks?.filter((task) => task.status === "canceled") ?? [],
      loaded: Boolean(closedTasks),
      onOpenGroup: () => void data.loadClosed(scopeId).catch(() => undefined),
    },
    {
      key: "backlog",
      status: "backlog" as TaskStatus,
      title: "Backlog",
      tasks: openTasks.filter((task) => task.status === "backlog"),
      onAdd: scope.kind === "project" ? () => startTask("backlog") : undefined,
    },
    ...(scope.kind === "project"
      ? [
          {
            key: "archived",
            status: "canceled" as TaskStatus,
            title: "Archived",
            tasks: archivedTasks ?? [],
            loaded: Boolean(archivedList),
            onOpenGroup: () => void data.loadArchived(scopeId).catch(() => undefined),
          },
        ]
      : []),
  ];
  const today = dayString(new Date());
  const weekEnd = dayString(addDays(new Date(), 7));
  const groupedBy = layout === "list" ? display.groupBy : "status";
  if (groupedBy === "due") {
    const open = openTasks.filter((task) => task.status !== "backlog");
    listGroups.splice(
      0,
      listGroups.length,
      ...dueGroups(open).map((group) => ({ ...group, status: "todo" as TaskStatus, plain: true })),
    );
  } else if (groupedBy === "project") {
    const open = openTasks.filter((task) => task.status !== "backlog");
    listGroups.splice(
      0,
      listGroups.length,
      ...projectGroups(open, projects).map(({ projectId, ...group }) => ({
        ...group,
        status: "todo" as TaskStatus,
        plain: true,
        onAdd: () => setCreating({ projectId, status: "todo" }),
      })),
    );
  }
  const ordered: SpaceTask[] =
    layout === "board"
      ? boardColumns.flatMap((column) => column.tasks)
      : listGroups
          .filter((group) => !display.folded.includes(group.key))
          .flatMap((group) => group.tasks);

  const scheduled: ScheduledTask[] = [...openTasks, ...(closedTasks ?? [])]
    .filter((task) => task.start_on || task.due_on)
    .map((task) => {
      const start = task.start_on ?? task.due_on ?? "";
      const end = task.due_on ?? task.start_on ?? "";
      const [from, to] = start <= end ? [start, end] : [end, start];
      const kids = allKnown.filter((child) => child.parent_task_id === task.id);
      return {
        id: task.id,
        taskKey: task.key,
        title: task.title,
        status: task.status,
        start: from,
        end: to,
        children: display.includeSubtasks
          ? undefined
          : kids.map((child) => `${child.key} ${child.title}`),
        detail: [
          from === to ? plainDay(from) : `${plainDay(from)} – ${plainDay(to)}`,
          assigneeName(task, people),
        ]
          .filter(Boolean)
          .join(", "),
      };
    });

  const loadClosed = data.loadClosed;
  const needsClosed =
    layout === "board" ||
    layout === "calendar" ||
    layout === "timeline" ||
    listGroups.some(
      (group) =>
        (group.status === "done" || group.status === "canceled") &&
        group.key !== "archived" &&
        !display.folded.includes(group.key),
    );
  useEffect(() => {
    if (needsClosed && !closedPage) void loadClosed(scopeId).catch(() => undefined);
  }, [needsClosed, scopeId, closedPage, loadClosed]);
  return {
    setup,
    columnList,
    columnKey,
    keyOf,
    boardOpen,
    boardDone,
    boardColumns,
    listGroups,
    today,
    weekEnd,
    groupedBy,
    ordered,
    scheduled,
    loadClosed,
    needsClosed,
  };
}

export type TaskPageGroups = ReturnType<typeof useTaskPageGroups>;
