import { taskIsOpen, type SpaceTask, type TaskChange } from "./task_types";

/** A list of open tasks once one of them was saved. An older save never replaces a newer one. */
export function placeTask(list: SpaceTask[], task: SpaceTask): SpaceTask[] {
  const known = list.find((item) => item.id === task.id);
  if (known && known.revision > task.revision) return list;
  const rest = list.filter((item) => item.id !== task.id);
  return taskIsOpen(task) && !task.archived_at ? [...rest, task] : rest;
}

export type ClosedPages = Record<string, { tasks: SpaceTask[]; next?: string }>;

export function placeClosed(pages: ClosedPages, task: SpaceTask): ClosedPages {
  let next = pages;
  for (const key of [task.project_id, ""]) {
    const page = next[key];
    if (!page) continue;
    const rest = page.tasks.filter((item) => item.id !== task.id);
    const keep = !taskIsOpen(task) && !task.archived_at;
    next = { ...next, [key]: { ...page, tasks: keep ? [task, ...rest] : rest } };
  }
  return next;
}

export function placeArchived(pages: Record<string, SpaceTask[]>, task: SpaceTask) {
  let next = pages;
  for (const key of [task.project_id, ""]) {
    const page = next[key];
    if (!page) continue;
    const rest = page.filter((item) => item.id !== task.id);
    next = { ...next, [key]: task.archived_at ? [task, ...rest] : rest };
  }
  return next;
}

/** What a change looks like before the server has answered. */
export function shownChange(change: TaskChange): Partial<SpaceTask> {
  const shown: Partial<SpaceTask> = {};
  if (change.status) shown.status = change.status;
  if (change.priority) shown.priority = change.priority;
  if (change.title) shown.title = change.title;
  if (change.label_ids) shown.label_ids = change.label_ids;
  if (change.due_on !== undefined) shown.due_on = change.due_on || undefined;
  if (change.start_on !== undefined) shown.start_on = change.start_on || undefined;
  if (change.assignee_user_id !== undefined) shown.assignee_user_id = change.assignee_user_id;
  return shown;
}
