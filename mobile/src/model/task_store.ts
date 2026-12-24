import {
  activeView,
  defaultDisplay,
  defaultViews,
  displayReset,
  duplicateView,
  removeView,
  type ProjectViews,
  type TaskDisplay,
} from "@misty/work/tasks/task_display";
import { gettingStartedCards } from "@misty/work/tasks/getting_started";
import { filterCount, filterTasks, noFilter, sortTasks, taskInScope, type TaskFilter } from "@misty/work/tasks/task_view";
import { shownChange } from "@misty/work/tasks/task_lists";
import { createTasksAPI, type TasksAPI } from "@misty/work/tasks/tasks_api";
import { taskIsOpen, type ProjectSetup, type SpaceProject, type SpaceTask, type TaskChange, type TaskDetail, type TaskLabel } from "@misty/work/tasks/task_types";
import { useCallback, useMemo } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { useShallow } from "zustand/react/shallow";
import { reasonOf } from "./reason";
import { currentUserId, useChats } from "./chat_store";
import { keptOnPhone } from "./kept";
import { server } from "./server";

export const tasksApi: TasksAPI = createTasksAPI((path, init) => server(path, init));

/** The person's own tasks in every Space, everyone's, or one project's by its ID. */
export type TaskScope = "mine" | "all" | (string & {});
/** Finished and archived tasks are read when someone looks at them, a page at a time. */
type Pages = Record<string, { next?: string }>;

type Store = {
  /** Set once the server answered. */
  ready: boolean;
  /** Why the last thing asked of the server failed. */
  problem?: string;
  projects: SpaceProject[];
  setups: ProjectSetup[];
  labels: TaskLabel[];
  /** Every task this phone knows: the open ones, and what it read of the others. */
  tasks: SpaceTask[];
  details: Record<string, TaskDetail>;
  /** What was read of the finished tasks, by the scope that asked. */
  finished: Pages;
  archived: Pages;
  scope: TaskScope;
  show: (scope: TaskScope) => void;
  /** The views of each list, how each is laid out and what it is narrowed to. They stay on this phone, as the desktop's stay on it. */
  views: Record<string, ProjectViews>;
  displays: Record<string, Partial<TaskDisplay>>;
  filters: Record<string, TaskFilter>;
  changeViews: (change: (views: ProjectViews) => ProjectViews) => void;
  /** Puts a copy of a view after it, with how it looks, and opens the copy. */
  copyView: (id: string) => void;
  dropView: (id: string) => void;
  changeDisplay: (change: Partial<TaskDisplay>) => void;
  resetDisplay: () => void;
  setFilter: (filter: TaskFilter) => void;
  /** The open list in its order, for going from one task to the next. */
  order: string[];
  setOrder: (ids: string[]) => void;
  /** The first steps in a project made on this phone, by project. */
  started: Record<string, { tasks: string[]; hidden?: boolean }>;
  setStarted: (projectId: string, tasks: readonly SpaceTask[]) => void;
  hideStarted: (projectId: string) => void;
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
  create: (spaceId: string, input: TaskChange & { project_id: string; title: string }) => Promise<SpaceTask>;
  move: (id: string, projectId: string) => Promise<SpaceTask>;
  duplicate: (id: string) => Promise<SpaceTask>;
  remove: (id: string) => Promise<void>;
};

const put = <Item extends { id: string }>(list: readonly Item[], items: readonly Item[]) => {
  const next = new Map(list.map((item) => [item.id, item]));
  for (const item of items) next.set(item.id, item);
  return [...next.values()];
};

/** Which list and which of its views is open. */
const placeOf = ({ scope, views }: Pick<Store, "scope" | "views">) => `${scope}:${activeView(views[scope] ?? defaultViews).id}`;
const without = <Value>(all: Record<string, Value>, key: string) => Object.fromEntries(Object.entries(all).filter(([name]) => name !== key));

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
  /** The Spaces a list reaches into, and the one project it is about. */
  const reach = () => {
    const { scope, projects } = get();
    const project = projects.find((item) => item.id === scope);
    const spaces = project ? [project.space_id] : useChats.getState().spaces.map((space) => space.id);
    return { key: scope, spaces, projectId: project?.id ?? "" };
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
    projects: [],
    setups: [],
    labels: [],
    tasks: [],
    details: {},
    finished: {},
    archived: {},
    scope: "mine",
    show: (scope) => set({ scope }),
    views: {},
    displays: {},
    filters: {},
    changeViews: (change) => set(({ scope, views }) => ({ views: { ...views, [scope]: change(views[scope] ?? defaultViews) } })),
    copyView: (id) =>
      set(({ scope, views, displays, filters }) => {
        const next = duplicateView(views[scope] ?? defaultViews, id);
        const [from, to] = [`${scope}:${id}`, `${scope}:${next.activeId}`];
        return {
          views: { ...views, [scope]: next },
          displays: displays[from] ? { ...displays, [to]: displays[from] } : displays,
          filters: filters[from] ? { ...filters, [to]: filters[from] } : filters,
        };
      }),
    dropView: (id) =>
      set(({ scope, views, displays, filters }) => {
        const now = views[scope] ?? defaultViews;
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
    setStarted: (projectId, tasks) => set((state) => ({ started: { ...state.started, [projectId]: { tasks: gettingStartedCards.flatMap((card) => tasks[card.step]?.id ?? []) } } })),
    hideStarted: (projectId) => set(({ started }) => (started[projectId] ? { started: { ...started, [projectId]: { ...started[projectId], hidden: true } } } : {})),
    drafts: {},
    setDraft: (taskId, text) => set((state) => ({ drafts: { ...state.drafts, [taskId]: text } })),
    dismiss: () => set({ problem: undefined }),
    load: async (only) => {
      const asked = only ? latest : ++latest;
      const spaces = useChats.getState().spaces.map((space) => space.id);
      const results = await Promise.allSettled(
        (only ? spaces.filter((id) => only.includes(id)) : spaces).map(async (id) => {
          const [{ projects }, { setups }, { labels }, { tasks }] = await Promise.all([tasksApi.projects(id), tasksApi.setups(id), tasksApi.labels(id), tasksApi.openTasks(id)]);
          return { id, projects, setups, labels, tasks };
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
        const kept = state.projects.filter((item) => stays(item.space_id));
        const projects = [...kept, ...read.flatMap((space) => space.projects)].sort((a, b) => a.position - b.position);
        const gone = spaces.length > 0 && !["mine", "all"].includes(state.scope) && !projects.some((item) => item.id === state.scope);
        return {
          // A project that was deleted, or that the person was taken off, can't stay open.
          scope: gone ? "mine" : state.scope,
          ready: state.ready || read.length > 0 || !spaces.length,
          problem: failed && reasonOf(failed.reason),
          projects,
          setups: [...state.setups.filter((item) => kept.some((project) => project.id === item.project_id)), ...read.flatMap((space) => space.setups)],
          labels: [...state.labels.filter((item) => stays(item.space_id)), ...read.flatMap((space) => space.labels)],
          tasks: put(state.tasks.filter((task) => spaces.includes(task.space_id) && (stays(task.space_id) || !isKept(task))), read.flatMap((space) => space.tasks)),
        };
      });
    },
    loadFinished: (more) =>
      guarded(async () => {
        const { key, spaces, projectId } = reach();
        const pages = await Promise.all(
          spaces.map(async (space) => {
            const at = `${key}/${space}`;
            const before = more ? get().finished[at]?.next : undefined;
            return more && !before ? { at, tasks: [] } : { at, ...(await tasksApi.closedTasks(space, projectId, before)) };
          }),
        );
        know(pages.flatMap((page) => page.tasks));
        set((state) => ({ finished: { ...state.finished, ...Object.fromEntries(pages.map(({ at, next }) => [at, { next }])) } }));
      }),
    loadArchived: () =>
      guarded(async () => {
        const { key, spaces, projectId } = reach();
        const pages = await Promise.all(spaces.map((space) => tasksApi.archivedTasks(space, projectId)));
        know(pages.flatMap((page) => page.tasks));
        set((state) => ({ archived: { ...state.archived, [key]: {} } }));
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
    move: async (id, projectId) => {
      const moved = await tasksApi.move(taskOf(id).space_id, id, projectId);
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
      partialize: ({ projects, setups, labels, tasks, scope, views, displays, filters, started }) => ({ projects, setups, labels, tasks, scope, views, displays, filters, started }),
    },
  ),
);

export const inScope = (task: SpaceTask, scope: TaskScope) => taskInScope(task, scope, currentUserId());

/** Whether a project isn't put away. */
export const isActive = (project: SpaceProject) => !project.archived_at;

export const useProject = (id: string | undefined) => useTasks((state) => state.projects.find((item) => item.id === id));
export const useSetup = (projectId: string | undefined) => useTasks((state) => state.setups.find((item) => item.project_id === projectId));

/** A Space's people as the task words need them. */
export function useTaskPeople() {
  const people = useChats((state) => state.people);
  return useMemo(() => ({ members: people.map(({ id, name }) => ({ user_id: id, name })) }), [people]);
}

const plainDisplay = { ...defaultDisplay, folded: [] };

/** The open list's views, and how the open one looks and what it is narrowed to. */
export function useTaskView() {
  const scope = useTasks((state) => state.scope);
  const views = useTasks((state) => state.views[scope]) ?? defaultViews;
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

/** Every task of the open list, before its view narrows it. */
export function useScopedTasks() {
  const { tasks, scope, projects } = useTasks(useShallow(({ tasks, scope, projects }) => ({ tasks, scope, projects })));
  return useMemo(() => {
    const putAway = new Set(projects.filter((project) => project.archived_at).map((project) => project.id));
    return tasks.filter((task) => inScope(task, scope) && !putAway.has(task.project_id));
  }, [projects, scope, tasks]);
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
