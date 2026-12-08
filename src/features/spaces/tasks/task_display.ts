import { useCallback } from "react";
import { createUiMemory, type WeekStart } from "@misty/ui";
import {
  manualSort,
  noFilter,
  type SubjectFilter,
  type TaskFilter,
  type TaskSort,
} from "./task_view";

export type TaskLayout = "list" | "board" | "calendar" | "timeline";
export type TaskShown = "key" | "assignee" | "due" | "labels" | "priority" | "checklist";

export type TaskGrouping = "status" | "due" | "project";

export interface TaskDisplay {
  layout: TaskLayout;
  scheduleLayout: "calendar" | "timeline";
  groupBy: TaskGrouping;
  sort: TaskSort;
  backlogSort: TaskSort;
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
  backlogSort: manualSort,
  hidden: [],
  hiddenFields: [],
  includeSubtasks: true,
  weekStart: 1,
  wrapTitles: false,
  showAllPerDay: false,
  folded: ["closed", "canceled", "archived"],
  expanded: [],
};

const displays = createUiMemory<Partial<TaskDisplay>>({
  scope: "tasks-display",
  normalize: (stored) =>
    stored && typeof stored === "object" && !Array.isArray(stored)
      ? (stored as Partial<TaskDisplay>)
      : undefined,
});

const filters = createUiMemory<SubjectFilter[]>({
  scope: "tasks-filters",
  normalize: (stored) => (Array.isArray(stored) ? (stored as SubjectFilter[]) : undefined),
});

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
        backlogSort: manualSort,
        hidden: [],
        hiddenFields: [],
      })),
    [key],
  );
  return { display, update, reset, subtasksChosen: stored?.includeSubtasks !== undefined };
}

export function useTaskFilterMemory(spaceId: string, scope: string) {
  const key = `${spaceId}:${scope}`;
  const subjects = filters.useEntry(key) ?? noFilter.subjects;
  const save = useCallback(
    (next: TaskFilter) => filters.set(key, next.subjects.length ? next.subjects : undefined),
    [key],
  );
  return { subjects, save };
}
