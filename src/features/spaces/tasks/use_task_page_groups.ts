import { useEffect, useState } from "react";
import { addDays, dayString, type ScheduledTask } from "@misty/ui";
import { type BoardColumn } from "./TaskBoardView";
import { assigneeName } from "./TaskFace";
import { type TaskListGroup } from "./TaskList";
import { plainDay } from "./task_dates";
import { filterCount } from "./task_view";
import {
  defaultColumns,
  taskColumn,
  type ProjectColumn,
  type SpaceTask,
  type TaskStatus,
} from "./task_types";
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
    backlog,
    openTasks,
    closedTasks,
    archivedTasks,
    allKnown,
    startTask,
    startColumn,
    archiveAll,
    display,
    query,
    filter,
  } = s;
  const setup = project ? data.setups.find((item) => item.project_id === project.id) : undefined;
  const columnList = setup?.columns ?? defaultColumns;
  const columnKey = (column: ProjectColumn) => column.id || `kind:${column.kind}`;
  const keyOf = (task: SpaceTask) => {
    const column = taskColumn(task, setup);
    return column ? columnKey(column) : `kind:${task.status}`;
  };
  const boardOpen = openTasks.filter((task) => task.status !== "backlog");
  const boardDone = closedTasks?.filter((task) => task.status === "done") ?? [];
  const boardColumns: BoardColumn[] = columnList.map((column) => {
    const key = columnKey(column);
    const pool = column.kind === "done" ? boardDone : boardOpen;
    const tasks = pool.filter((task) => keyOf(task) === key);
    return {
      id: key,
      title: column.name,
      kind: column.kind,
      tasks,
      count:
        column.kind === "done" &&
        project &&
        columnList.filter((item) => item.kind === "done").length === 1
          ? project.done_count
          : tasks.length,
    };
  });
  const listGroups: TaskListGroup[] = backlog
    ? [
        {
          key: "backlog",
          status: "backlog",
          title: "Planned",
          tasks: openTasks.filter((task) => task.status === "backlog"),
          onAdd: () => startTask("backlog"),
        },
        {
          key: "archived",
          status: "canceled",
          title: "Archived",
          tasks: archivedTasks ?? [],
          loaded: Boolean(archivedList),
          onOpenGroup: () => void data.loadArchived(scopeId).catch(() => undefined),
        },
      ]
    : [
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
        ...(scope.kind === "mine"
          ? [
              {
                key: "backlog",
                status: "backlog" as TaskStatus,
                title: "Backlog",
                tasks: openTasks.filter((task) => task.status === "backlog"),
              },
            ]
          : []),
      ];
  const today = dayString(new Date());
  const weekEnd = dayString(addDays(new Date(), 7));
  const groupedBy = !backlog && layout === "list" ? display.groupBy : "status";
  if (groupedBy === "due") {
    const open = openTasks.filter((task) => task.status !== "backlog");
    const bucket = (test: (task: SpaceTask) => boolean) => open.filter(test);
    listGroups.splice(
      0,
      listGroups.length,
      {
        key: "due:overdue",
        status: "todo",
        plain: true,
        title: "Overdue",
        tasks: bucket((task) => Boolean(task.due_on && task.due_on < today)),
      },
      {
        key: "due:today",
        status: "todo",
        plain: true,
        title: "Today",
        tasks: bucket((task) => task.due_on === today),
      },
      {
        key: "due:week",
        status: "todo",
        plain: true,
        title: "This week",
        tasks: bucket((task) =>
          Boolean(task.due_on && task.due_on > today && task.due_on <= weekEnd),
        ),
      },
      {
        key: "due:later",
        status: "todo",
        plain: true,
        title: "Later",
        tasks: bucket((task) => Boolean(task.due_on && task.due_on > weekEnd)),
      },
      {
        key: "due:none",
        status: "todo",
        plain: true,
        title: "No due date",
        tasks: bucket((task) => !task.due_on),
      },
    );
  } else if (groupedBy === "project") {
    const open = openTasks.filter((task) => task.status !== "backlog");
    listGroups.splice(
      0,
      listGroups.length,
      ...projects
        .map((item) => ({
          key: `project:${item.id}`,
          status: "todo" as TaskStatus,
          plain: true,
          title: item.name,
          tasks: open.filter((task) => task.project_id === item.id),
          onAdd: () => setCreating({ projectId: item.id, status: "todo" }),
        }))
        .filter((group) => group.tasks.length),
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
    !backlog &&
    (layout === "board" ||
      layout === "calendar" ||
      layout === "timeline" ||
      listGroups.some(
        (group) =>
          (group.status === "done" || group.status === "canceled") &&
          !display.folded.includes(group.key),
      ));
  useEffect(() => {
    if (needsClosed && !closedPage) void loadClosed(scopeId).catch(() => undefined);
  }, [needsClosed, scopeId, closedPage, loadClosed]);
  const nothingPlanned =
    backlog &&
    scope.kind === "project" &&
    !query &&
    !filterCount(filter) &&
    !openTasks.some((task) => task.status === "backlog");
  const [archivedFailed, setArchivedFailed] = useState<string | null>(null);
  const backlogEmpty: "waiting" | "empty" | null = !nothingPlanned
    ? null
    : !archivedList
      ? archivedFailed === scopeId
        ? null
        : "waiting"
      : archivedList.length
        ? null
        : "empty";
  const loadArchived = data.loadArchived;
  useEffect(() => {
    if (backlog && !archivedList && (nothingPlanned || !display.folded.includes("archived")))
      void loadArchived(scopeId).catch(() => setArchivedFailed(scopeId));
  }, [backlog, nothingPlanned, display.folded, archivedList, scopeId, loadArchived]);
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
    loadArchived,
    backlogEmpty,
  };
}

export type TaskPageGroups = ReturnType<typeof useTaskPageGroups>;
