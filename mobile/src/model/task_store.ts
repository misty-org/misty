import {
  activeView,
  defaultDisplay,
  defaultViews,
  displayReset,
  duplicateView,
  readTeamViews,
  removeView,
  selectView,
  viewHolds,
  type TeamViews,
  type TaskDisplay,
  type TaskGrouping,
  type TaskShown,
} from "@misty/work/tasks/task_display";
import { gettingStartedCards } from "@misty/work/tasks/getting_started";
import { filterCount, filterTasks, noFilter, sortTasks, type FilterSubject, type TaskFilter } from "@misty/work/tasks/task_view";
import type { SpaceProject, TeamCycle } from "@misty/work/tasks/project_types";
import { shownChange } from "@misty/work/tasks/task_lists";
import { createTasksAPI, type TasksAPI } from "@misty/work/tasks/tasks_api";
import { taskIsOpen, type TeamSetup, type SpaceTeam, type SpaceTask, type TaskChange, type TaskDetail, type TaskLabel } from "@misty/work/tasks/task_types";
import { useCallback, useMemo } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { useShallow } from "zustand/react/shallow";
import { reasonOf } from "./reason";
import { currentUserId, useChats } from "./chat_store";
import { keptOnPhone } from "./kept";
import { server } from "./server";

export const tasksApi: TasksAPI = createTasksAPI((path, init) => server(path, init));

/** The tasks of the open Space by its ID, or of one of its teams by the team's. */
export type TaskScope = string;
/** Finished and archived tasks are read when someone looks at them, a page at a time. */
type Pages = Record<string, { next?: string }>;

type Store = {
  /** Set once the server answered. */
  ready: boolean;
  /** Why the last thing asked of the server failed. */
  problem?: string;
  teams: SpaceTeam[];
  setups: TeamSetup[];
  /** Work with an end that one or more teams share, and the weeks teams plan it in. */
  projects: SpaceProject[];
  cycles: TeamCycle[];
  labels: TaskLabel[];
  /** Every task this phone knows: the open ones, and what it read of the others. */
  tasks: SpaceTask[];
  details: Record<string, TaskDetail>;
  /** What was read of the finished tasks, by the scope that asked. */
  finished: Pages;
  archived: Pages;
  scope: TaskScope;
  /** The team each Space's list was left on. One that shows the whole Space isn't here. */
  openTeams: Record<string, string>;
  show: (scope: TaskScope) => void;
  /** The views of each list, how each is laid out and what it is narrowed to. They stay on this phone, as the desktop's stay on it. */
  views: Record<string, TeamViews>;
  displays: Record<string, Partial<TaskDisplay>>;
  filters: Record<string, TaskFilter>;
  changeViews: (change: (views: TeamViews) => TeamViews) => void;
  /** Puts a copy of a view after it, with how it looks, and opens the copy. */
  copyView: (id: string) => void;
  dropView: (id: string) => void;
  changeDisplay: (change: Partial<TaskDisplay>) => void;
  resetDisplay: () => void;
  setFilter: (filter: TaskFilter) => void;
  /** The open list in its order, for going from one task to the next. */
  order: string[];
  setOrder: (ids: string[]) => void;
  /** The first steps in a team made on this phone, by team. */
  started: Record<string, { tasks: string[]; hidden?: boolean }>;
  setStarted: (teamId: string, tasks: readonly SpaceTask[]) => void;
  hideStarted: (teamId: string) => void;
  /** Comments that were typed and not posted, by their task. */
  drafts: Record<string, string>;
  setDraft: (taskId: string, text: string) => void;
  dismiss: () => void;
  /** Reads every Space again, or only the given ones. */
  load: (only?: readonly string[]) => Promise<void>;
  loadFinished: (more?: boolean) => Promise<void>;
  loadArchived: () => Promise<void>;
  /** Reads a task in full. `spaceId` is needed only for one that was never on a list. */
  read: (id: string, spaceId?: string) => Promise<TaskDetail>;
  /** Shows a change at once and takes it back when the server refuses it. */
  change: (id: string, change: TaskChange, /** One of several, so the lists are read again once, by whoever asked. */ together?: boolean) => Promise<SpaceTask>;
  /** Does something else to a task, then shows how the server has it now. */
  act: (id: string, work: (api: TasksAPI, task: SpaceTask) => Promise<unknown>) => Promise<void>;
  create: (spaceId: string, input: TaskChange & { team_id: string; title: string }) => Promise<SpaceTask>;
  move: (id: string, teamId: string) => Promise<SpaceTask>;
  duplicate: (id: string) => Promise<SpaceTask>;
  remove: (id: string) => Promise<void>;
};

const put = <Item extends { id: string }>(list: readonly Item[], items: readonly Item[]) => {
  const next = new Map(list.map((item) => [item.id, item]));
  for (const item of items) next.set(item.id, item);
  return [...next.values()];
};

/** Whether a list holds the whole open Space, and not one team. */
export const isWholeSpace = (scope: TaskScope) => scope === useChats.getState().spaceId;
/** The list a Space was left on. */
const listOf = (spaceId: string, openTeams: Store["openTeams"]): TaskScope => openTeams[spaceId] ?? spaceId;

/** A whole Space's tasks open on the person's own. */
const firstViews = selectView(defaultViews, "mine");
/** Which list and which of its views is open. */
const viewsOf = ({ scope, views }: Pick<Store, "scope" | "views">) => views[scope] ?? (isWholeSpace(scope) ? firstViews : defaultViews);
const placeOf = (state: Pick<Store, "scope" | "views">) => `${state.scope}:${activeView(viewsOf(state)).id}`;
const without = <Value>(all: Record<string, Value>, key: string) => Object.fromEntries(Object.entries(all).filter(([name]) => name !== key));

/** What was kept before every list had the same views. "My tasks" was a list of its own, and is now a view. */
function keptViews(state: Store): Store {
  const views = Object.fromEntries(Object.entries(state.views ?? {}).flatMap(([scope, stored]) => (scope === "mine" ? [] : [[scope, readTeamViews(stored) ?? defaultViews]])));
  if (state.scope === "all" && !views.all) views.all = selectView(defaultViews, "all");
  return { ...state, views, scope: state.scope === "mine" ? "all" : (state.scope ?? "all") };
}

const asTeam = (name: string) => (name === "project" ? "team" : name.replace(/^project:/, "team:"));
const each = <Value,>(all: Record<string, Value> | undefined, change: (value: Value) => Value) => Object.fromEntries(Object.entries(all ?? {}).map(([key, value]) => [key, change(value)]));

/** What was kept while teams were called projects. Views, looks and filters stay. The rest is a copy of what the server has, and is read again. */
function keptAsTeams(state: Store): Store {
  return {
    ...state,
    teams: [],
    setups: [],
    projects: [],
    cycles: [],
    tasks: [],
    displays: each(state.displays, (display) => ({
      ...display,
      ...(display.groupBy ? { groupBy: asTeam(display.groupBy) as TaskGrouping } : {}),
      ...(display.hidden ? { hidden: display.hidden.map(asTeam) as TaskShown[] } : {}),
      ...(display.folded ? { folded: display.folded.map(asTeam) } : {}),
    })),
    filters: each(state.filters, (filter) => ({ ...filter, subjects: filter.subjects.map((item) => ({ ...item, subject: asTeam(item.subject) as FilterSubject })) })),
  };
}

/** What was kept while one list held every Space's tasks. Each Space starts with how that list looked, and the calendar isn't a view anymore. */
function keptPerSpace(state: Store): Store {
  const spaces = useChats.getState().spaces.map((space) => space.id);
  const spread = <Value,>(all: Record<string, Value> | undefined): Record<string, Value> =>
    Object.fromEntries(Object.entries(all ?? {}).flatMap(([key, value]) => (/^all(:|$)/.test(key) ? spaces.map((id) => [id + key.slice(3), value]) : [[key, value]])));
  return { ...state, views: spread(each(state.views, (stored) => readTeamViews(stored) ?? defaultViews)), displays: spread(state.displays), filters: spread(state.filters) };
}

/** Before version 2 teams were kept as projects, and before 3 one list was open for all Spaces. */
function keptBefore(kept: Store, version: number): Store {
  const open = [...(kept.teams ?? []), ...(kept.projects ?? [])].find((item) => item.id === kept.scope);
  return { ...keptPerSpace(version < 2 ? keptAsTeams(keptViews(kept)) : kept), openTeams: open ? { [open.space_id]: open.id } : {} };
}

let latest = 0;
const isKept = (task: SpaceTask) => taskIsOpen(task) && !task.archived_at;

/** Everything Tasks reads. The server keeps it, so no computer has to be awake. */
export const useTasks = create<Store>()(
  persist(
    (set, get) => {
  const taskOf = (id: string) => {
    const task = get().tasks.find((item) => item.id === id);
    if (!task) throw new Error("This task no longer exists.");
    return task;
  };
  const know = (tasks: SpaceTask[]) => set((state) => ({ tasks: put(state.tasks, tasks) }));
  /** The Space the open list is in, and the one team it is about. */
  const reach = () => {
    const { scope } = get();
    return { scope, space: useChats.getState().spaceId, within: isWholeSpace(scope) ? {} : { team: scope } };
  };
  const guarded = async (work: () => Promise<void>) => {
    try {
      await work();
      set({ problem: undefined });
    } catch (reason) {
      set({ problem: reasonOf(reason) });
    }
  };
  const readAgain = async (id: string) => {
    if (get().details[id]) await get().read(id).catch(() => undefined);
  };
  return {
    ready: false,
    teams: [],
    setups: [],
    projects: [],
    cycles: [],
    labels: [],
    tasks: [],
    details: {},
    finished: {},
    archived: {},
    scope: useChats.getState().spaceId,
    openTeams: {},
    show: (scope) =>
      set(({ teams, openTeams }) => {
        const team = teams.find((item) => item.id === scope);
        const next = team ? { ...openTeams, [team.space_id]: team.id } : without(openTeams, scope);
        return { openTeams: next, scope: listOf(useChats.getState().spaceId, next) };
      }),
    views: {},
    displays: {},
    filters: {},
    changeViews: (change) => set((state) => ({ views: { ...state.views, [state.scope]: change(viewsOf(state)) } })),
    copyView: (id) =>
      set(({ scope, views, displays, filters }) => {
        const next = duplicateView(viewsOf({ scope, views }), id);
        const [from, to] = [`${scope}:${id}`, `${scope}:${next.activeId}`];
        return {
          views: { ...views, [scope]: next },
          displays: displays[from] ? { ...displays, [to]: displays[from] } : displays,
          filters: filters[from] ? { ...filters, [to]: filters[from] } : filters,
        };
      }),
    dropView: (id) =>
      set(({ scope, views, displays, filters }) => {
        const now = viewsOf({ scope, views });
        const next = removeView(now, id);
        return next === now ? {} : { views: { ...views, [scope]: next }, displays: without(displays, `${scope}:${id}`), filters: without(filters, `${scope}:${id}`) };
      }),
    changeDisplay: (change) =>
      set((state) => {
        const at = placeOf(state);
        return { displays: { ...state.displays, [at]: { ...state.displays[at], ...change } } };
      }),
    resetDisplay: () => get().changeDisplay(displayReset),
    setFilter: (filter) =>
      set((state) => {
        const at = placeOf(state);
        return { filters: filter.query || filterCount(filter) ? { ...state.filters, [at]: filter } : without(state.filters, at) };
      }),
    order: [],
    setOrder: (order) => set({ order }),
    started: {},
    setStarted: (teamId, tasks) => set((state) => ({ started: { ...state.started, [teamId]: { tasks: gettingStartedCards.flatMap((card) => tasks[card.step]?.id ?? []) } } })),
    hideStarted: (teamId) => set(({ started }) => (started[teamId] ? { started: { ...started, [teamId]: { ...started[teamId], hidden: true } } } : {})),
    drafts: {},
    setDraft: (taskId, text) => set((state) => ({ drafts: { ...state.drafts, [taskId]: text } })),
    dismiss: () => set({ problem: undefined }),
    load: async (only) => {
      const asked = only ? latest : ++latest;
      const spaces = useChats.getState().spaces.map((space) => space.id);
      const results = await Promise.allSettled(
        (only ? spaces.filter((id) => only.includes(id)) : spaces).map(async (id) => {
          const [{ teams }, { setups }, { projects }, { cycles }, { labels }, { tasks }] = await Promise.all([
            tasksApi.teams(id),
            tasksApi.setups(id),
            tasksApi.projects(id),
            tasksApi.cycles(id),
            tasksApi.labels(id),
            tasksApi.openTasks(id),
          ]);
          return { id, teams, setups, projects, cycles, labels, tasks };
        }),
      );
      // A newer question's answer must not be replaced by an older one.
      if (asked !== latest) return;
      const read = results.flatMap((result) => (result.status === "fulfilled" ? result.value : []));
      const failed = results.find((result) => result.status === "rejected");
      const again = new Set(read.map((space) => space.id));
      // A Space that didn't answer keeps what was last known of it. One the person left goes.
      const stays = (space: string) => spaces.includes(space) && !again.has(space);
      set((state) => {
        const kept = state.teams.filter((item) => stays(item.space_id));
        const teams = [...kept, ...read.flatMap((space) => space.teams)].sort((a, b) => a.position - b.position);
        // A team that was deleted, or that the person was taken off, can't stay open.
        const openTeams = spaces.length ? Object.fromEntries(Object.entries(state.openTeams).filter(([, id]) => teams.some((item) => item.id === id))) : state.openTeams;
        return {
          openTeams,
          scope: listOf(useChats.getState().spaceId, openTeams),
          ready: state.ready || read.length > 0 || !spaces.length,
          problem: failed && reasonOf(failed.reason),
          teams,
          setups: [...state.setups.filter((item) => kept.some((team) => team.id === item.team_id)), ...read.flatMap((space) => space.setups)],
          projects: [...state.projects.filter((item) => stays(item.space_id)), ...read.flatMap((space) => space.projects)].sort((a, b) => a.position - b.position),
          cycles: [...state.cycles.filter((item) => kept.some((team) => team.id === item.team_id)), ...read.flatMap((space) => space.cycles)],
          labels: [...state.labels.filter((item) => stays(item.space_id)), ...read.flatMap((space) => space.labels)],
          tasks: put(state.tasks.filter((task) => spaces.includes(task.space_id) && (stays(task.space_id) || !isKept(task))), read.flatMap((space) => space.tasks)),
        };
      });
    },
    loadFinished: (more) =>
      guarded(async () => {
        const { scope, space, within } = reach();
        const before = more ? get().finished[scope]?.next : undefined;
        if (!space || (more && !before)) return;
        const { tasks, next } = await tasksApi.closedTasks(space, within, before);
        know(tasks);
        set((state) => ({ finished: { ...state.finished, [scope]: { next } } }));
      }),
    loadArchived: () =>
      guarded(async () => {
        const { scope, space, within } = reach();
        if (!space) return;
        const { tasks } = await tasksApi.archivedTasks(space, within);
        know(tasks);
        set((state) => ({ archived: { ...state.archived, [scope]: {} } }));
      }),
    read: async (id, spaceId) => {
      const space = get().tasks.find((item) => item.id === id)?.space_id ?? spaceId;
      if (!space) throw new Error("This task no longer exists.");
      const detail = await tasksApi.task(space, id);
      set((state) => ({ details: { ...state.details, [id]: detail }, tasks: put(state.tasks, [detail.task, ...detail.subtasks]) }));
      return detail;
    },
    change: async (id, change, together) => {
      const before = taskOf(id);
      know([{ ...before, ...shownChange(change) }]);
      try {
        const saved = await tasksApi.updateTask(before.space_id, id, change);
        know([saved]);
        set({ problem: undefined });
        void readAgain(id);
        // A finished task that repeats leaves its next one behind, and its parent counts it.
        if (!together && (change.status || change.column_id)) void get().load();
        return saved;
      } catch (reason) {
        know([before]);
        set({ problem: reasonOf(reason) });
        throw reason;
      }
    },
    act: async (id, work) => {
      const task = taskOf(id);
      await work(tasksApi, task);
      await get().read(id);
    },
    create: async (spaceId, input) => {
      const made = await tasksApi.createTask(spaceId, input);
      know([made]);
      if (input.parent_task_id) void readAgain(input.parent_task_id);
      return made;
    },
    move: async (id, teamId) => {
      const moved = await tasksApi.move(taskOf(id).space_id, id, teamId);
      know([moved]);
      void readAgain(id);
      return moved;
    },
    duplicate: async (id) => {
      const made = await tasksApi.duplicate(taskOf(id).space_id, id);
      know([made]);
      return made;
    },
    remove: async (id) => {
      const task = taskOf(id);
      await tasksApi.deleteTask(task.space_id, id);
      set((state) => ({ tasks: state.tasks.filter((item) => item.id !== id) }));
      if (task.parent_task_id) void readAgain(task.parent_task_id);
    },
  };
},
    {
      name: "tasks",
      storage: keptOnPhone(),
      version: 3,
      migrate: (kept, version) => keptBefore(kept as Store, version),
      partialize: ({ teams, setups, projects, cycles, labels, tasks, openTeams, views, displays, filters, started }) => ({ teams, setups, projects, cycles, labels, tasks, openTeams, views, displays, filters, started }) as Store,
      merge: (kept, now) => {
        const next = { ...now, ...(kept as Partial<Store>) };
        return { ...next, scope: listOf(useChats.getState().spaceId, next.openTeams) };
      },
    },
  ),
);

// Each Space comes back on the list it was left on.
useChats.subscribe(({ spaceId }, before) => {
  if (spaceId !== before.spaceId) useTasks.setState(({ openTeams }) => ({ scope: listOf(spaceId, openTeams) }));
});

export const inScope = (task: SpaceTask, scope: TaskScope) => task.space_id === scope || task.team_id === scope;

/** Whether a team isn't put away. */
export const isActive = (team: SpaceTeam) => !team.archived_at;
/** The teams a list is about. */
export const teamsOf = (scope: TaskScope, teams: readonly SpaceTeam[]) => teams.filter((team) => isActive(team) && (team.space_id === scope || team.id === scope));

/** The open Space's teams, with the ones put away. */
export function useSpaceTeams() {
  const teams = useTasks((state) => state.teams);
  const spaceId = useChats((state) => state.spaceId);
  return useMemo(() => teams.filter((team) => team.space_id === spaceId), [spaceId, teams]);
}

export const useTeam = (id: string | undefined) => useTasks((state) => state.teams.find((item) => item.id === id));
export const useProject = (id: string | undefined) => useTasks((state) => state.projects.find((item) => item.id === id));
export const useSetup = (teamId: string | undefined) => useTasks((state) => state.setups.find((item) => item.team_id === teamId));

/** A Space's people as the task words need them. */
export function useTaskPeople() {
  const people = useChats((state) => state.people);
  return useMemo(() => ({ members: people.map(({ id, name }) => ({ user_id: id, name })) }), [people]);
}

const plainDisplay = { ...defaultDisplay, folded: [] };

/** The open list's views, and how the open one looks and what it is narrowed to. */
export function useTaskView() {
  const scope = useTasks((state) => state.scope);
  const views = useTasks(viewsOf);
  const view = activeView(views);
  const chosen = useTasks((state) => state.displays[`${scope}:${view.id}`]);
  const filter = useTasks((state) => state.filters[`${scope}:${view.id}`]) ?? noFilter;
  const setup = useSetup(scope);
  const display = useMemo<TaskDisplay>(
    () => ({ ...plainDisplay, ...chosen, layout: view.layout, includeSubtasks: chosen?.includeSubtasks ?? setup?.include_subtasks ?? true }),
    [chosen, setup?.include_subtasks, view.layout],
  );
  return { scope, views: views.views, view, display, filter, setup };
}

/** Every task the open view holds, before its filter narrows it. */
export function useHeldTasks() {
  const { tasks, scope, teams, view } = useTasks(useShallow((state) => ({ tasks: state.tasks, scope: state.scope, teams: state.teams, view: activeView(viewsOf(state)) })));
  return useMemo(() => {
    const me = currentUserId();
    const putAway = new Set(teams.filter((team) => team.archived_at).map((team) => team.id));
    // A board has a column for what is done, also when its view is about what is left.
    const finishing = (task: SpaceTask) => view.id === "active" && view.layout === "board" && task.status === "done";
    return tasks.filter((task) => inScope(task, scope) && !putAway.has(task.team_id) && (viewHolds(view.id, task, me) || finishing(task)));
  }, [teams, scope, tasks, view]);
}

/** The tasks the open view shows, in its order, before they are put under headings. */
export const viewedTasks = (inside: SpaceTask[], filter: TaskFilter, { includeSubtasks, weekStart, sort }: TaskDisplay) =>
  sortTasks(filterTasks(inside.filter((task) => includeSubtasks || !task.parent_task_id), filter, weekStart), sort);

/** A task in full, and what reads it again. */
export function useTaskDetail(id: string, spaceId?: string) {
  const detail = useTasks((state) => state.details[id]);
  const read = useTasks((state) => state.read);
  const load = useCallback(() => read(id, spaceId), [id, read, spaceId]);
  return { detail, load };
}

/** Changes a task from a row or a menu. Why it failed is shown where the tasks are. */
export const changeTask = (id: string, change: TaskChange) => void useTasks.getState().change(id, change).catch(() => undefined);

/** Changes several tasks at once. Those the server refused stay as they were, and why is thrown once all were tried. */
export async function changeTasks(tasks: readonly SpaceTask[], change: TaskChange | ((task: SpaceTask) => TaskChange)) {
  const { change: apply, load } = useTasks.getState();
  const done = await Promise.allSettled(tasks.map((task) => apply(task.id, typeof change === "function" ? change(task) : change, true)));
  void load();
  const failed = done.filter((result) => result.status === "rejected");
  if (failed[0]) throw new Error(some(failed.length, tasks.length, failed[0].reason));
}

/** Deletes several, as `changeTasks` changes them. */
export async function removeTasks(tasks: readonly SpaceTask[]) {
  const done = await Promise.allSettled(tasks.map((task) => useTasks.getState().remove(task.id)));
  const failed = done.filter((result) => result.status === "rejected");
  if (failed[0]) throw new Error(some(failed.length, tasks.length, failed[0].reason));
}

const some = (failed: number, all: number, reason: unknown) => (all === 1 ? reasonOf(reason) : `${failed} of ${all} tasks didn’t change. ${reasonOf(reason)}`);
