import { filledFields } from "./task_fields";
import type { TeamSetup, SpaceTask, TaskChange, TaskTemplate } from "./task_types";

/** What a person sets on a task that isn't made yet. */
export type TaskDraft = Pick<
  SpaceTask,
  | "team_id"
  | "status"
  | "column_id"
  | "priority"
  | "assignee_user_id"
  | "label_ids"
  | "start_on"
  | "due_on"
  | "recurrence"
  | "fields"
  | "project_id"
  | "milestone_id"
  | "cycle_id"
  | "estimate"
> & { title: string; description: string };

/** The draft once something was picked. An empty value takes the thing off. */
export function changedDraft(
  draft: TaskDraft,
  change: TaskChange,
  setup: TeamSetup | undefined,
): TaskDraft {
  const { column_id, status, recurrence, fields, ...rest } = change;
  const given = Object.fromEntries(
    Object.entries(rest).map(([key, value]) => [
      key,
      value === "" || value === null ? undefined : value,
    ]),
  );
  const kind = setup?.columns.find((column) => column.id === column_id)?.kind;
  return {
    ...draft,
    ...(change.project_id !== undefined ? { milestone_id: undefined } : {}),
    ...given,
    title: change.title ?? draft.title,
    description: change.description ?? draft.description,
    ...(column_id || status ? { column_id, status: kind ?? status ?? draft.status } : {}),
    ...(recurrence !== undefined ? { recurrence: recurrence ?? undefined } : {}),
    fields: { ...draft.fields, ...fields },
  };
}

/** The draft as a template fills it in, or emptied of one. */
export const templatedDraft = (
  draft: TaskDraft,
  template: TaskTemplate | undefined,
): TaskDraft => ({
  ...draft,
  title: template?.title ?? "",
  description: template?.description ?? "",
  priority: template?.priority ?? "none",
  label_ids: template?.label_ids ?? [],
  fields: template?.fields ?? {},
});

/** What the server is told to make. Only what was set is said. */
export function draftedTask(
  draft: TaskDraft,
  setup: TeamSetup | undefined,
  parentId?: string,
): TaskChange & { team_id: string; title: string } {
  const fields = filledFields(draft.fields, setup?.fields ?? []);
  const { status, column_id, assignee_user_id, label_ids, start_on, due_on, recurrence } = draft;
  const description = draft.description.trim();
  return {
    team_id: draft.team_id,
    title: draft.title.trim(),
    status,
    priority: draft.priority,
    ...(description ? { description } : {}),
    ...(column_id ? { column_id } : {}),
    ...(assignee_user_id ? { assignee_user_id } : {}),
    ...(label_ids.length ? { label_ids } : {}),
    ...(start_on ? { start_on } : {}),
    ...(due_on ? { due_on } : {}),
    ...(recurrence ? { recurrence } : {}),
    ...(draft.project_id ? { project_id: draft.project_id } : {}),
    ...(draft.milestone_id ? { milestone_id: draft.milestone_id } : {}),
    ...(draft.cycle_id ? { cycle_id: draft.cycle_id } : {}),
    ...(draft.estimate !== undefined ? { estimate: draft.estimate } : {}),
    ...(Object.keys(fields).length ? { fields } : {}),
    ...(parentId ? { parent_task_id: parentId } : {}),
  };
}
