import { useCallback } from "react";
import { createUiMemory } from "@misty/ui";
import {
  defaultDisplay,
  displayReset,
  layoutNames,
  type TaskDisplay,
  type TaskLayout,
} from "@misty/work/tasks/task_display";
import { noFilter, type SubjectFilter, type TaskFilter } from "@misty/work/tasks/task_view";

/** How a list looks and what narrows it, as a saved view holds them. */
export interface TaskLook {
  display: Partial<TaskDisplay>;
  filter: TaskFilter;
}

const displays = createUiMemory<Partial<TaskDisplay>>({
  scope: "tasks-display",
  normalize: (stored) =>
    stored && typeof stored === "object" && !Array.isArray(stored)
      ? (stored as Partial<TaskDisplay>)
      : undefined,
});

function readFilter(stored: unknown): TaskFilter | undefined {
  if (Array.isArray(stored)) return { query: "", subjects: stored as SubjectFilter[] };
  if (!stored || typeof stored !== "object") return undefined;
  const raw = stored as { query?: unknown; subjects?: unknown };
  return {
    query: typeof raw.query === "string" ? raw.query : "",
    subjects: Array.isArray(raw.subjects) ? (raw.subjects as SubjectFilter[]) : [],
  };
}

const filters = createUiMemory<TaskFilter>({ scope: "tasks-filters", normalize: readFilter });

/** What a saved view holds, read from what the server keeps for it. */
export function readLook(config: Record<string, unknown>): TaskLook {
  const { display } = config;
  const kept = display && typeof display === "object" && !Array.isArray(display) ? display : {};
  return { display: kept as Partial<TaskDisplay>, filter: readFilter(config.filter) ?? noFilter };
}

/** What is folded or unfolded is the person's own and never part of a saved view. */
const ownOnly = ({ folded, expanded }: Partial<TaskDisplay>): Partial<TaskDisplay> => ({
  ...(folded ? { folded } : {}),
  ...(expanded ? { expanded } : {}),
});
const shared = ({ folded: _f, expanded: _e, ...rest }: Partial<TaskDisplay>) => rest;

export const lookConfig = ({ display, filter }: TaskLook): Record<string, unknown> => ({
  display: shared(display),
  filter,
});

export const looks = {
  read: (key: string): TaskLook => ({
    display: displays.get(key) ?? {},
    filter: filters.get(key) ?? noFilter,
  }),
  set: (key: string, change: (look: TaskLook) => TaskLook) => {
    const { display, filter } = change(looks.read(key));
    displays.set(key, () => display);
    filters.set(key, () => filter);
  },
  clear: (key: string) => {
    displays.set(key, (kept) => {
      const own = kept && ownOnly(kept);
      return own && Object.keys(own).length ? own : undefined;
    });
    filters.set(key, undefined);
  },
};

/** How one list looks on this device, over what it starts with. */
export function useTaskLook(key: string, start: TaskLook) {
  const ownDisplay = displays.useEntry(key);
  const ownFilter = filters.useEntry(key);
  const display: TaskDisplay = { ...defaultDisplay, ...start.display, ...ownDisplay };
  const filter = ownFilter ?? start.filter;
  const update = useCallback(
    (change: Partial<TaskDisplay>) => displays.set(key, (kept) => ({ ...kept, ...change })),
    [key],
  );
  const narrows = start.filter.query !== "" || start.filter.subjects.length > 0;
  const setFilter = useCallback(
    (next: TaskFilter) =>
      filters.set(
        key,
        // An emptied filter is a change too, where the list starts with one.
        next.query || next.subjects.length || narrows
          ? { query: next.query, subjects: next.subjects }
          : undefined,
      ),
    [key, narrows],
  );
  const reset = useCallback(
    () => displays.set(key, (kept) => ({ ...kept, ...displayReset })),
    [key],
  );
  return {
    display,
    filter,
    update,
    setFilter,
    reset,
    subtasksChosen: (ownDisplay ?? start.display).includeSubtasks !== undefined,
    /** Whether it differs here from what it starts with, apart from what is folded. */
    changed:
      ownFilter !== undefined || Boolean(ownDisplay && Object.keys(shared(ownDisplay)).length),
  };
}

/** The tab last open in each list. */
export const openTabs = createUiMemory<string>({
  scope: "tasks-tabs",
  normalize: (stored) => (typeof stored === "string" ? stored : undefined),
});

export interface OldView {
  name: string;
  look: TaskLook;
}

/** The views kept on this device before the server kept them. */
const oldViews = createUiMemory<{ id: string; name: string; layout: TaskLayout }[]>({
  scope: "tasks-project-views",
  normalize: (stored) => {
    const views = (stored as { views?: unknown } | undefined)?.views;
    if (!Array.isArray(views)) return undefined;
    const made = views.filter(
      (view): view is { id: string; name: string; layout: TaskLayout } =>
        typeof view?.id === "string" &&
        view.id.startsWith("view-") &&
        typeof view.name === "string" &&
        Object.hasOwn(layoutNames, view.layout),
    );
    return made.length ? made : undefined;
  },
});

/** Takes the old views of a list, with how each looked. Give them back if they can't be saved. */
export function takeOldViews(key: string): { views: OldView[]; giveBack(): void } {
  const kept = oldViews.get(key);
  if (kept) oldViews.set(key, undefined);
  return {
    views: (kept ?? []).map(({ id, name, layout }) => {
      const look = looks.read(`${key}:${id}`);
      return { name, look: { ...look, display: { ...look.display, layout } } };
    }),
    giveBack: () => {
      if (kept) oldViews.set(key, kept);
    },
  };
}
