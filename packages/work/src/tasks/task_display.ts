import { dayString, type WeekStart } from "@misty/ui/tasks";
import { labelChoiceIds } from "./task_labels";
import {
  taskIsOpen,
  type SpaceTask,
  type TaskChange,
  type TaskLabel,
  type TaskPriority,
  type TaskStatus,
} from "./task_types";
import {
  manualSort,
  personKey,
  type SubjectFilter,
  type TaskFilter,
  type TaskSort,
  type TaskSortField,
} from "./task_view";

export type TaskLayout = "list" | "board" | "timeline";
export type TaskShown =
  | "key"
  | "assignee"
  | "due"
  | "labels"
  | "priority"
  | "checklist"
  | "team"
  | "project"
  | "milestone"
  | "cycle"
  | "estimate";
/** The days a row or a card can show. */
export type TaskAdded = "created" | "updated";

export type TaskGrouping =
  | "status"
  | "priority"
  | "assignee"
  | "label"
  | "team"
  | "project"
  | "milestone"
  | "cycle"
  | "due"
  | "none";

export interface TaskDisplay {
  layout: TaskLayout;
  groupBy: TaskGrouping;
  sort: TaskSort;
  hidden: TaskShown[];
  added: TaskAdded[];
  hiddenFields: string[];
  /** Draws a group or a column that holds nothing. */
  showEmpty: boolean;
  /** Lists finished tasks among the open ones, for a list that isn't grouped by status. */
  showFinished: boolean;
  includeSubtasks: boolean;
  weekStart: WeekStart;
  wrapTitles: boolean;
  showAllPerDay: boolean;
  folded: string[];
  expanded: string[];
}

export const defaultDisplay: TaskDisplay = {
  layout: "list",
  groupBy: "status",
  sort: manualSort,
  hidden: [],
  added: ["created"],
  hiddenFields: [],
  showEmpty: false,
  showFinished: false,
  includeSubtasks: true,
  weekStart: 1,
  wrapTitles: false,
  showAllPerDay: false,
  folded: ["closed", "canceled", "archived"],
  expanded: [],
};

/** What Reset puts back. What is folded and how it is laid out stay. */
export const displayReset: Partial<TaskDisplay> = {
  groupBy: "status",
  sort: manualSort,
  hidden: [],
  added: ["created"],
  hiddenFields: [],
  showEmpty: false,
  showFinished: false,
};

/** Whether a view looks different from how it started, apart from what is folded. */
export const displayChanged = (display: TaskDisplay, start: Partial<TaskDisplay> = {}) => {
  const before = { ...displayReset, ...start };
  return (Object.keys(displayReset) as (keyof TaskDisplay)[]).some(
    (key) => JSON.stringify(display[key]) !== JSON.stringify(before[key]),
  );
};

export const isScheduled = (layout: TaskLayout) => layout === "timeline";

export const layoutNames: Record<TaskLayout, string> = {
  list: "List",
  board: "Board",
  timeline: "Timeline",
};

export const groupingNames: Record<TaskGrouping, string> = {
  status: "Status",
  priority: "Priority",
  assignee: "Assignee",
  label: "Label",
  team: "Team",
  project: "Project",
  milestone: "Milestone",
  cycle: "Cycle",
  due: "Due date",
  none: "Nothing",
};

export const sortFields: { value: TaskSortField; label: string }[] = [
  { value: "manual", label: "Manual" },
  { value: "status", label: "Status" },
  { value: "priority", label: "Priority" },
  { value: "assignee", label: "Assignee" },
  { value: "due", label: "Due date" },
  { value: "estimate", label: "Estimate" },
  { value: "created", label: "Created" },
  { value: "updated", label: "Updated" },
  { value: "title", label: "Title" },
  { value: "number", label: "Task number" },
];

/** What a list is sorted by, inside a sentence. */
export const sortWords: Record<Exclude<TaskSortField, "manual">, string> = {
  status: "status",
  priority: "priority",
  assignee: "assignee",
  created: "date created",
  updated: "last update",
  due: "due date",
  estimate: "estimate",
  title: "title",
  number: "task number",
};

/** What a list is sorted by when that isn't by hand. */
export const sortedBy = (sort: TaskSort) =>
  sort.field === "manual" ? undefined : sortWords[sort.field];

/** The order a field starts in once it is picked. */
export const sortFrom = (field: TaskSortField): TaskSort => ({
  field,
  descending: field === "priority" || field === "created" || field === "updated",
});

/** The facts a row or a card can leave out. */
export const shownFacts: { value: TaskShown; label: string }[] = [
  { value: "key", label: "Key" },
  { value: "assignee", label: "Assignee" },
  { value: "due", label: "Due date" },
  { value: "project", label: "Project" },
  { value: "milestone", label: "Milestone" },
  { value: "cycle", label: "Cycle" },
  { value: "estimate", label: "Estimate" },
  { value: "labels", label: "Labels" },
  { value: "checklist", label: "Checklist" },
];

export const addedFacts: { value: TaskAdded; label: string }[] = [
  { value: "created", label: "Created" },
  { value: "updated", label: "Updated" },
];

export const weekStarts: { value: WeekStart; label: string }[] = [
  { value: 0, label: "Sunday" },
  { value: 1, label: "Monday" },
  { value: 6, label: "Saturday" },
];

export interface TeamView {
  id: string;
  name: string;
  layout: TaskLayout;
}

export interface TeamViews {
  views: TeamView[];
  activeId: string;
}

export type BuiltInViewId = "mine" | "created" | "active" | "backlog" | "all";

/** The views every list of tasks starts with. They can be laid out, but not renamed or deleted. */
export const builtInViews: readonly (TeamView & { id: BuiltInViewId })[] = [
  { id: "mine", name: "My tasks", layout: "list" },
  { id: "created", name: "Created by me", layout: "list" },
  { id: "active", name: "Active", layout: "list" },
  { id: "backlog", name: "Backlog", layout: "list" },
  { id: "all", name: "All tasks", layout: "list" },
];

export const isBuiltInView = (id: string): id is BuiltInViewId =>
  builtInViews.some((item) => item.id === id);

/** The views about their owner rather than one team's work. A sidebar lists them on their own. */
export const isOwnView = (id: string) => id === "mine" || id === "created";

export const defaultViews: TeamViews = { views: [...builtInViews], activeId: "active" };

/** Whether a view holds a task, before its own filter narrows it. */
export function viewHolds(viewId: string, task: SpaceTask, me: string): boolean {
  if (viewId === "mine") return task.assignee_user_id === me;
  if (viewId === "created") return task.created_by_user_id === me;
  if (viewId === "active")
    return taskIsOpen(task) && task.status !== "backlog" && task.status !== "triage";
  if (viewId === "backlog") return task.status === "backlog";
  return true;
}

/** Whether a view lists finished work under what is left. */
export const viewListsFinished = (viewId: string) =>
  viewId !== "active" && viewId !== "backlog" && viewId !== "triage";

/** What a task made in a view starts with, so that it shows up there. */
export const viewSeed = (viewId: string, me: string): TaskChange => ({
  ...(viewId === "mine" && me ? { assignee_user_id: me } : {}),
  ...(viewId === "backlog" ? { status: "backlog" as const } : {}),
});

/** The team a filter keeps to, when it names just one. */
export function filterTeam({ subjects }: TaskFilter) {
  const picked = subjects.find(({ subject }) => subject === "team");
  return picked && !picked.negated && picked.values.length === 1 ? picked.values[0] : undefined;
}

/**
 * What a task made while a filter is on starts with, so that it shows up there. Where the filter
 * takes any of a few values it starts with the first. `spaceId` is the Space it is made in, which
 * has labels and people of its own.
 */
export function filterSeed(
  { subjects }: TaskFilter,
  spaceId: string,
  labels: readonly TaskLabel[],
  isMember: (userId: string) => boolean,
): TaskChange {
  const seed: TaskChange = {};
  for (const { subject, values, negated, all } of subjects) {
    const first = values[0];
    if (negated || !first) continue;
    if (subject === "priority") seed.priority = first as TaskPriority;
    else if (subject === "status") {
      const open = (values as TaskStatus[]).find((status) => taskIsOpen({ status }));
      if (open) seed.status = open;
    } else if (subject === "assignee") {
      const person = values
        .map((value) => value.replace(/^user:/, ""))
        .find((userId) => userId !== "none" && isMember(userId));
      if (person && !values.includes("none")) seed.assignee_user_id = person;
    } else if (subject === "project" || subject === "cycle" || subject === "milestone") {
      if (first !== "none") seed[`${subject}_id`] = first;
    } else if (subject === "estimate") {
      if (first !== "none") seed.estimate = Number(first);
    } else if (subject === "labels") {
      const here = values.flatMap((value) => {
        const ids = labelChoiceIds(value);
        const label = labels.find((item) => item.space_id === spaceId && ids.includes(item.id));
        return label ? [label.id] : [];
      });
      if (here.length) seed.label_ids = all ? here : here.slice(0, 1);
    } else if (subject === "due" && first === "today") seed.due_on = dayString(new Date());
  }
  return seed;
}

/** What a view holds, as a filter: a view made from it keeps showing the same tasks. */
export function viewFilter(viewId: string, me: string): SubjectFilter[] {
  const only = (subject: "status" | "assignee" | "creator", values: string[]): SubjectFilter[] => [
    { subject, values, negated: false },
  ];
  if (viewId === "mine") return only("assignee", [personKey(me)]);
  if (viewId === "created") return only("creator", [personKey(me)]);
  if (viewId === "active") return only("status", ["todo", "in_progress", "in_review"]);
  if (viewId === "backlog") return only("status", ["backlog"]);
  return [];
}

/** The views a list started with before it had the ones above. One that was changed is kept. */
const formerViews: readonly TeamView[] = [
  { id: "tasks", name: "Tasks", layout: "list" },
  { id: "board", name: "Board", layout: "board" },
  { id: "roadmap", name: "Roadmap", layout: "timeline" },
];

const isFormer = (view: TeamView) =>
  formerViews.some(
    (item) => item.id === view.id && item.name === view.name && item.layout === view.layout,
  );

/** Kept views as they were read, or nothing when they can't be used. */
export function readTeamViews(stored: unknown): TeamViews | undefined {
  if (!stored || typeof stored !== "object" || Array.isArray(stored)) return undefined;
  const raw = stored as { views?: unknown; activeId?: unknown };
  if (!Array.isArray(raw.views)) return undefined;
  const read = raw.views
    .filter(
      (item): item is { id: string; name: string; layout: string } =>
        Boolean(item) &&
        typeof item === "object" &&
        typeof (item as TeamView).id === "string" &&
        typeof (item as TeamView).name === "string" &&
        typeof (item as { layout?: unknown }).layout === "string",
    )
    // The calendar is a page of its own now. A view that was laid out as one is a list.
    .filter((item) => item.id !== "calendar")
    .map((item) => (item.layout === "calendar" ? { ...item, layout: "list" as const } : item))
    .filter((item): item is TeamView => Object.hasOwn(layoutNames, item.layout))
    .map((item) => ({ id: item.id, name: item.name, layout: item.layout }));
  const views = [
    ...builtInViews.map((view) => ({
      ...view,
      layout: read.find((item) => item.id === view.id)?.layout ?? view.layout,
    })),
    ...read.filter((view) => !isBuiltInView(view.id) && !isFormer(view)),
  ];
  const activeId = views.some((item) => item.id === raw.activeId)
    ? String(raw.activeId)
    : defaultViews.activeId;
  return { views, activeId };
}

export const activeView = ({ views, activeId }: TeamViews) =>
  views.find((item) => item.id === activeId) ?? views[0]!;

function nextViewId(views: TeamView[]) {
  let index = views.length + 1;
  while (views.some((item) => item.id === `view-${index}`)) index += 1;
  return `view-${index}`;
}

function nextViewName(views: TeamView[]) {
  let index = views.filter((item) => !isBuiltInView(item.id)).length + 1;
  while (views.some((item) => item.name.toLowerCase() === `view ${index}`)) index += 1;
  return `View ${index}`;
}

export const selectView = (current: TeamViews, id: string): TeamViews =>
  current.views.some((item) => item.id === id) ? { ...current, activeId: id } : current;

/** Lays the open view out another way. */
export const layOutView = (current: TeamViews, layout: TaskLayout): TeamViews => ({
  ...current,
  views: current.views.map((item) => (item.id === current.activeId ? { ...item, layout } : item)),
});

/** Adds a view and opens it. */
export function addView(current: TeamViews, layout: TaskLayout = "list", name = ""): TeamViews {
  const made = {
    id: nextViewId(current.views),
    name: name.trim() || nextViewName(current.views),
    layout,
  };
  return { views: [...current.views, made], activeId: made.id };
}

export function renameView(current: TeamViews, id: string, name: string): TeamViews {
  const trimmed = name.trim();
  if (!trimmed || isBuiltInView(id)) return current;
  return {
    ...current,
    views: current.views.map((item) => (item.id === id ? { ...item, name: trimmed } : item)),
  };
}

/** Puts a copy of a view after it and opens the copy. */
export function duplicateView(current: TeamViews, id: string): TeamViews {
  const source = current.views.find((item) => item.id === id);
  if (!source) return current;
  const copy = { ...source, id: nextViewId(current.views), name: `${source.name} copy` };
  const views = [...current.views];
  views.splice(views.indexOf(source) + 1, 0, copy);
  return { views, activeId: copy.id };
}

/** Takes a view away, never one every list has. The one beside it opens when it was open. */
export function removeView(current: TeamViews, id: string): TeamViews {
  const at = current.views.findIndex((item) => item.id === id);
  if (at < 0 || isBuiltInView(id)) return current;
  const views = current.views.filter((item) => item.id !== id);
  const beside = views[Math.min(at, views.length - 1)]!.id;
  return {
    views,
    activeId: current.activeId !== id ? current.activeId : isOwnView(beside) ? "all" : beside,
  };
}
