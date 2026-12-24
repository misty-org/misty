import type { WeekStart } from "@misty/ui/tasks";
import { manualSort, type TaskSort, type TaskSortField } from "./task_view";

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

export const defaultDisplay: TaskDisplay = {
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

/** What Reset puts back. What is folded and how it is laid out stay. */
export const displayReset: Partial<TaskDisplay> = {
  sort: manualSort,
  hidden: [],
  hiddenFields: [],
};

export const isScheduled = (layout: TaskLayout) => layout === "calendar" || layout === "timeline";

export const layoutNames: Record<TaskLayout, string> = {
  list: "List",
  board: "Board",
  calendar: "Calendar",
  timeline: "Timeline",
};

export const groupingNames: Record<TaskGrouping, string> = {
  status: "Status",
  due: "Due date",
  project: "Project",
};

export const sortFields: { value: TaskSortField; label: string }[] = [
  { value: "manual", label: "Manual" },
  { value: "created", label: "Created" },
  { value: "priority", label: "Priority" },
  { value: "due", label: "Due date" },
  { value: "title", label: "Title" },
  { value: "number", label: "Task number" },
];

/** What a list is sorted by, inside a sentence. */
export const sortWords: Record<Exclude<TaskSortField, "manual">, string> = {
  created: "date created",
  priority: "priority",
  due: "due date",
  title: "title",
  number: "task number",
};

/** What a list is sorted by when that isn't by hand. */
export const sortedBy = (sort: TaskSort) =>
  sort.field === "manual" ? undefined : sortWords[sort.field];

/** The order a field starts in once it is picked. */
export const sortFrom = (field: TaskSortField): TaskSort => ({
  field,
  descending: field === "priority",
});

/** The facts a row or a card can leave out. */
export const shownFacts: { value: TaskShown; label: string }[] = [
  { value: "key", label: "Task keys" },
  { value: "assignee", label: "Assignees" },
  { value: "due", label: "Due dates" },
  { value: "labels", label: "Labels" },
  { value: "checklist", label: "Checklist progress" },
];

export const weekStarts: { value: WeekStart; label: string }[] = [
  { value: 0, label: "Sunday" },
  { value: 1, label: "Monday" },
  { value: 6, label: "Saturday" },
];

export interface ProjectView {
  id: string;
  name: string;
  layout: TaskLayout;
}

export interface ProjectViews {
  views: ProjectView[];
  activeId: string;
}

const firstViews: ProjectView[] = [
  { id: "tasks", name: "Tasks", layout: "list" },
  { id: "board", name: "Board", layout: "board" },
  { id: "roadmap", name: "Roadmap", layout: "timeline" },
];

/** The views every list of tasks starts with. */
export const defaultViews: ProjectViews = { views: firstViews, activeId: firstViews[0]!.id };

/** Kept views as they were read, or nothing when they can't be used. */
export function readProjectViews(stored: unknown): ProjectViews | undefined {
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
        Object.hasOwn(layoutNames, (item as ProjectView).layout),
    )
    .map((item) => ({ id: item.id, name: item.name, layout: item.layout }));
  if (!views.length) return undefined;
  const activeId =
    typeof raw.activeId === "string" && views.some((item) => item.id === raw.activeId)
      ? raw.activeId
      : views[0]!.id;
  return { views, activeId };
}

export const activeView = ({ views, activeId }: ProjectViews) =>
  views.find((item) => item.id === activeId) ?? views[0]!;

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

export const selectView = (current: ProjectViews, id: string): ProjectViews =>
  current.views.some((item) => item.id === id) ? { ...current, activeId: id } : current;

export const layOutView = (current: ProjectViews, layout: TaskLayout): ProjectViews => ({
  ...current,
  views: current.views.map((item) => (item.id === current.activeId ? { ...item, layout } : item)),
});

/** Adds a view and opens it. */
export function addView(current: ProjectViews, layout: TaskLayout = "list"): ProjectViews {
  const made = { id: nextViewId(current.views), name: nextViewName(current.views), layout };
  return { views: [...current.views, made], activeId: made.id };
}

export function renameView(current: ProjectViews, id: string, name: string): ProjectViews {
  const trimmed = name.trim();
  if (!trimmed) return current;
  return {
    ...current,
    views: current.views.map((item) => (item.id === id ? { ...item, name: trimmed } : item)),
  };
}

/** Puts a copy of a view after it and opens the copy. */
export function duplicateView(current: ProjectViews, id: string): ProjectViews {
  const source = current.views.find((item) => item.id === id);
  if (!source) return current;
  const copy = { ...source, id: nextViewId(current.views), name: `${source.name} copy` };
  const views = [...current.views];
  views.splice(views.indexOf(source) + 1, 0, copy);
  return { views, activeId: copy.id };
}

/** Takes a view away, never the last one. The one beside it opens when it was open. */
export function removeView(current: ProjectViews, id: string): ProjectViews {
  const at = current.views.findIndex((item) => item.id === id);
  if (at < 0 || current.views.length <= 1) return current;
  const views = current.views.filter((item) => item.id !== id);
  return {
    views,
    activeId:
      current.activeId === id ? views[Math.min(at, views.length - 1)]!.id : current.activeId,
  };
}
