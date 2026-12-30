import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { addDays, dayString, useConfirmDelete } from "@misty/ui";
import { useAuth } from "@/features/account";
import { useWorkspaceViewId } from "@/features/app-windows";
import type { Space } from "@/features/spaces/api/dto/core";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import type { NewProjectStart } from "./NewProjectDialog";
import type { NewTaskStart } from "./NewTaskDialog";
import type { NewViewStart } from "./ViewDialog";
import type { ProjectRepoSurface } from "@/features/spaces/code-review/ProjectRepositoryViews";
import { assigneeName, useSpacesPeople } from "./TaskFace";
import {
  firstScope,
  lastMadeIn,
  listsTasks,
  rememberScope,
  rememberTabScope,
  type TaskScope,
} from "./task_scope";
import { projectIsOpen } from "@misty/work/tasks/project_types";
import { filterSeed, filterTeam } from "@misty/work/tasks/task_display";
import { filterName, type FilterFrom } from "@misty/work/tasks/task_filters";
import { filterTasks, sortTasks } from "@misty/work/tasks/task_view";
import { chooseTab, overviewTab, useTaskList } from "./use_task_list";
import { useInboxLook } from "./use_inbox_look";
import { openPageIn } from "./use_tasks_travel";
import { useSpaceWork } from "./use_space_work";
import { useTasksData, type TaskSource } from "./use_tasks";
import type { SpaceTask, TaskChange } from "@misty/work/tasks/task_types";

/** What the page shows of a repository. */
export type TasksSurface = ProjectRepoSurface;

/** The lists of the task menu that can be opened on their own. */
export type CommandPage =
  | "root"
  | "status"
  | "priority"
  | "assignee"
  | "labels"
  | "due"
  | "team"
  | "project"
  | "milestone"
  | "cycle"
  | "estimate"
  | "remind"
  | LinkPage;
/** The ones that tie a task to another one. */
export type LinkPage = "duplicate" | "blocked_by" | "blocks" | "related";

/** A change that waits for a priority, which the task's team asks for before it leaves triage. */
export interface HeldChange {
  id: string;
  change: TaskChange;
}

export function useTasksPageState({
  space,
  initialSearch,
}: {
  space: Space;
  initialSearch?: string;
}) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const place = space.id;
  const spaces = useMemo(() => [space], [space]);
  const spaceIds = useMemo(() => [place], [place]);
  const data = useTasksData(spaceIds);
  const work = useSpaceWork(place);
  const people = useSpacesPeople(spaceIds);
  const { confirm, dialog } = useConfirmDelete();
  const tabId = useWorkspaceViewId();
  const [scope, keepScope] = useState<TaskScope>(() => firstScope(place, tabId));
  useEffect(() => rememberTabScope(place, tabId, scope), [place, tabId, scope]);
  const setScope = useCallback(
    (next: TaskScope) => {
      rememberScope(place, next);
      keepScope(next);
    },
    [place],
  );
  const teams = useMemo(() => data.teams.filter((item) => !item.archived_at), [data.teams]);
  /** The teams the person is in, which their sidebar lists. */
  const ownTeams = useMemo(() => teams.filter((item) => item.role), [teams]);
  const list = useTaskList({ scope, work, teams, me });
  const { team, tab, layout, filter, look } = list;
  const setup = team && data.setups.find((item) => item.team_id === team.id);
  const view = { id: tab.id, name: tab.name, layout };
  const display = look.subtasksChosen
    ? look.display
    : { ...look.display, includeSubtasks: setup?.include_subtasks ?? true };

  const [openId, setOpenId] = useState<string | null>(null);
  const [pageId, setPageId] = useState<string | null>(() => openPageIn(tabId, place));
  const [focusId, setFocusId] = useState<string | null>(null);
  /** The task under the pointer, which keys act on until J or K picks another. */
  const hovered = useRef<string | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [anchor, setAnchor] = useState<string | null>(null);
  const [fetched, setFetched] = useState<Record<string, SpaceTask>>({});
  const [creating, setCreating] = useState<NewTaskStart | null>(null);
  const [addingTo, setAddingTo] = useState<string | null>(null);
  const [makingTeam, setMakingTeam] = useState(false);
  const [makingProject, setMakingProject] = useState<NewProjectStart | null>(null);
  const [makingView, setMakingView] = useState<NewViewStart | null>(null);
  const [wanted, setWanted] = useState<TasksSurface>("prs");
  const [commanding, setCommanding] = useState<CommandPage | null>(null);
  const [held, setHeld] = useState<HeldChange[]>([]);
  const [working, setWorking] = useState<SpaceTask | null>(null);
  const [filterOpen, setFilterOpen] = useState(false);
  const [displayOpen, setDisplayOpen] = useState(false);
  const [breakdown, setBreakdown] = useState(false);
  const [details, setDetails] = useState(true);
  const [inboxId, setInboxId] = useState<string | null>(null);
  const [inboxWasUnread, setInboxWasUnread] = useState(false);
  const inboxLook = useInboxLook(place);
  const [snoozing, setSnoozing] = useState(false);
  const [searching, setSearching] = useState(false);
  const [finding, setFinding] = useState(false);
  const [showingKeys, setShowingKeys] = useState(false);
  const [jumping, setJumping] = useState<"team" | "project" | "view" | "cycle" | null>(null);
  const [timelineFrom, setTimelineFrom] = useState(() => dayString(addDays(new Date(), -14)));
  const sequence = useRef<string | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  /** How far down each list was left, for when the task opened from it is closed. */
  const scrolled = useRef({ list: "", top: 0 });

  const route = useLocation();
  const navigate = useNavigate();
  // A stack entry owns its query. Consuming it must leave sibling tabs alone.
  const [searchForEntry, setSearchForEntry] = useState(initialSearch);
  const location = searchForEntry === undefined ? route : { ...route, search: searchForEntry };
  const consumeDestination = useCallback(() => {
    if (initialSearch !== undefined) setSearchForEntry("");
    else void navigate(route.pathname, { replace: true });
  }, [initialSearch, navigate, route.pathname]);

  const { team: withinTeam, project: withinProject, cycle: withinCycle } = list.within;
  /** The lists finished and archived tasks are read from. */
  const sources = useMemo<TaskSource[]>(
    () => [
      {
        spaceId: place,
        within: {
          ...(withinTeam ? { team: withinTeam } : {}),
          ...(withinProject ? { project: withinProject } : {}),
          ...(withinCycle ? { cycle: withinCycle } : {}),
        },
      },
    ],
    [place, withinTeam, withinProject, withinCycle],
  );
  const closed = data.closedIn(sources);
  const archived = data.archivedIn(sources);
  /** The view's tasks before its filter, and after it. */
  const viewTasks = useMemo(
    () =>
      data.tasks.filter(
        (task) => list.holds(task) && (display.includeSubtasks || !task.parent_task_id),
      ),
    [data.tasks, list, display.includeSubtasks],
  );
  const openTasks = useMemo(() => {
    const nameOf = (task: SpaceTask) => assigneeName(task, people.everyone);
    return sortTasks(filterTasks(viewTasks, filter, display.weekStart), display.sort, nameOf);
  }, [viewTasks, filter, display.weekStart, display.sort, people.everyone]);
  // Active work keeps what was finished at the end of its board.
  const closedTasks = useMemo(() => {
    if (!closed) return closed;
    const nameOf = (task: SpaceTask) => assigneeName(task, people.everyone);
    const filtered = closed.tasks.filter((task) =>
      view.id === "active"
        ? list.inPlace(task)
        : list.holds(task) && (display.includeSubtasks || !task.parent_task_id),
    );
    return sortTasks(filterTasks(filtered, filter, display.weekStart), display.sort, nameOf);
  }, [
    closed,
    view.id,
    list,
    display.includeSubtasks,
    filter,
    display.weekStart,
    display.sort,
    people.everyone,
  ]);
  const archivedTasks = useMemo(() => {
    if (!archived) return archived;
    const nameOf = (task: SpaceTask) => assigneeName(task, people.everyone);
    const filtered = archived.filter(
      (task) => list.holds(task) && (display.includeSubtasks || !task.parent_task_id),
    );
    return sortTasks(filterTasks(filtered, filter, display.weekStart), display.sort, nameOf);
  }, [
    archived,
    list,
    display.includeSubtasks,
    filter,
    display.weekStart,
    display.sort,
    people.everyone,
  ]);

  const allKnown = useMemo(() => {
    const known = new Map<string, SpaceTask>();
    for (const task of [
      ...data.tasks,
      ...Object.values(data.closed).flatMap((page) => page.tasks),
      ...Object.values(data.archived).flat(),
      ...Object.values(fetched),
    ])
      if (!known.has(task.id)) known.set(task.id, task);
    return [...known.values()];
  }, [data.tasks, data.closed, data.archived, fetched]);
  const findTask = (taskId: string | null) =>
    taskId ? (allKnown.find((task) => task.id === taskId) ?? null) : null;
  const openTask = findTask(openId);
  const pageTask = findTask(pageId);

  const maker = spaceCan(space, "teams.create") ? space : undefined;
  const lastMade = lastMadeIn.useEntry(place);
  const teamOf = (id: string | undefined) => teams.find((item) => item.id === id);
  // A project's own teams come first for its tasks, the last one used before the others.
  const inProject = list.project?.team_ids;
  const defaultTeam =
    (inProject && lastMade && inProject.includes(lastMade) ? teamOf(lastMade) : undefined) ??
    teamOf(list.seed.team_id) ??
    team ??
    teamOf(filterTeam(filter)) ??
    teamOf(lastMade) ??
    ownTeams[0] ??
    teams[0];
  const mayAdd = Boolean(defaultTeam);
  /** What a task made here starts with, whatever group it goes in. */
  const seedIn = (spaceId: string): TaskChange => {
    const { team_id: _team, ...seed } = list.seed;
    return {
      ...seed,
      ...filterSeed(filter, spaceId, data.labels, (userId) =>
        people.of(spaceId).members.some((member) => member.user_id === userId),
      ),
    };
  };
  const startTask = (preset: TaskChange = {}, parent?: SpaceTask) => {
    const chosen = teamOf(parent?.team_id) ?? teamOf(preset.team_id) ?? defaultTeam;
    if (!chosen) return;
    const seed = listsTasks(scope) && !parent ? seedIn(chosen.space_id) : {};
    setCreating({
      spaceId: chosen.space_id,
      teamId: chosen.id,
      preset: { ...seed, ...preset },
      parent,
    });
  };

  const openProjects = work.projects.filter(projectIsOpen);
  /** The projects tasks here can be in. */
  const placeProjects = list.project
    ? [list.project]
    : team
      ? openProjects.filter((item) => item.team_ids.includes(team.id))
      : openProjects;
  const placeCycles = team ? work.cycles.filter((item) => item.team_id === team.id) : [];
  const filterFrom: FilterFrom = {
    members: people.everyone.members,
    labels: data.labels,
    teams: team ? [] : teams,
    projects: placeProjects,
    cycles: placeCycles,
    estimates: setup?.estimates ?? data.setups.find((item) => item.estimates)?.estimates ?? "",
    me,
    fields: team ? (setup?.fields ?? []) : data.setups.flatMap((item) => item.fields),
  };
  /** Asks for a name for a view of what the page shows now. */
  const startView = () =>
    setMakingView({
      kind: "tasks",
      name: filterName(filter, filterFrom),
      config: list.config(),
      teamId: list.within.team,
      projectId: list.within.project,
    });

  const go = useCallback(
    (next: TaskScope, tabId?: string) => {
      if (tabId) chooseTab(place, next, tabId);
      setPageId(null);
      setOpenId(null);
      setFocusId(null);
      setPicked([]);
      setAddingTo(null);
      setSearching(false);
      setScope(next);
    },
    [place, setScope],
  );
  return {
    place,
    space,
    spaces,
    me,
    data,
    work,
    list,
    people,
    confirm,
    dialog,
    scope,
    go,
    teams,
    ownTeams,
    team,
    setup,
    view,
    /** Tasks are listed, rather than a page about something. */
    listing: listsTasks(scope) && tab.id !== overviewTab && list.view?.kind !== "projects",
    wanted,
    setWanted,
    layout,
    display,
    updateDisplay: look.update,
    resetDisplay: look.reset,
    filter,
    setFilter: look.setFilter,
    filterFrom,
    placeProjects,
    placeCycles,
    openId,
    setOpenId,
    pageId,
    setPageId,
    focusId,
    hovered,
    setFocusId,
    picked,
    setPicked,
    anchor,
    setAnchor,
    setFetched,
    creating,
    setCreating,
    addingTo,
    setAddingTo,
    makingTeam,
    setMakingTeam,
    makingProject,
    setMakingProject,
    makingView,
    setMakingView,
    commanding,
    setCommanding,
    held,
    setHeld,
    working,
    setWorking,
    filterOpen,
    setFilterOpen,
    displayOpen,
    setDisplayOpen,
    breakdown,
    setBreakdown,
    /** Whether a project shows its facts beside it. */
    details,
    setDetails,
    /** What is picked in the inbox. */
    inboxId,
    setInboxId,
    /** Whether it was unread until it was picked. */
    inboxWasUnread,
    setInboxWasUnread,
    inboxLook,
    snoozing,
    setSnoozing,
    searching,
    setSearching,
    /** Looking for any task of the Space, from anywhere on the page. */
    finding,
    setFinding,
    showingKeys,
    setShowingKeys,
    jumping,
    setJumping,
    timelineFrom,
    setTimelineFrom,
    sequence,
    root,
    search,
    scrolled,
    location,
    consumeDestination,
    sources,
    closed,
    viewTasks,
    openTasks,
    closedTasks,
    archivedTasks,
    allKnown,
    findTask,
    openTask,
    pageTask,
    maker,
    defaultTeam,
    mayAdd,
    seedIn,
    startTask,
    startView,
  };
}

export type TasksPageState = ReturnType<typeof useTasksPageState>;
