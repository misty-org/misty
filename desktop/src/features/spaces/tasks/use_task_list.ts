import { useEffect, useMemo } from "react";
import { createUiMemory } from "@misty/ui";
import type { SavedView, SpaceProject, TeamCycle } from "@misty/work/tasks/project_types";
import {
  defaultDisplay,
  viewFilter,
  viewHolds,
  viewSeed,
  type TaskLayout,
} from "@misty/work/tasks/task_display";
import type { SpaceTask, SpaceTeam, TaskChange, TaskWithin } from "@misty/work/tasks/task_types";
import { noFilter } from "@misty/work/tasks/task_view";
import {
  lookConfig,
  looks,
  openTabs,
  readLook,
  takeOldViews,
  useTaskLook,
  type TaskLook,
} from "./task_display";
import { inTeam, type TaskScope } from "./task_scope";
import { tasksAPI } from "./tasks_api";
import type { SpaceWork } from "./use_space_work";

/** One way into the open list: one that comes with it, or a view someone saved for it. */
export interface ListTab {
  id: string;
  name: string;
  saved?: SavedView;
}

const plain = (id: string, name: string): ListTab => ({ id, name });
const workTabs = [
  plain("active", "Active"),
  plain("backlog", "Backlog"),
  plain("all", "All tasks"),
];
const ownTabs = [
  plain("mine", "Assigned"),
  plain("created", "Created"),
  plain("subscribed", "Subscribed"),
  plain("recent", "Recent"),
];
/** A project's first tab is about the project, and lists nothing. */
export const overviewTab = "overview";

const startingLooks: Record<string, TaskLook["display"]> = {
  triage: { groupBy: "none", sort: { field: "created", descending: true } },
  recent: { groupBy: "none", sort: { field: "updated", descending: true } },
  calendar: { layout: "calendar" },
};

/** The tasks the person opened or changed here last, the newest first. */
const recents = createUiMemory<string[]>({
  scope: "tasks-recent",
  normalize: (stored) =>
    Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : undefined,
});
export const noteRecent = (spaceId: string, taskId: string) =>
  recents.set(spaceId, (known = []) =>
    [taskId, ...known.filter((id) => id !== taskId)].slice(0, 100),
  );

interface ListPlan {
  /** What its tab and its looks are kept under. */
  memory: string;
  tabs: ListTab[];
  start: string;
  within: TaskWithin;
  /** What a task made in it starts with. */
  seed: TaskChange;
}

function planOf(
  scope: TaskScope,
  work: SpaceWork,
  view: SavedView | undefined,
  project: SpaceProject | undefined,
  cycle: TeamCycle | undefined,
): ListPlan {
  const saved = (key: "team_id" | "project_id", id: string): ListTab[] =>
    work.views
      .filter((item) => item.kind === "tasks" && item[key] === id)
      .map((item) => ({ id: item.id, name: item.name, saved: item }));
  const one = (id: string, name: string, memory = id): ListPlan => ({
    memory,
    tabs: [plain(id, name)],
    start: id,
    within: {},
    seed: {},
  });
  switch (scope.kind) {
    case "mine":
      return { ...one("mine", "Assigned"), memory: "all", tabs: ownTabs };
    case "calendar":
      return one("calendar", "Calendar", "all");
    case "team":
      return {
        memory: scope.id,
        tabs: [...workTabs, ...saved("team_id", scope.id)],
        start: "active",
        within: { team: scope.id },
        seed: { team_id: scope.id },
      };
    case "triage":
      return {
        ...one("triage", "Triage", scope.id),
        within: { team: scope.id },
        seed: { team_id: scope.id },
      };
    case "cycle":
      return {
        ...one("cycle", "Tasks", cycle?.team_id ?? scope.id),
        within: { cycle: scope.id },
        seed: { cycle_id: scope.id, ...(cycle ? { team_id: cycle.team_id } : {}) },
      };
    case "project":
      return {
        memory: `project:${scope.id}`,
        tabs: [
          plain(overviewTab, "Overview"),
          plain("all", "Tasks"),
          ...saved("project_id", scope.id),
        ],
        start: overviewTab,
        within: { project: scope.id },
        seed: { project_id: scope.id, ...(project ? { team_id: project.team_ids[0] } : {}) },
      };
    case "view":
      return {
        memory: "view",
        tabs: view ? [{ id: view.id, name: view.name, saved: view }] : [plain(scope.id, "View")],
        start: scope.id,
        within: view?.project_id
          ? { project: view.project_id }
          : view?.team_id
            ? { team: view.team_id }
            : {},
        seed: {
          ...(view?.project_id ? { project_id: view.project_id } : {}),
          ...(view?.team_id ? { team_id: view.team_id } : {}),
        },
      };
    default:
      return { ...one("active", "Active"), memory: "all", tabs: workTabs };
  }
}

/** What the open tab of a place is kept under. */
const tabKeyOf = (spaceId: string, scope: TaskScope) =>
  `${spaceId}:${scope.kind}:${"id" in scope ? scope.id : ""}`;

/** Makes a tab the one a place opens at. */
export const chooseTab = (spaceId: string, scope: TaskScope, tab: string) =>
  openTabs.set(tabKeyOf(spaceId, scope), () => tab);

/** How long a personal view waits for the next change before it saves itself. */
const settleTime = 900;

/** The open place's list: its tabs, and how the open one looks and is narrowed. */
export function useTaskList({
  scope,
  work,
  teams,
  me,
}: {
  scope: TaskScope;
  work: SpaceWork;
  teams: readonly SpaceTeam[];
  me: string;
}) {
  const { spaceId, changeView } = work;
  const id = "id" in scope ? scope.id : undefined;
  const view = scope.kind === "view" ? work.views.find((item) => item.id === id) : undefined;
  const cycle = scope.kind === "cycle" ? work.cycles.find((item) => item.id === id) : undefined;
  const project =
    scope.kind === "project" ? work.projects.find((item) => item.id === id) : undefined;
  const plan = planOf(scope, work, view, project, cycle);

  const tabKey = tabKeyOf(spaceId, scope);
  const kept = openTabs.useEntry(tabKey);
  const tab =
    plan.tabs.find((item) => item.id === kept) ??
    plan.tabs.find((item) => item.id === plan.start) ??
    plan.tabs[0]!;
  const saved = tab.saved;
  const key = saved ? `view:${saved.id}` : `${spaceId}:${plan.memory}:${tab.id}`;
  const start = useMemo<TaskLook>(
    () =>
      saved ? readLook(saved.config) : { display: startingLooks[tab.id] ?? {}, filter: noFilter },
    [saved, tab.id],
  );
  const look = useTaskLook(key, start);
  const layout: TaskLayout = tab.id === "calendar" ? "calendar" : look.display.layout;

  /** The look as a view would keep it, over what the view had. */
  const { display: ownDisplay, filter } = look;
  const config = () => {
    const local = looks.read(key);
    return lookConfig({ display: { ...start.display, ...local.display }, filter });
  };
  const publish = async () => {
    if (!saved) return;
    const sent = JSON.stringify(looks.read(key));
    await changeView(saved, { config: config() });
    if (JSON.stringify(looks.read(key)) === sent) looks.clear(key);
  };
  // A view of one's own keeps every change. One that others use waits to be told.
  const settles = Boolean(saved && !saved.shared && saved.can_manage && look.changed);
  useEffect(() => {
    if (!settles) return;
    const timer = window.setTimeout(() => void publish().catch(() => undefined), settleTime);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settles, key, ownDisplay.layout, JSON.stringify(ownDisplay), JSON.stringify(filter)]);

  const recent = recents.useEntry(spaceId);
  const followed = useMemo(() => new Set(work.subscriptions), [work.subscriptions]);
  const { within } = plan;
  const inPlace = (task: SpaceTask) =>
    (!within.team || task.team_id === within.team) &&
    (!within.project || task.project_id === within.project) &&
    (!within.cycle || task.cycle_id === within.cycle);
  const holds = (task: SpaceTask) => {
    if (!inPlace(task)) return false;
    if (tab.id === "subscribed") return followed.has(task.id);
    if (tab.id === "recent") return Boolean(recent?.includes(task.id));
    if (tab.id === "triage") return task.status === "triage";
    return viewHolds(tab.id, task, me);
  };

  const teamId = inTeam(scope)
    ? scope.id
    : (cycle?.team_id ??
      view?.team_id ??
      (project?.team_ids.length === 1 ? project.team_ids[0] : undefined));
  return {
    team: teamId ? teams.find((item) => item.id === teamId) : undefined,
    view,
    cycle,
    project,
    tabs: plan.tabs,
    tab,
    saved,
    within,
    key,
    layout,
    look,
    display: look.display,
    /** How it looks until someone arranges it. */
    startDisplay: start.display,
    filter: look.filter,
    seed: {
      ...plan.seed,
      ...viewSeed(tab.id, me),
      ...(tab.id === "triage" ? { status: "triage" as const } : {}),
    } satisfies TaskChange,
    holds,
    inPlace,
    openTab: (next: string) => chooseTab(spaceId, scope, next),
    /** Whether the open view was changed here and others still see it as it was. */
    unpublished: Boolean(saved?.shared && look.changed),
    publish,
    putBack: () => looks.clear(key),
    /** What a view made from this list holds. */
    config: () => {
      const { subjects } = look.filter;
      return lookConfig({
        display: { ...defaultDisplay, ...look.display, layout },
        filter: {
          query: look.filter.query,
          subjects: [
            ...viewFilter(tab.id, me).filter(
              ({ subject }) => !subjects.some((item) => item.subject === subject),
            ),
            ...subjects,
          ],
        },
      });
    },
  };
}

export type TaskListState = ReturnType<typeof useTaskList>;

/** Saves the views this device kept before the server did, once, as the person's own. */
export function useOldViews(work: SpaceWork, teams: readonly SpaceTeam[], ready: boolean) {
  const { spaceId, viewsReady, placeView } = work;
  const teamIds = teams.map((team) => team.id).join();
  useEffect(() => {
    if (!ready || !viewsReady) return;
    const save = async () => {
      const lists = ["all", ...teamIds.split(",")].map((id) => `${spaceId}:${id}`);
      for (const place of ["all:all", ...lists]) {
        const old = takeOldViews(place);
        const teamId = place.endsWith(":all") ? undefined : place.slice(spaceId.length + 1);
        try {
          for (const { name, look } of old.views)
            placeView(
              await tasksAPI.createView(spaceId, {
                name,
                kind: "tasks",
                shared: false,
                config: lookConfig(look),
                ...(teamId ? { team_id: teamId } : {}),
              }),
            );
        } catch {
          old.giveBack();
        }
      }
    };
    void save();
  }, [ready, viewsReady, spaceId, teamIds, placeView]);
}
