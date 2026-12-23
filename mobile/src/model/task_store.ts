import { filterTasks, manualSort, noFilter, sortTasks, taskInScope, type TaskFilter, type TaskSort } from "@misty/work/tasks/task_view";
import { shownChange } from "@misty/work/tasks/task_lists";
import { createTasksAPI, type TasksAPI } from "@misty/work/tasks/tasks_api";
import { taskIsOpen, type ProjectSetup, type SpaceProject, type SpaceTask, type TaskChange, type TaskDetail, type TaskLabel } from "@misty/work/tasks/task_types";
import { useCallback, useMemo } from "react";
import { create } from "zustand";
import { reasonOf } from "./asked";
import { me, useChats } from "./chat_store";
import { server } from "./server";

export const tasksApi: TasksAPI = createTasksAPI((path, init) => server(path, init));

/** The person's own tasks in every Space, everyone's, or one project's by its ID. */
export type TaskScope = "mine" | "all" | (string & {});
export type TaskGrouping = "status" | "due" | "project";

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
  groupBy: TaskGrouping;
  sort: TaskSort;
  filter: TaskFilter;
  show: (scope: TaskScope) => void;
  setGroupBy: (groupBy: TaskGrouping) => void;
  setSort: (sort: TaskSort) => void;
  setFilter: (filter: TaskFilter) => void;
  /** Comments that were typed and not posted, by their task. */
  drafts: Record<string, string>;
  setDraft: (taskId: string, text: string) => void;
  dismiss: () => void;
  load: () => Promise<void>;
  loadFinished: (more?: boolean) => Promise<void>;
  loadArchived: () => Promise<void>;
  /** Reads a task in full. `spaceId` is needed only for one that was never on a list. */
  read: (id: string, spaceId?: string) => Promise<TaskDetail>;
  /** Shows a change at once and takes it back when the server refuses it. */
  change: (id: string, change: TaskChange) => Promise<SpaceTask>;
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

let latest = 0;
const isKept = (task: SpaceTask) => taskIsOpen(task) && !task.archived_at;

/** Everything Tasks reads. The server keeps it, so no computer has to be awake. */
export const useTasks = create<Store>((set, get) => {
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
    groupBy: "status",
    sort: manualSort,
    filter: noFilter,
    show: (scope) => set({ scope, filter: noFilter }),
    setGroupBy: (groupBy) => set({ groupBy }),
    setSort: (sort) => set({ sort }),
    setFilter: (filter) => set({ filter }),
    drafts: {},
    setDraft: (taskId, text) => set((state) => ({ drafts: { ...state.drafts, [taskId]: text } })),
    dismiss: () => set({ problem: undefined }),
    load: async () => {
      const asked = ++latest;
      const spaces = useChats.getState().spaces.map((space) => space.id);
      const results = await Promise.allSettled(
        spaces.map(async (id) => {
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
        return {
          ready: state.ready || read.length > 0 || !spaces.length,
          problem: failed && reasonOf(failed.reason),
          projects: [...kept, ...read.flatMap((space) => space.projects)].sort((a, b) => a.position - b.position),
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
    change: async (id, change) => {
      const before = taskOf(id);
      know([{ ...before, ...shownChange(change) }]);
      try {
        const saved = await tasksApi.updateTask(before.space_id, id, change);
        know([saved]);
        set({ problem: undefined });
        void readAgain(id);
        // A finished task that repeats leaves its next one behind, and its parent counts it.
        if (change.status || change.column_id) void get().load();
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
});

export const inScope = (task: SpaceTask, scope: TaskScope) => taskInScope(task, scope, me);

/** Whether a project isn't put away. */
export const isActive = (project: SpaceProject) => !project.archived_at;

export const useProject = (id: string | undefined) => useTasks((state) => state.projects.find((item) => item.id === id));
export const useSetup = (projectId: string | undefined) => useTasks((state) => state.setups.find((item) => item.project_id === projectId));

/** A Space's people as the task words need them. */
export function useTaskPeople() {
  const people = useChats((state) => state.people);
  return useMemo(() => ({ members: people.map(({ id, name }) => ({ user_id: id, name })) }), [people]);
}

/** The tasks the open list shows, before they are put under headings. */
export function useListedTasks() {
  const { tasks, scope, filter, sort, projects, setups } = useTasks();
  return useMemo(() => {
    const putAway = new Set(projects.filter((project) => project.archived_at).map((project) => project.id));
    const plain = setups.find((setup) => setup.project_id === scope)?.include_subtasks === false;
    const inside = tasks.filter((task) => inScope(task, scope) && !putAway.has(task.project_id) && !(plain && task.parent_task_id));
    return sortTasks(filterTasks(inside, filter), sort);
  }, [filter, projects, scope, setups, sort, tasks]);
}

/** A task in full, and what reads it again. */
export function useTaskDetail(id: string, spaceId?: string) {
  const detail = useTasks((state) => state.details[id]);
  const read = useTasks((state) => state.read);
  const load = useCallback(() => read(id, spaceId), [id, read, spaceId]);
  return { detail, load };
}

/** Changes a task from a row or a menu. Why it failed is shown where the tasks are. */
export const changeTask = (id: string, change: TaskChange) => void useTasks.getState().change(id, change).catch(() => undefined);
