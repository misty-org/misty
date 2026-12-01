import { CalendarDays, ChartGantt, Kanban, List, Plus } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Button,
  ChoiceGroup,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  ListRowSkeleton,
  PaneLoading,
  SearchField,
  TaskCalendar,
  TaskTimeline,
  ToolbarDivider,
  addDays,
  dayDate,
  dayString,
  notify,
  useConfirmDelete,
  type ScheduledTask,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { useShortcutHandler } from "@/features/shortcuts";
import type { Space } from "../api/dto/core";
import { startAgentOnTask } from "./agent_work";
import { catchUpWithGitHub } from "./github_sync";
import { syncIssues } from "./issue_sync";
import { NewProjectDialog } from "./NewProjectDialog";
import { ProjectSettings } from "./ProjectSettings";
import { LabelsPage } from "./LabelsPage";
import { ProjectsHome } from "./ProjectsHome";
import { NewTaskDialog, type NewTaskStart } from "./NewTaskDialog";
import { TaskBoardView, type BoardColumn } from "./TaskBoardView";
import { TaskBulkBar } from "./TaskBulkBar";
import { TaskDisplayMenu } from "./TaskDisplayMenu";
import { assigneeName, useTaskPeople } from "./TaskFace";
import type { TaskChipContext } from "./TaskFacts";
import { TaskFilterBar, TaskFilterMenu } from "./TaskFilters";
import { TaskList, type TaskListGroup } from "./TaskList";
import { TaskPage, TaskPanel } from "./TaskPanel";
import { TasksRail, scopeKey, type TaskScope } from "./TasksRail";
import { TaskMenuItems } from "./TaskMenus";
import { ProjectJumpDialog, TaskShortcutsDialog } from "./TaskShortcuts";
import { plainDay } from "./task_dates";
import { useTaskDisplay, useTaskFilterMemory, type TaskLayout } from "./task_display";
import { filterTasks, filterCount, sortTasks, type TaskFilter } from "./task_view";
import { tasksApi } from "./tasks_api";
import { useTasksData } from "./use_tasks";
import { statusChoiceChange } from "./task_columns";
import {
  defaultColumns,
  taskColumn,
  type ProjectColumn,
  type SpaceTask,
  type TaskChange,
  type TaskStatus,
} from "./task_types";


const layoutIcons: { value: TaskLayout; label: string; icon: typeof List }[] = [
  { value: "list", label: "List", icon: List },
  { value: "board", label: "Board", icon: Kanban },
  { value: "calendar", label: "Calendar", icon: CalendarDays },
  { value: "timeline", label: "Timeline", icon: ChartGantt },
];

type View = "tasks" | "backlog";

const sortWords: Record<string, string> = {
  created: "date created",
  priority: "priority",
  due: "due date",
  title: "title",
  number: "task number",
};
type Press = { metaKey: boolean; ctrlKey: boolean; shiftKey: boolean };

function typingIn(target: EventTarget | null) {
  return Boolean(
    (target as HTMLElement | null)?.closest?.(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    ),
  );
}

export function TasksPage({ spaceId }: { spaceId: string; space: Space }) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const data = useTasksData(spaceId);
  const people = useTaskPeople(spaceId);
  const { confirm, dialog } = useConfirmDelete();
  const [scope, setScope] = useState<TaskScope>({ kind: "home" });
  const [view, setView] = useState<View>("tasks");
  const {
    display: chosenDisplay,
    update: updateDisplay,
    reset: resetDisplay,
    subtasksChosen,
  } = useTaskDisplay(spaceId, scopeKey(scope));
  const memory = useTaskFilterMemory(spaceId, scopeKey(scope));
  const [query, setQuery] = useState("");
  const filter: TaskFilter = { query, subjects: memory.subjects };
  const setFilter = (next: TaskFilter) => {
    setQuery(next.query);
    memory.save(next);
  };
  const [openId, setOpenId] = useState<string | null>(null);
  const [pageId, setPageId] = useState<string | null>(null);
  const [focusId, setFocusId] = useState<string | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [anchor, setAnchor] = useState<string | null>(null);
  const [fetched, setFetched] = useState<Record<string, SpaceTask>>({});
  const [creating, setCreating] = useState<NewTaskStart | null>(null);
  const [makingProject, setMakingProject] = useState(false);
  const [displayOpen, setDisplayOpen] = useState(false);
  const [archiving, setArchiving] = useState<SpaceTask[] | null>(null);
  const [showingKeys, setShowingKeys] = useState(false);
  const [jumping, setJumping] = useState(false);
  const sequence = useRef<string | null>(null);
  const [month, setMonth] = useState(() => dayString(new Date()));
  const [timelineFrom, setTimelineFrom] = useState(() => dayString(addDays(new Date(), -14)));
  const root = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const toldAboutGh = useRef(false);
  const location = useLocation();
  const navigate = useNavigate();
  const linkedTask = new URLSearchParams(location.search).get("task");
  const linkedPage = new URLSearchParams(location.search).get("page") === "1";

  const projects = useMemo(() => data.projects.filter((item) => !item.archived_at), [data.projects]);
  const wholePage = scope.kind === "labels" || scope.kind === "home";
  const project =
    scope.kind === "project" || scope.kind === "settings"
      ? projects.find((item) => item.id === scope.id)
      : undefined;
  const scopeId = scope.kind === "project" || scope.kind === "settings" ? scope.id : "";
  const settingsProject = scope.kind === "settings" ? project : undefined;
  const projectSetup = project ? data.setups.find((item) => item.project_id === project.id) : undefined;
  const display = subtasksChosen
    ? chosenDisplay
    : { ...chosenDisplay, includeSubtasks: projectSetup?.include_subtasks ?? true };
  const closedPage = data.closed[scopeId];
  const archivedList = data.archived[scopeId];
  const layout: TaskLayout = view === "backlog" ? "list" : display.layout;
  const backlog = view === "backlog";

  const inScope = (task: SpaceTask) =>
    scope.kind === "project" || scope.kind === "settings"
      ? task.project_id === scope.id
      : scope.kind === "mine"
        ? task.assignee_user_id === me
        : true;
  const subtaskRows = (task: SpaceTask) => display.includeSubtasks || !task.parent_task_id;
  const pick = (tasks: SpaceTask[]) =>
    sortTasks(
      filterTasks(tasks.filter(inScope).filter(subtaskRows), filter, display.weekStart),
      backlog ? display.backlogSort : display.sort,
    );
  const openTasks = pick(data.tasks);
  const closedTasks = closedPage ? pick(closedPage.tasks) : undefined;
  const archivedTasks = archivedList ? pick(archivedList) : undefined;
  const allKnown = useMemo(
    () =>
      [
        ...data.tasks,
        ...Object.values(data.closed).flatMap((page) => page.tasks),
        ...Object.values(data.archived).flat(),
        ...Object.values(fetched),
      ].filter((task, index, all) => all.findIndex((other) => other.id === task.id) === index),
    [data.tasks, data.closed, data.archived, fetched],
  );

  const findTask = (taskId: string | null) => (taskId ? (allKnown.find((task) => task.id === taskId) ?? null) : null);
  const openTask = findTask(openId);
  const pageTask = findTask(pageId);
  const shownTask = pageTask ?? openTask;
  const candidates = shownTask ? allKnown.filter((task) => task.project_id === shownTask.project_id) : [];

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
      count: column.kind === "done" && project && columnList.filter((item) => item.kind === "done").length === 1 ? project.done_count : tasks.length,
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
            onOpenGroup: () => void data.loadClosed(scopeId).catch(() => undefined),
            onArchiveDone: column.tasks.length ? () => archiveAll(column.tasks) : undefined,
            more: closedPage?.next ? { onMore: () => void data.loadClosed(scopeId, true).catch(() => undefined) } : undefined,
          })),
        {
          key: "canceled",
          status: "canceled" as TaskStatus,
          title: "Canceled",
          tasks: closedTasks?.filter((task) => task.status === "canceled") ?? [],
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
      { key: "due:overdue", status: "todo", plain: true, title: "Overdue", tasks: bucket((task) => Boolean(task.due_on && task.due_on < today)) },
      { key: "due:today", status: "todo", plain: true, title: "Today", tasks: bucket((task) => task.due_on === today) },
      {
        key: "due:week",
        status: "todo",
        plain: true,
        title: "This week",
        tasks: bucket((task) => Boolean(task.due_on && task.due_on > today && task.due_on <= weekEnd)),
      },
      { key: "due:later", status: "todo", plain: true, title: "Later", tasks: bucket((task) => Boolean(task.due_on && task.due_on > weekEnd)) },
      { key: "due:none", status: "todo", plain: true, title: "No due date", tasks: bucket((task) => !task.due_on) },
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
      : listGroups.filter((group) => !display.folded.includes(group.key)).flatMap((group) => group.tasks);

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
        children: display.includeSubtasks ? undefined : kids.map((child) => `${child.key} ${child.title}`),
        detail: [from === to ? plainDay(from) : `${plainDay(from)} – ${plainDay(to)}`, assigneeName(task, people)]
          .filter(Boolean)
          .join(", "),
      };
    });

  const targets = useMemo(
    () => (project ? [project] : projects).filter((item) => item.github_repo),
    [project, projects],
  );
  const issueTargets = targets.filter(
    (item) => data.setups.find((setup) => setup.project_id === item.id)?.issue_sync,
  );
  const issueKey = issueTargets.map((item) => item.id).join(",");
  useEffect(() => {
    if (!issueKey || !data.tasksReady) return;
    const names = new Map(people.members.map((member) => [member.user_id, member.name]));
    for (const item of issueTargets) {
      void syncIssues(
        spaceId,
        item,
        data.setups.find((setup) => setup.project_id === item.id),
        data.tasks,
        names,
      ).catch(() => undefined);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [issueKey, spaceId, data.tasksReady]);
  useEffect(() => {
    if (!targets.length) return;
    void Promise.all(targets.map((item) => catchUpWithGitHub(spaceId, item).catch(() => "ok" as const))).then(
      (results) => {
        if (results.includes("no_gh") && !toldAboutGh.current) {
          toldAboutGh.current = true;
          notify({ message: "Sign in to GitHub with gh to see pull requests on tasks." });
        }
      },
    );
  }, [spaceId, targets]);

  const loadClosed = data.loadClosed;
  const needsClosed =
    !backlog &&
    (layout === "board" ||
      layout === "calendar" ||
      layout === "timeline" ||
      listGroups.some(
        (group) => (group.status === "done" || group.status === "canceled") && !display.folded.includes(group.key),
      ));
  useEffect(() => {
    if (needsClosed && !closedPage) void loadClosed(scopeId).catch(() => undefined);
  }, [needsClosed, scopeId, closedPage, loadClosed]);
  const loadArchived = data.loadArchived;
  useEffect(() => {
    if (backlog && !display.folded.includes("archived") && !archivedList) void loadArchived(scopeId).catch(() => undefined);
  }, [backlog, display.folded, archivedList, scopeId, loadArchived]);

  const defaultProject = project?.id ?? projects[0]?.id ?? "";
  const startTask = (status: TaskStatus = backlog ? "backlog" : "todo", parent?: SpaceTask, columnId?: string) => {
    if (!defaultProject && !parent) {
      setMakingProject(true);
      return;
    }
    setCreating({ projectId: parent?.project_id ?? defaultProject, status, parent, columnId });
  };
  const startColumn = (column: { id: string; kind: TaskStatus }) =>
    startTask(column.kind, undefined, column.id.startsWith("kind:") ? undefined : column.id);
  useShortcutHandler("tasks.new", () => startTask(), Boolean(defaultProject));
  useShortcutHandler("tasks.new_project", () => setMakingProject(true), true);

  const giveToAgent = (task: SpaceTask) =>
    void startAgentOnTask(task, data.projects.find((item) => item.id === task.project_id))
      .then((threadId) => (threadId ? data.update(task, { agent_thread_id: threadId }) : undefined))
      .catch((error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "The agent couldn't start on this task.",
          tone: "error",
        }),
      );
  const change = (task: SpaceTask, next: TaskChange) =>
    data.update(task, next).then(
      (saved) => {
        if (next.assignee_agent_id && next.assignee_agent_id !== task.assignee_agent_id) giveToAgent(saved);
        return saved;
      },
      (error: unknown) => {
        notify({
          message: error instanceof Error ? error.message : "That change didn't save.",
          tone: "error",
        });
        throw error;
      },
    );
  const quietChange = (task: SpaceTask, next: TaskChange) => void change(task, next).catch(() => undefined);
  const taskLink = (task: SpaceTask) =>
    `misty://open/spaces/${encodeURIComponent(spaceId)}/tasks?task=${encodeURIComponent(task.id)}`;
  const copy = (text: string, what: string) => {
    void navigator.clipboard.writeText(text).then(
      () => notify({ message: `${what} copied` }),
      () => notify({ message: `${what} couldn't be copied`, tone: "error" }),
    );
  };
  const remove = (task: SpaceTask) =>
    void confirm({
      title: `Delete ${task.key}?`,
      what: `"${task.title}" and its comments go for good.`,
      onConfirm: async () => {
        await tasksApi.deleteTask(spaceId, task.id);
        if (openId === task.id) setOpenId(null);
        if (pageId === task.id) setPageId(null);
      },
    });
  const archiveAll = (tasks: SpaceTask[]) => setArchiving(tasks);
  const moveTo = (task: SpaceTask, projectId: string) =>
    void tasksApi.move(spaceId, task.id, projectId).then(
      (moved) => {
        setFetched((previous) => ({ ...previous, [moved.id]: moved }));
        notify({ message: `Moved to ${moved.key}` });
      },
      (error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "The task couldn't be moved.",
          tone: "error",
        }),
    );
  const open = (task: SpaceTask) => {
    setOpenId(task.id);
    setFocusId(task.id);
    setAnchor(task.id);
  };
  const duplicate = (task: SpaceTask) =>
    void tasksApi.duplicate(spaceId, task.id).then(
      (made) => {
        setFetched((previous) => ({ ...previous, [made.id]: made }));
        open(made);
      },
      (error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "The task couldn't be copied.",
          tone: "error",
        }),
    );
  const openById = (taskId: string) => {
    const known = findTask(taskId);
    if (known) {
      if (pageId) setPageId(known.id);
      else open(known);
      return;
    }
    void tasksApi.task(spaceId, taskId).then(
      (detail) => {
        setFetched((previous) => ({ ...previous, [detail.task.id]: detail.task }));
        if (pageId) setPageId(detail.task.id);
        else open(detail.task);
      },
      () => notify({ message: "That task couldn't be opened.", tone: "error" }),
    );
  };
  const openLinkedRef = useRef(openById);
  useEffect(() => {
    openLinkedRef.current = openById;
  });
  useEffect(() => {
    if (!linkedTask || !data.tasksReady) return;
    if (linkedPage) setPageId(linkedTask);
    openLinkedRef.current(linkedTask);
    navigate(location.pathname, { replace: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [linkedTask, linkedPage, data.tasksReady]);
  const createSubtask = (parent: SpaceTask, title: string) =>
    tasksApi.createTask(spaceId, {
      project_id: parent.project_id,
      title,
      status: parent.status === "backlog" ? "backlog" : "todo",
      parent_task_id: parent.id,
    });
  const menu = (task: SpaceTask) => (
    <TaskMenuItems
      task={task}
      people={people}
      labels={data.labels}
      projects={data.projects}
      onChange={(next) => quietChange(task, next)}
      onCopy={copy}
      link={taskLink(task)}
      onArchive={() => quietChange(task, { archived: true })}
      onDelete={() => remove(task)}
      onDuplicate={() => duplicate(task)}
      onMove={(projectId) => moveTo(task, projectId)}
    />
  );
  const press = (task: SpaceTask, event: Press) => {
    if (event.metaKey || event.ctrlKey) {
      setPicked((previous) =>
        previous.includes(task.id) ? previous.filter((id) => id !== task.id) : [...previous, task.id],
      );
      setAnchor(task.id);
      return;
    }
    if (event.shiftKey && anchor) {
      const from = ordered.findIndex((item) => item.id === anchor);
      const to = ordered.findIndex((item) => item.id === task.id);
      if (from >= 0 && to >= 0) {
        const [low, high] = from < to ? [from, to] : [to, from];
        setPicked(ordered.slice(low, high + 1).map((item) => item.id));
        return;
      }
    }
    setPicked([]);
    if (openId === task.id) setOpenId(null);
    else open(task);
  };
  const step = (direction: -1 | 1) => {
    const at = ordered.findIndex((task) => task.id === (pageId ?? openId ?? focusId));
    const next = ordered[Math.min(ordered.length - 1, Math.max(0, at + direction))];
    if (!next) return;
    setFocusId(next.id);
    if (pageId) setPageId(next.id);
    else open(next);
  };
  const move = (taskId: string, columnId: string, beforeId: string | null) => {
    const task = findTask(taskId);
    if (!task) return;
    const column = boardColumns.find((item) => item.id === columnId);
    const siblings = sortTasks(
      (column?.tasks ?? []).filter((item) => item.id !== taskId),
      { field: "manual", descending: false },
    );
    const found = beforeId ? siblings.findIndex((item) => item.id === beforeId) : -1;
    const at = found < 0 ? siblings.length : found;
    const after = at > 0 ? siblings[at - 1].id : "";
    void change(task, { ...statusChoiceChange(columnId), after }).catch(() =>
      notify({ message: "Could not move task. Please try again.", tone: "error" }),
    );
  };
  const reschedule = (task: SpaceTask, start: string, end: string) =>
    quietChange(task, {
      ...(task.start_on || start !== end ? { start_on: start } : {}),
      due_on: end,
    });

  const pickedTasks = picked.map((id) => findTask(id)).filter((task): task is SpaceTask => Boolean(task));
  const bulk = (next: TaskChange) =>
    void Promise.all(pickedTasks.map((task) => change(task, next))).then(
      () => {
        notify({ message: `${pickedTasks.length} ${pickedTasks.length === 1 ? "task" : "tasks"} updated` });
        setPicked([]);
      },
      () => undefined,
    );
  const bulkDelete = () =>
    void confirm({
      title: `Delete ${pickedTasks.length} ${pickedTasks.length === 1 ? "task" : "tasks"}?`,
      what: "They and everything on them go for good.",
      onConfirm: async () => {
        await Promise.all(pickedTasks.map((task) => tasksApi.deleteTask(spaceId, task.id)));
        setPicked([]);
      },
    });

  const scopeFields = project
    ? (projectSetup?.fields ?? [])
    : data.setups.flatMap((item) => item.fields);
  const fieldsOf = (task: SpaceTask) =>
    data.setups.find((item) => item.project_id === task.project_id)?.fields ?? [];
  const chips: TaskChipContext = {
    spaceId,
    people,
    labels: data.labels,
    setups: data.setups,
    onChange: quietChange,
    onLabelMade: () => void data.reloadLabels(),
  };

  const focused = () => findTask(focusId) ?? openTask;
  const shownGroups = (): { key: string; tasks: SpaceTask[] }[] =>
    layout === "board"
      ? boardColumns.map((column) => ({ key: column.id, tasks: column.tasks }))
      : listGroups.map((group) => ({ key: group.key, tasks: display.folded.includes(group.key) ? [] : group.tasks }));
  const groupOf = (task: SpaceTask) => shownGroups().find((group) => group.tasks.some((item) => item.id === task.id));
  const focusOn = (task: SpaceTask) => {
    setFocusId(task.id);
    if (openId) setOpenId(task.id);
    root.current?.querySelector(`[data-task-id="${CSS.escape(task.id)}"], [data-reorder-item="${CSS.escape(task.id)}"]`)?.scrollIntoView({ block: "nearest" });
  };
  const reorder = (task: SpaceTask, to: "up" | "down" | "top" | "bottom") => {
    const sort = backlog ? display.backlogSort : display.sort;
    if (sort.field !== "manual") {
      notify({ message: `Sorted by ${sortWords[sort.field] ?? sort.field}. Pick manual order in Display to move tasks.` });
      return;
    }
    const siblings = (groupOf(task)?.tasks ?? []).filter((item) => item.parent_task_id === task.parent_task_id);
    const rest = siblings.filter((item) => item.id !== task.id);
    const at = siblings.findIndex((item) => item.id === task.id);
    if (at < 0) return;
    const place = to === "top" ? 0 : to === "bottom" ? rest.length : to === "up" ? Math.max(0, at - 1) : Math.min(rest.length, at + 1);
    if (place === at) return;
    quietChange(task, { after: place > 0 ? rest[place - 1].id : "" });
  };
  const sideways = (task: SpaceTask, direction: -1 | 1, carry: boolean) => {
    if (layout !== "board") {
      if (carry || !task.subtask_count) return;
      const isOpen = display.expanded.includes(task.id);
      if (direction > 0 && !isOpen) updateDisplay({ expanded: [...display.expanded, task.id] });
      if (direction < 0 && isOpen) updateDisplay({ expanded: display.expanded.filter((item) => item !== task.id) });
      return;
    }
    const at = boardColumns.findIndex((column) => column.tasks.some((item) => item.id === task.id));
    const target = boardColumns[at + direction];
    if (!target) return;
    if (carry) {
      move(task.id, target.id, null);
      return;
    }
    const row = boardColumns[at].tasks.findIndex((item) => item.id === task.id);
    const next = target.tasks[Math.min(row, target.tasks.length - 1)];
    if (next) focusOn(next);
  };
  const goTo = (second: string, first: string) => {
    if (first === "g") {
      const lead = project ?? projects[0];
      if (second === "h") setScope({ kind: "home" });
      else if (second === "m") setScope({ kind: "mine" });
      else if (second === "l") setScope({ kind: "labels" });
      else if (second === "s") {
        if (lead) setScope({ kind: "settings", id: lead.id });
      } else if (second === "a" || second === "b") {
        setView(second === "a" ? "tasks" : "backlog");
        if (wholePage && lead) setScope({ kind: "project", id: lead.id });
      } else return false;
      setPageId(null);
      return true;
    }
    if (first === "o") {
      if (second === "i") {
        search.current?.focus();
        search.current?.select();
      } else if (second === "p") setJumping(true);
      else return false;
      return true;
    }
    if (first === "n" && second === "p") {
      setMakingProject(true);
      return true;
    }
    if (first === "v") {
      const pickedLayout = ({ l: "list", b: "board", c: "calendar", g: "timeline" } as const)[second as "l"];
      if (!pickedLayout) return false;
      setView("tasks");
      updateDisplay({ layout: pickedLayout });
      return true;
    }
    return false;
  };
  const pageKeys = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.defaultPrevented || typingIn(event.target)) return false;
    const mod = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    if ((mod && key === "/") || (!mod && !event.altKey && event.key === "?")) {
      event.preventDefault();
      setShowingKeys(true);
      return true;
    }
    if (mod || event.altKey) return false;
    const first = sequence.current;
    if (first) {
      sequence.current = null;
      if (goTo(key, first)) {
        event.preventDefault();
        event.stopPropagation();
        return true;
      }
    }
    if (!event.shiftKey && (key === "g" || key === "o" || key === "n" || key === "v")) {
      sequence.current = key;
      window.setTimeout(() => {
        if (sequence.current === key) sequence.current = null;
      }, 1500);
      event.preventDefault();
      return true;
    }
    if (event.key === "/") {
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
      return true;
    }
    return false;
  };
  const onPageKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (!root.current?.contains(event.target as Node)) return;
    if (event.defaultPrevented) {
      sequence.current = null;
      return;
    }
    if (pageKeys(event)) return;
    if (!(pageTask || settingsProject || wholePage)) onKeyDown(event);
  };
  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.defaultPrevented) return;
    const mod = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    if (mod && key === "f" && !event.shiftKey) {
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
      return;
    }
    if (event.ctrlKey && event.shiftKey && /^Digit[1-9]$/.test(event.code)) {
      const target = projects[Number(event.code.slice(5)) - 1];
      if (target) {
        event.preventDefault();
        setScope({ kind: "project", id: target.id });
      }
      return;
    }
    if (typingIn(event.target)) return;
    const done = () => {
      event.preventDefault();
      event.stopPropagation();
    };
    if (mod && event.altKey && event.code === "KeyA") {
      done();
      const task = focused();
      const group = task ? groupOf(task) : undefined;
      if (group) setPicked((previous) => [...new Set([...previous, ...group.tasks.map((item) => item.id)])]);
      return;
    }
    if (mod && key === "a" && !event.shiftKey) {
      done();
      setPicked(ordered.map((task) => task.id));
      return;
    }
    if (mod && event.shiftKey && event.code === "Comma") {
      done();
      const task = focused();
      if (task) copy(taskLink(task), "Link");
      return;
    }
    if (event.altKey && !mod) {
      const task = focused();
      if (event.code === "KeyF" && event.shiftKey) {
        done();
        setFilter({ ...filter, subjects: [] });
        return;
      }
      if (event.code === "KeyT") {
        done();
        const keys = listGroups.map((group) => group.key);
        const allFolded = keys.every((item) => display.folded.includes(item));
        updateDisplay({ folded: allFolded ? [] : keys });
        return;
      }
      if (!task) return;
      if (event.key === "ArrowUp" || event.key === "ArrowDown") {
        done();
        reorder(task, event.shiftKey ? (event.key === "ArrowUp" ? "top" : "bottom") : event.key === "ArrowUp" ? "up" : "down");
        return;
      }
      if ((event.key === "ArrowLeft" || event.key === "ArrowRight") && !event.shiftKey) {
        done();
        sideways(task, event.key === "ArrowLeft" ? -1 : 1, true);
        return;
      }
      return;
    }
    if (mod && key === "b") {
      done();
      updateDisplay({ layout: display.layout === "board" ? "list" : "board" });
      return;
    }
    if (mod && event.key === "Backspace") {
      done();
      if (pickedTasks.length) bulkDelete();
      else {
        const task = focused();
        if (task) remove(task);
      }
      return;
    }
    if (mod && event.shiftKey && key === "d") {
      done();
      if (pickedTasks.length) bulk({ due_on: "" });
      else {
        const task = focused();
        if (task) quietChange(task, { due_on: "" });
      }
      return;
    }
    if (mod || event.altKey && !event.shiftKey) return;
    if (event.shiftKey) {
      if (key === "f") {
        done();
        setFilter({ ...filter, subjects: filter.subjects.slice(0, -1) });
      } else if (key === "v") {
        done();
        setDisplayOpen(true);
      } else if (key === "d") {
        done();
        const task = focused();
        if (task) {
          open(task);
          window.setTimeout(() => root.current?.querySelector<HTMLElement>('[data-task-field="due"]')?.click(), 60);
        }
      }
      return;
    }
    switch (event.key) {
      case "j":
      case "ArrowDown":
      case "k":
      case "ArrowUp": {
        done();
        const direction = event.key === "j" || event.key === "ArrowDown" ? 1 : -1;
        const at = ordered.findIndex((task) => task.id === focusId);
        const next = ordered[Math.min(ordered.length - 1, Math.max(0, at + direction))];
        if (next) {
          setFocusId(next.id);
          if (openId) setOpenId(next.id);
          root.current?.querySelector(`[data-task-id="${CSS.escape(next.id)}"]`)?.scrollIntoView({ block: "nearest" });
        }
        return;
      }
      case " ": {
        done();
        const task = focused();
        if (task) {
          if (openId === task.id) setOpenId(null);
          else open(task);
        }
        return;
      }
      case "Enter": {
        const task = focused();
        if (task) {
          done();
          setPageId(task.id);
          setOpenId(null);
        }
        return;
      }
      case "Escape":
        if (picked.length) {
          done();
          setPicked([]);
        } else if (openId) {
          done();
          setOpenId(null);
        }
        return;
      case "ArrowLeft":
      case "ArrowRight": {
        const task = focused();
        if (!task) return;
        done();
        sideways(task, event.key === "ArrowLeft" ? -1 : 1, false);
        return;
      }
      case "t": {
        if (layout !== "list") return;
        done();
        const task = focused();
        const group = task ? listGroups.find((item) => item.tasks.some((other) => other.id === task.id)) : listGroups[0];
        if (group)
          updateDisplay({
            folded: display.folded.includes(group.key)
              ? display.folded.filter((item) => item !== group.key)
              : [...display.folded, group.key],
          });
        return;
      }
      case "x": {
        done();
        const task = focused();
        if (task)
          setPicked((previous) =>
            previous.includes(task.id) ? previous.filter((id) => id !== task.id) : [...previous, task.id],
          );
        return;
      }
      case "c":
        done();
        startTask();
        return;
      case "f":
        done();
        root.current?.querySelector<HTMLElement>("[data-task-filter]")?.click();
        return;
      case "i": {
        done();
        if (pickedTasks.length) bulk({ assignee_user_id: me, assignee_agent_id: "" });
        else {
          const task = focused();
          if (task) {
            quietChange(task, { assignee_user_id: me, assignee_agent_id: "" });
            notify({ message: "Assigned to you" });
          }
        }
        return;
      }
      case "s":
      case "p":
      case "a":
      case "l": {
        done();
        const field = { s: "status", p: "priority", a: "assignee", l: "labels" }[event.key];
        if (pickedTasks.length) {
          root.current?.querySelector<HTMLElement>(`[data-bulk-field="${field}"]`)?.click();
          return;
        }
        const task = focused();
        if (!task) return;
        open(task);
        window.setTimeout(() => root.current?.querySelector<HTMLElement>(`[data-task-field="${field}"]`)?.click(), 60);
        return;
      }
    }
  };

  const viewProps = (task: SpaceTask) => ({
    spaceId,
    task,
    projects: data.projects,
    setups: data.setups,
    people,
    labels: data.labels,
    me,
    candidates,
    onUpdate: change,
    onStep: step,
    onOpenTask: openById,
    onCreateSubtask: createSubtask,
    onMove: moveTo,
    onDelete: remove,
    onCopy: copy,
    linkOf: taskLink,
    taskKeys: () => new Map(allKnown.map((item) => [item.key, { id: item.id, key: item.key, title: item.title }])),
    onLabelMade: () => void data.reloadLabels(),
    menu,
  });

  const header = pickedTasks.length ? (
    <TaskBulkBar
      count={pickedTasks.length}
      people={people}
      labels={data.labels}
      backlog={backlog}
      canManage={pickedTasks.every((task) => task.can_manage)}
      onChange={bulk}
      onAddLabel={(labelId) =>
        void Promise.all(
          pickedTasks
            .filter((task) => !task.label_ids.includes(labelId))
            .map((task) => change(task, { label_ids: [...task.label_ids, labelId] })),
        ).then(() => notify({ message: `Label added to ${pickedTasks.length} tasks` }), () => undefined)
      }
      onArchive={() => bulk({ archived: true })}
      onDelete={bulkDelete}
      onClear={() => setPicked([])}
    />
  ) : (
    <FramedBar
      start={
        backlog ? null : (
          <ChoiceGroup
            label="View"
            track="bare"
            value={display.layout}
            onChange={(layout) => updateDisplay({ layout })}
            options={layoutIcons.map((item) => ({ value: item.value, label: item.label, icon: item.icon }))}
          />
        )
      }
    >
      <div className="w-80 min-w-0 shrink">
        <SearchField
          ref={search}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search tasks"
          aria-label="Search tasks"
          maxLength={256}
        />
      </div>
      <TaskFilterMenu
        filter={filter}
        tasks={data.tasks.filter(inScope)}
        people={people}
        labels={data.labels}
        me={me}
        fields={scopeFields}
        hideStatus={backlog}
        onFilter={setFilter}
      />
      <TaskDisplayMenu
        display={display}
        backlog={backlog}
        fields={setup?.fields ?? []}
        open={displayOpen}
        onOpenChange={setDisplayOpen}
        onChange={updateDisplay}
        onReset={resetDisplay}
      />
      {projects.length ? (
        <>
          <ToolbarDivider />
          <Button variant="primary" icon={Plus} onClick={() => startTask()}>
            New task
          </Button>
        </>
      ) : null}
    </FramedBar>
  );

  const body = () => {
    if ((data.tasksError && !data.tasksReady) || (data.projectsError && !data.projectsReady))
      return <ErrorState title="Tasks couldn't load" action={{ label: "Try again", onClick: data.retry }} />;
    if (!data.tasksReady || !data.projectsReady)
      return layout === "list" ? (
        <div className="px-2 pt-2">
          <ListRowSkeleton label="Tasks" rows={10} state />
        </div>
      ) : (
        <PaneLoading label="Loading tasks" />
      );
    if (!projects.length)
      return (
        <EmptyState
          title="No projects yet"
          line="A project holds its tasks, and may be linked to a GitHub repository."
          action={{ label: "New project", onClick: () => setMakingProject(true) }}
        />
      );
    if (layout === "board")
      return (
        <TaskBoardView
          label={project?.name ?? "Projects"}
          columns={boardColumns}
          all={allKnown}
          onOpenTask={openById}
          sortedBy={display.sort.field === "manual" ? undefined : sortWords[display.sort.field]}
          people={people}
          labels={data.labels}
          selectedId={openId ?? focusId}
          pickedIds={picked}
          hidden={display.hidden}
          hiddenFields={display.hiddenFields}
          fieldsOf={fieldsOf}
          chips={chips}
          movable
          onPress={press}
          onCreate={startColumn}
          onMove={move}
          onArchiveDone={archiveAll}
          menu={menu}
        />
      );
    if (layout === "calendar" || layout === "timeline") {
      if (!scheduled.length && !filterCount(filter) && !query)
        return (
          <EmptyState
            title="No scheduled tasks"
            line="Give tasks a start date, a due date or both to place them here."
          />
        );
      const byId = (id: string) => findTask(id);
      return layout === "calendar" ? (
        <TaskCalendar
          month={month}
          onMonthChange={setMonth}
          items={scheduled}
          weekStart={display.weekStart}
          lanes={display.showAllPerDay ? Infinity : 3}
          wrap={display.wrapTitles}
          onOpen={(id) => {
            const task = byId(id);
            if (task) open(task);
          }}
          onMove={(id, days) => {
            const task = byId(id);
            if (!task) return;
            const shift = (day?: string) => (day ? dayString(addDays(dayDate(day), days)) : undefined);
            quietChange(task, {
              ...(task.start_on ? { start_on: shift(task.start_on) } : {}),
              ...(task.due_on ? { due_on: shift(task.due_on) } : {}),
            });
          }}
        />
      ) : (
        <TaskTimeline
          from={timelineFrom}
          onFromChange={setTimelineFrom}
          items={scheduled}
          onOpen={(id) => {
            const task = byId(id);
            if (task) open(task);
          }}
          onChange={(id, start, end) => {
            const task = byId(id);
            if (task) reschedule(task, start, end);
          }}
        />
      );
    }
    if (!ordered.length && !openTasks.length && !filterCount(filter) && !query && !backlog)
      return (
        <EmptyState
          title={scope.kind === "mine" ? "Nothing on your plate" : "No open tasks"}
          line={scope.kind === "mine" ? "Tasks given to you show here." : "Make the first one, or ask an agent to file what it finds."}
          action={scope.kind === "project" ? { label: "New task", onClick: () => startTask() } : undefined}
        />
      );
    return (
      <TaskList
        groups={listGroups}
        all={allKnown}
        people={people}
        labels={data.labels}
        selectedId={openId}
        pickedIds={picked}
        focusedId={focusId}
        folded={display.folded}
        expanded={display.expanded}
        hidden={display.hidden}
        hiddenFields={display.hiddenFields}
        fieldsOf={fieldsOf}
        chips={chips}
        onFold={(key, isOpen) =>
          updateDisplay({
            folded: isOpen ? display.folded.filter((item) => item !== key) : [...display.folded, key],
          })
        }
        onExpand={(taskId, isOpen) =>
          updateDisplay({
            expanded: isOpen ? [...display.expanded, taskId] : display.expanded.filter((item) => item !== taskId),
          })
        }
        onPress={press}
        menu={menu}
      />
    );
  };

  return (
    <div
      ref={root}
      className="contents"
      onKeyDown={onPageKeyDown}
    >
      <FramedPage
        autoSaveId="tasks"
        header={pageTask || settingsProject || wholePage ? undefined : header}
        start={{
          id: "tasks-rail",
          label: "Resize the rail",
          width: 220,
          minWidth: 180,
          maxWidth: 320,
          keep: true,
          content: (
            <TasksRail
              spaceId={spaceId}
              scope={scope}
              projects={data.projects}
              onScope={(next) => {
                setScope(next);
                if (next.kind !== "project") setView("tasks");
                setPicked([]);
                setFocusId(null);
              }}
              onNewProject={() => setMakingProject(true)}
              onConfirm={confirm}
              view={view}
              onView={(next) => {
                setView(next);
                setPicked([]);
              }}
              icons={Object.fromEntries(data.setups.map((item) => [item.project_id, item.icon]))}
            />
          ),
        }}
        end={
          openTask && !pageTask
            ? {
                id: "tasks-open",
                label: "Resize the task",
                width: 520,
                minWidth: 360,
                maxWidth: 720,
                content: (
                  <TaskPanel
                    key={openTask.id}
                    {...viewProps(openTask)}
                    onClose={() => setOpenId(null)}
                    onOpenPage={(task) => {
                      setPageId(task.id);
                      setOpenId(null);
                    }}
                  />
                ),
              }
            : null
        }
      >
        <main
          tabIndex={-1}
          aria-label="Projects"
          data-scope={scopeKey(scope)}
          className={
            pageTask || settingsProject || wholePage || layout !== "list"
              ? "flex min-h-0 min-w-0 flex-1 flex-col outline-none"
              : "min-h-0 min-w-0 flex-1 overflow-y-auto outline-none"
          }
        >
          {scope.kind === "home" &&
          ((data.tasksError && !data.tasksReady) || (data.projectsError && !data.projectsReady)) ? (
            <ErrorState title="Projects couldn't load" action={{ label: "Try again", onClick: data.retry }} />
          ) : scope.kind === "home" && (!data.tasksReady || !data.projectsReady) ? (
            <PaneLoading label="Loading projects" />
          ) : scope.kind === "home" ? (
            <ProjectsHome
              spaceId={spaceId}
              me={me}
              tasks={data.tasks}
              projects={data.projects}
              setups={data.setups}
              people={people}
              labels={data.labels}
              onOpenTask={openById}
              onOpenProject={(id) => setScope({ kind: "project", id })}
              onMine={() => setScope({ kind: "mine" })}
              onNewTask={() => startTask()}
              onNewProject={() => setMakingProject(true)}
            />
          ) : scope.kind === "labels" ? (
            <LabelsPage
              spaceId={spaceId}
              labels={data.labels}
              tasks={data.tasks}
              onChanged={() => void data.reloadLabels()}
            />
          ) : settingsProject ? (
            <ProjectSettings
              spaceId={spaceId}
              project={settingsProject}
              setup={data.setups.find((item) => item.project_id === settingsProject.id)}
              tasks={allKnown.filter((task) => task.project_id === settingsProject.id)}
              labels={data.labels}
              people={people}
              me={me}
              onDone={() => setScope({ kind: "project", id: settingsProject.id })}
              onDelete={() =>
                void confirm({
                  title: `Delete ${settingsProject.name}?`,
                  what: "The project and every task in it go for good.",
                  onConfirm: async () => {
                    await tasksApi.deleteProject(spaceId, settingsProject.id);
                    setScope({ kind: "home" });
                  },
                })
              }
            />
          ) : pageTask ? (
            <TaskPage
              key={pageTask.id}
              {...viewProps(pageTask)}
              onClose={() => setPageId(null)}
              onBack={() => setPageId(null)}
            />
          ) : (
            <>
              <TaskFilterBar
                filter={filter}
                tasks={data.tasks.filter(inScope)}
                people={people}
                labels={data.labels}
                me={me}
                fields={scopeFields}
                onFilter={setFilter}
              />
              {body()}
            </>
          )}
        </main>
      </FramedPage>
      {creating ? (
        <NewTaskDialog
          spaceId={spaceId}
          start={creating}
          projects={data.projects}
          setups={data.setups}
          people={people}
          labels={data.labels}
          onClose={() => setCreating(null)}
          onCreated={(task) => {
            setFocusId(task.id);
            if (task.assignee_agent_id) giveToAgent(task);
            if (creating.parent) setOpenId(creating.parent.id);
          }}
        />
      ) : null}
      {makingProject ? (
        <NewProjectDialog
          spaceId={spaceId}
          onClose={() => setMakingProject(false)}
          onCreated={(made) => setScope({ kind: "project", id: made.id })}
        />
      ) : null}
      {archiving ? (
        <ArchiveDialog
          count={archiving.length}
          onArchive={async () => {
            await Promise.all(archiving.map((task) => data.update(task, { archived: true }))).then(
              () => notify({ message: `Archived ${archiving.length} ${archiving.length === 1 ? "task" : "tasks"}` }),
              () => notify({ message: "Some tasks couldn't be archived.", tone: "error" }),
            );
          }}
          onClose={() => setArchiving(null)}
        />
      ) : null}
      {dialog}
      {showingKeys ? <TaskShortcutsDialog onClose={() => setShowingKeys(false)} /> : null}
      {jumping ? (
        <ProjectJumpDialog
          projects={projects}
          setups={data.setups}
          onPick={(id) => {
            setPageId(null);
            setScope({ kind: "project", id });
          }}
          onClose={() => setJumping(false)}
        />
      ) : null}
    </div>
  );
}

function ArchiveDialog({
  count,
  onArchive,
  onClose,
}: {
  count: number;
  onArchive(): Promise<void>;
  onClose(): void;
}) {
  const [busy, setBusy] = useState(false);
  return (
    <AlertDialog open onOpenChange={(isOpen) => (isOpen ? undefined : onClose())}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{`Archive ${count} completed ${count === 1 ? "task" : "tasks"}?`}</AlertDialogTitle>
          <AlertDialogDescription>They leave the board and move to Archived in the backlog.</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction
            disabled={busy}
            onClick={(event) => {
              event.preventDefault();
              setBusy(true);
              void onArchive().finally(() => {
                setBusy(false);
                onClose();
              });
            }}
          >
            Archive
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
