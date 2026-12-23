import { useCallback, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { addDays, dayString, useConfirmDelete } from "@misty/ui";
import { useAuth } from "@/features/account";
import { type NewTaskStart } from "./NewTaskDialog";
import { useTaskPeople } from "./TaskFace";
import { scopeKey, type TaskScope } from "./TasksRail";
import {
  useProjectViews,
  useTaskDisplay,
  useTaskFilterMemory,
  type TaskLayout,
} from "./task_display";
import { filterTasks, sortTasks, type TaskFilter } from "./task_view";
import { useTasksData } from "./use_tasks";
import { type SpaceTask, type TaskStatus } from "./task_types";

export type View = "tasks" | "schedule";

export function useTasksPageState(spaceId: string, initialSearch?: string) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const data = useTasksData(spaceId);
  const people = useTaskPeople(spaceId);
  const { confirm, dialog } = useConfirmDelete();
  const [scope, setScope] = useState<TaskScope>({ kind: "home" });
  const projectViews = useProjectViews(spaceId, scopeKey(scope));
  const viewScope = `${scopeKey(scope)}:${projectViews.activeView.id}`;
  const layout: TaskLayout = projectViews.activeView.layout;
  const view: View = layout === "calendar" || layout === "timeline" ? "schedule" : "tasks";
  const setView = (next: View) => {
    if (next === "schedule" && layout !== "calendar" && layout !== "timeline")
      projectViews.setLayout("calendar");
    else if (next === "tasks" && (layout === "calendar" || layout === "timeline"))
      projectViews.setLayout("list");
  };
  const {
    display: chosenDisplay,
    update: updateDisplay,
    reset: resetDisplay,
    subtasksChosen,
  } = useTaskDisplay(spaceId, viewScope);
  const memory = useTaskFilterMemory(spaceId, viewScope);
  const query = memory.query;
  const setQuery = (next: string) => memory.save({ query: next, subjects: memory.subjects });
  const filter: TaskFilter = { query, subjects: memory.subjects };
  const setFilter = (next: TaskFilter) => memory.save(next);
  const [openId, setOpenId] = useState<string | null>(null);
  const [pageId, setPageId] = useState<string | null>(null);
  const [focusId, setFocusId] = useState<string | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [anchor, setAnchor] = useState<string | null>(null);
  const [fetched, setFetched] = useState<Record<string, SpaceTask>>({});
  const [creating, setCreating] = useState<NewTaskStart | null>(null);
  const [makingProject, setMakingProject] = useState(false);
  const [guided, setGuided] = useState(false);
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
  const route = useLocation();
  const navigate = useNavigate();
  // A stack entry owns its query. Consuming it must leave sibling tabs alone.
  const [searchForEntry, setSearchForEntry] = useState(initialSearch);
  const location = searchForEntry === undefined ? route : { ...route, search: searchForEntry };
  const consumeDestination = useCallback(() => {
    if (initialSearch !== undefined) setSearchForEntry("");
    else void navigate(route.pathname, { replace: true });
  }, [initialSearch, navigate, route.pathname]);
  const linkedTask = new URLSearchParams(location.search).get("task");
  const linkedPage = new URLSearchParams(location.search).get("page") === "1";

  const projects = useMemo(
    () => data.projects.filter((item) => !item.archived_at),
    [data.projects],
  );
  const wholePage = scope.kind === "labels" || scope.kind === "home";
  const project =
    scope.kind === "project" || scope.kind === "settings"
      ? projects.find((item) => item.id === scope.id)
      : undefined;
  const scopeId = scope.kind === "project" || scope.kind === "settings" ? scope.id : "";
  const settingsProject = scope.kind === "settings" ? project : undefined;
  const projectSetup = project
    ? data.setups.find((item) => item.project_id === project.id)
    : undefined;
  const display = subtasksChosen
    ? chosenDisplay
    : { ...chosenDisplay, includeSubtasks: projectSetup?.include_subtasks ?? true };
  const closedPage = data.closed[scopeId];
  const archivedList = data.archived[scopeId];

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
      display.sort,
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

  const findTask = (taskId: string | null) =>
    taskId ? (allKnown.find((task) => task.id === taskId) ?? null) : null;
  const openTask = findTask(openId);
  const pageTask = findTask(pageId);
  const shownTask = pageTask ?? openTask;
  const candidates = shownTask
    ? allKnown.filter((task) => task.project_id === shownTask.project_id)
    : [];

  const defaultProject = project?.id ?? projects[0]?.id ?? "";
  const startTask = (
    status: TaskStatus = "todo",
    parent?: SpaceTask,
    columnId?: string,
    dueOn?: string,
  ) => {
    if (!defaultProject && !parent) {
      setMakingProject(true);
      return;
    }
    setCreating({
      projectId: parent?.project_id ?? defaultProject,
      status,
      parent,
      columnId,
      dueOn,
    });
  };
  const startColumn = (column: { id: string; kind: TaskStatus }) =>
    startTask(column.kind, undefined, column.id.startsWith("kind:") ? undefined : column.id);
  const archiveAll = (tasks: SpaceTask[]) => setArchiving(tasks);
  return {
    user,
    me,
    data,
    people,
    confirm,
    dialog,
    scope,
    setScope,
    projectViews,
    view,
    setView,
    memory,
    query,
    setQuery,
    filter,
    setFilter,
    openId,
    setOpenId,
    pageId,
    setPageId,
    focusId,
    setFocusId,
    picked,
    setPicked,
    anchor,
    setAnchor,
    fetched,
    setFetched,
    creating,
    setCreating,
    makingProject,
    setMakingProject,
    guided,
    setGuided,
    displayOpen,
    setDisplayOpen,
    archiving,
    setArchiving,
    showingKeys,
    setShowingKeys,
    jumping,
    setJumping,
    sequence,
    month,
    setMonth,
    timelineFrom,
    setTimelineFrom,
    root,
    search,
    toldAboutGh,
    location,
    consumeDestination,
    linkedTask,
    linkedPage,
    projects,
    wholePage,
    project,
    scopeId,
    settingsProject,
    projectSetup,
    closedPage,
    archivedList,
    layout,
    inScope,
    subtaskRows,
    pick,
    openTasks,
    closedTasks,
    archivedTasks,
    allKnown,
    findTask,
    openTask,
    pageTask,
    shownTask,
    candidates,
    defaultProject,
    startTask,
    startColumn,
    archiveAll,
    subtasksChosen,
    chosenDisplay,
    updateDisplay,
    resetDisplay,
    display,
    spaceId,
  };
}

export type TasksPageState = ReturnType<typeof useTasksPageState>;
