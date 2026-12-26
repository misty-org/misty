import { taskIsOpen, type TeamSetup, type SpaceTask, type TaskChange } from "./task_types";

/** A list of open tasks once one of them was saved. An older save never replaces a newer one. */
export function placeTask(list: SpaceTask[], task: SpaceTask): SpaceTask[] {
  const known = list.find((item) => item.id === task.id);
  if (known && known.revision > task.revision) return list;
  const rest = list.filter((item) => item.id !== task.id);
  return taskIsOpen(task) && !task.archived_at ? [...rest, task] : rest;
}

/** What a Space's own list is kept under. A team's, a project's and a cycle's is kept under its ID. */
export const spacePage = (spaceId: string) => `space:${spaceId}`;

/** The lists a task is in. */
const pagesOf = (task: SpaceTask) => [
  spacePage(task.space_id),
  task.team_id,
  task.project_id,
  task.cycle_id,
];

export type ClosedPages = Record<string, { tasks: SpaceTask[]; next?: string }>;

export function placeClosed(pages: ClosedPages, task: SpaceTask): ClosedPages {
  let next = pages;
  for (const [key, page] of Object.entries(pages)) {
    const rest = page.tasks.filter((item) => item.id !== task.id);
    const keep = !taskIsOpen(task) && !task.archived_at && pagesOf(task).includes(key);
    if (!keep && rest.length === page.tasks.length) continue;
    next = { ...next, [key]: { ...page, tasks: keep ? [task, ...rest] : rest } };
  }
  return next;
}

export function placeArchived(pages: Record<string, SpaceTask[]>, task: SpaceTask) {
  let next = pages;
  for (const [key, page] of Object.entries(pages)) {
    const rest = page.filter((item) => item.id !== task.id);
    const keep = Boolean(task.archived_at) && pagesOf(task).includes(key);
    if (!keep && rest.length === page.length) continue;
    next = { ...next, [key]: keep ? [task, ...rest] : rest };
  }
  return next;
}

/** What a change looks like before the server has answered. */
export function shownChange(
  change: TaskChange,
  /** What a move needs to show at once: the team's columns, and the task it goes after. */
  known: { setup?: TeamSetup; after?: Pick<SpaceTask, "rank"> } = {},
): Partial<SpaceTask> {
  const shown: Partial<SpaceTask> = {};
  const column = known.setup?.columns.find((item) => item.id === change.column_id);
  if (column) {
    shown.column_id = column.id;
    shown.status = column.kind;
  } else if (change.status) {
    shown.status = change.status;
    shown.column_id = undefined;
  }
  if (change.priority) shown.priority = change.priority;
  if (change.title) shown.title = change.title;
  if (change.description !== undefined) shown.description = change.description;
  if (change.label_ids) shown.label_ids = change.label_ids;
  if (change.due_on !== undefined) shown.due_on = change.due_on || undefined;
  if (change.start_on !== undefined) shown.start_on = change.start_on || undefined;
  if (change.assignee_user_id !== undefined)
    shown.assignee_user_id = change.assignee_user_id || undefined;
  if (change.project_id !== undefined) {
    shown.project_id = change.project_id || undefined;
    shown.milestone_id = undefined;
  }
  if (change.milestone_id !== undefined) shown.milestone_id = change.milestone_id || undefined;
  if (change.cycle_id !== undefined) shown.cycle_id = change.cycle_id || undefined;
  if (change.estimate !== undefined) shown.estimate = change.estimate ?? undefined;
  if (change.recurrence !== undefined) shown.recurrence = change.recurrence ?? undefined;
  if (change.archived !== undefined)
    shown.archived_at = change.archived ? new Date().toISOString() : undefined;
  // Ranks are letters and digits, so this lands between the one above and whatever follows it.
  if (change.after === "") shown.rank = "";
  else if (known.after) shown.rank = `${known.after.rank}!`;
  return shown;
}
