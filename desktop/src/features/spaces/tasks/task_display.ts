import { useCallback } from "react";
import { createUiMemory } from "@misty/ui";
import {
  activeView as openView,
  addView,
  defaultDisplay,
  defaultViews,
  displayReset,
  duplicateView,
  layOutView,
  readProjectViews,
  removeView,
  renameView,
  selectView,
  type ProjectViews,
  type TaskDisplay,
  type TaskLayout,
} from "@misty/work/tasks/task_display";
import { noFilter, type SubjectFilter, type TaskFilter } from "@misty/work/tasks/task_view";

const projectViewsMemory = createUiMemory<ProjectViews>({
  scope: "tasks-project-views",
  normalize: readProjectViews,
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

export function useProjectViews(spaceId: string, scope: string) {
  const key = `${spaceId}:${scope}`;
  const stored = projectViewsMemory.useEntry(key) ?? defaultViews;

  const change = useCallback(
    (next: (current: ProjectViews) => ProjectViews) =>
      projectViewsMemory.set(key, (current) => next(current ?? defaultViews)),
    [key],
  );
  const select = useCallback((id: string) => change((now) => selectView(now, id)), [change]);
  const setLayout = useCallback(
    (layout: TaskLayout) => change((now) => layOutView(now, layout)),
    [change],
  );
  const create = useCallback(
    (layout: TaskLayout = "list") => change((now) => addView(now, layout)),
    [change],
  );
  const rename = useCallback(
    (id: string, name: string) => change((now) => renameView(now, id, name)),
    [change],
  );
  const duplicate = useCallback(
    (id: string) =>
      change((now) => {
        const next = duplicateView(now, id);
        if (next === now) return now;
        const display = displays.get(`${key}:${id}`);
        if (display) displays.set(`${key}:${next.activeId}`, { ...display });
        const filter = filters.get(`${key}:${id}`);
        if (filter) filters.set(`${key}:${next.activeId}`, { ...filter });
        return next;
      }),
    [change, key],
  );
  const remove = useCallback(
    (id: string) =>
      change((now) => {
        const next = removeView(now, id);
        if (next === now) return now;
        displays.set(`${key}:${id}`, undefined);
        filters.set(`${key}:${id}`, undefined);
        return next;
      }),
    [change, key],
  );

  return {
    views: stored.views,
    activeView: openView(stored),
    select,
    setLayout,
    create,
    rename,
    duplicate,
    remove,
  };
}

export function useTaskDisplay(spaceId: string, scope: string) {
  const key = `${spaceId}:${scope}`;
  const stored = displays.useEntry(key);
  const display: TaskDisplay = { ...defaultDisplay, ...stored };
  const update = useCallback(
    (change: Partial<TaskDisplay>) => displays.set(key, (current) => ({ ...current, ...change })),
    [key],
  );
  const reset = useCallback(
    () => displays.set(key, (current) => ({ ...current, ...displayReset })),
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
