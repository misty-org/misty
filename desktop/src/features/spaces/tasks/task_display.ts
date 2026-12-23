import { useCallback } from "react";
import { createUiMemory, type WeekStart } from "@misty/ui";
import {
  manualSort,
  noFilter,
  type SubjectFilter,
  type TaskFilter,
  type TaskSort,
} from "@misty/work/tasks/task_view";

export type TaskLayout = "list" | "board" | "calendar" | "timeline";
export type TaskShown = "key" | "assignee" | "due" | "labels" | "priority" | "checklist";

export type TaskGrouping = "status" | "due" | "project";

export interface TaskDisplay {
  layout: TaskLayout;
  scheduleLayout: "calendar" | "timeline";
  groupBy: TaskGrouping;
  sort: TaskSort;
  hidden: TaskShown[];
  hiddenFields: string[];
  includeSubtasks: boolean;
  weekStart: WeekStart;
  wrapTitles: boolean;
  showAllPerDay: boolean;
  folded: string[];
  expanded: string[];
}

const defaults: TaskDisplay = {
  layout: "list",
  scheduleLayout: "calendar",
  groupBy: "status",
  sort: manualSort,
  hidden: [],
  hiddenFields: [],
  includeSubtasks: true,
  weekStart: 1,
  wrapTitles: false,
  showAllPerDay: false,
  folded: ["closed", "canceled", "archived"],
  expanded: [],
};

export interface ProjectView {
  id: string;
  name: string;
  layout: TaskLayout;
}

interface StoredProjectViews {
  views: ProjectView[];
  activeId: string;
}

const defaultViews: ProjectView[] = [
  { id: "tasks", name: "Tasks", layout: "list" },
  { id: "board", name: "Board", layout: "board" },
  { id: "roadmap", name: "Roadmap", layout: "timeline" },
];

const validLayouts = new Set<TaskLayout>(["list", "board", "calendar", "timeline"]);

const projectViewsMemory = createUiMemory<StoredProjectViews>({
  scope: "tasks-project-views",
  normalize: (stored) => {
    if (!stored || typeof stored !== "object" || Array.isArray(stored)) return undefined;
    const raw = stored as { views?: unknown; activeId?: unknown };
    if (!Array.isArray(raw.views)) return undefined;
    const views = raw.views
      .filter(
        (item): item is ProjectView =>
          Boolean(item) &&
          typeof item === "object" &&
          typeof (item as ProjectView).id === "string" &&
          typeof (item as ProjectView).name === "string" &&
          validLayouts.has((item as ProjectView).layout),
      )
      .map((item) => ({ id: item.id, name: item.name, layout: item.layout }));
    if (!views.length) return undefined;
    const activeId =
      typeof raw.activeId === "string" && views.some((item) => item.id === raw.activeId)
        ? raw.activeId
        : views[0].id;
    return { views, activeId };
  },
});

const displays = createUiMemory<Partial<TaskDisplay>>({
  scope: "tasks-display",
  normalize: (stored) =>
    stored && typeof stored === "object" && !Array.isArray(stored)
      ? (stored as Partial<TaskDisplay>)
      : undefined,
});

interface StoredFilter {
  query: string;
  subjects: SubjectFilter[];
}

const filters = createUiMemory<StoredFilter>({
  scope: "tasks-filters",
  normalize: (stored) => {
    if (Array.isArray(stored)) return { query: "", subjects: stored as SubjectFilter[] };
    if (!stored || typeof stored !== "object") return undefined;
    const raw = stored as { query?: unknown; subjects?: unknown };
    return {
      query: typeof raw.query === "string" ? raw.query : "",
      subjects: Array.isArray(raw.subjects) ? (raw.subjects as SubjectFilter[]) : [],
    };
  },
});

function nextViewId(views: ProjectView[]) {
  let index = views.length + 1;
  while (views.some((item) => item.id === `view-${index}`)) index += 1;
  return `view-${index}`;
}

function nextViewName(views: ProjectView[]) {
  let index = views.length + 1;
  while (views.some((item) => item.name.toLowerCase() === `view ${index}`)) index += 1;
  return `View ${index}`;
}

export function useProjectViews(spaceId: string, scope: string) {
  const key = `${spaceId}:${scope}`;
  const stored = projectViewsMemory.useEntry(key);
  const views = stored?.views ?? defaultViews;
  const activeView = views.find((item) => item.id === stored?.activeId) ?? views[0];

  const select = useCallback(
    (id: string) =>
      projectViewsMemory.set(key, (current) => {
        const list = current?.views ?? defaultViews;
        if (!list.some((item) => item.id === id))
          return current ?? { views: list, activeId: list[0].id };
        return { views: list, activeId: id };
      }),
    [key],
  );

  const setLayout = useCallback(
    (layout: TaskLayout) =>
      projectViewsMemory.set(key, (current) => {
        const list = current?.views ?? defaultViews;
        const activeId = current?.activeId ?? list[0].id;
        return {
          views: list.map((item) => (item.id === activeId ? { ...item, layout } : item)),
          activeId,
        };
      }),
    [key],
  );

  const create = useCallback(
    (layout: TaskLayout = "list") => {
      let created: ProjectView | undefined;
      projectViewsMemory.set(key, (current) => {
        const list = current?.views ?? defaultViews;
        created = { id: nextViewId(list), name: nextViewName(list), layout };
        return { views: [...list, created], activeId: created.id };
      });
      return created;
    },
    [key],
  );

  const rename = useCallback(
    (id: string, name: string) => {
      const trimmed = name.trim();
      if (!trimmed) return;
      projectViewsMemory.set(key, (current) => {
        const list = current?.views ?? defaultViews;
        const activeId = current?.activeId ?? list[0].id;
        return {
          views: list.map((item) => (item.id === id ? { ...item, name: trimmed } : item)),
          activeId,
        };
      });
    },
    [key],
  );

  const duplicate = useCallback(
    (id: string) => {
      projectViewsMemory.set(key, (current) => {
        const list = current?.views ?? defaultViews;
        const source = list.find((item) => item.id === id);
        if (!source) return current ?? { views: list, activeId: list[0].id };
        const copy: ProjectView = {
          id: nextViewId(list),
          name: `${source.name} copy`,
          layout: source.layout,
        };
        const sourceKey = `${spaceId}:${scope}:${source.id}`;
        const copyKey = `${spaceId}:${scope}:${copy.id}`;
        const sourceDisplay = displays.get(sourceKey);
        if (sourceDisplay) displays.set(copyKey, { ...sourceDisplay });
        const sourceFilter = filters.get(sourceKey);
        if (sourceFilter) filters.set(copyKey, { ...sourceFilter });
        const at = list.findIndex((item) => item.id === id);
        const next = [...list];
        next.splice(at + 1, 0, copy);
        return { views: next, activeId: copy.id };
      });
    },
    [key, spaceId, scope],
  );

  const remove = useCallback(
    (id: string) => {
      projectViewsMemory.set(key, (current) => {
        const list = current?.views ?? defaultViews;
        if (list.length <= 1) return current ?? { views: list, activeId: list[0].id };
        const at = list.findIndex((item) => item.id === id);
        if (at < 0) return current ?? { views: list, activeId: list[0].id };
        const next = list.filter((item) => item.id !== id);
        const activeId =
          (current?.activeId ?? list[0].id) === id
            ? (next[Math.min(at, next.length - 1)]?.id ?? next[0].id)
            : (current?.activeId ?? list[0].id);
        const viewKey = `${spaceId}:${scope}:${id}`;
        displays.set(viewKey, undefined);
        filters.set(viewKey, undefined);
        return { views: next, activeId };
      });
    },
    [key, spaceId, scope],
  );

  return { views, activeView, select, setLayout, create, rename, duplicate, remove };
}

export function useTaskDisplay(spaceId: string, scope: string) {
  const key = `${spaceId}:${scope}`;
  const stored = displays.useEntry(key);
  const display: TaskDisplay = { ...defaults, ...stored };
  const update = useCallback(
    (change: Partial<TaskDisplay>) => displays.set(key, (current) => ({ ...current, ...change })),
    [key],
  );
  const reset = useCallback(
    () =>
      displays.set(key, (current) => ({
        ...current,
        sort: manualSort,
        hidden: [],
        hiddenFields: [],
      })),
    [key],
  );
  return { display, update, reset, subtasksChosen: stored?.includeSubtasks !== undefined };
}

export function useTaskFilterMemory(spaceId: string, scope: string) {
  const key = `${spaceId}:${scope}`;
  const stored = filters.useEntry(key);
  const query = stored?.query ?? "";
  const subjects = stored?.subjects ?? noFilter.subjects;
  const save = useCallback(
    (next: TaskFilter) =>
      filters.set(
        key,
        next.query || next.subjects.length
          ? { query: next.query, subjects: next.subjects }
          : undefined,
      ),
    [key],
  );
  return { query, subjects, save };
}
