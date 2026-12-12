import { useState } from "react";
import type { SpaceTask, TaskChange } from "./task_types";

export function applyTaskChange(task: SpaceTask, change: TaskChange): SpaceTask {
  const next: SpaceTask = { ...task };
  if (change.title !== undefined) next.title = change.title;
  if (change.description !== undefined) next.description = change.description;
  if (change.status !== undefined) next.status = change.status;
  if (change.priority !== undefined) next.priority = change.priority;
  if (change.assignee_user_id !== undefined)
    next.assignee_user_id = change.assignee_user_id || undefined;
  if (change.assignee_agent_id !== undefined)
    next.assignee_agent_id = change.assignee_agent_id || undefined;
  if (change.column_id !== undefined) next.column_id = change.column_id || undefined;
  if (change.recurrence !== undefined) next.recurrence = change.recurrence ?? undefined;
  if (change.fields) next.fields = { ...task.fields, ...change.fields };
  if (change.start_on !== undefined) next.start_on = change.start_on || undefined;
  if (change.due_on !== undefined) next.due_on = change.due_on || undefined;
  if (change.label_ids) next.label_ids = change.label_ids;
  return next;
}

const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

function unchanged(task: SpaceTask, change: TaskChange): TaskChange {
  const kept: TaskChange = { ...change };
  const applied = applyTaskChange(task, change);
  for (const key of [
    "title",
    "description",
    "status",
    "priority",
    "assignee_user_id",
    "assignee_agent_id",
    "column_id",
    "recurrence",
    "start_on",
    "due_on",
    "label_ids",
  ] as const) {
    if (kept[key] !== undefined && same(applied[key], task[key])) delete kept[key];
  }
  if (kept.fields) {
    const fields = { ...kept.fields };
    for (const id of Object.keys(fields))
      if ((task.fields[id] ?? "") === fields[id]) delete fields[id];
    if (Object.keys(fields).length) kept.fields = fields;
    else delete kept.fields;
  }
  return kept;
}

export function useTaskDraft(
  task: SpaceTask,
  save: (task: SpaceTask, change: TaskChange) => Promise<unknown>,
) {
  const [staged, setStaged] = useState<TaskChange>({});
  const [attention, setAttention] = useState(0);
  const dirty = Object.keys(staged).length > 0;
  const stage = (change: TaskChange) => {
    setStaged((previous) =>
      unchanged(task, {
        ...previous,
        ...change,
        ...(change.fields ? { fields: { ...previous.fields, ...change.fields } } : {}),
      }),
    );
    return Promise.resolve(applyTaskChange(task, change));
  };
  return {
    shown: dirty ? applyTaskChange(task, staged) : task,
    dirty,
    attention,
    stage,
    save: () => save(task, staged).then(() => setStaged({})),
    discard: () => setStaged({}),
    leave:
      <Args extends unknown[]>(go: (...args: Args) => void) =>
      (...args: Args) => {
        if (dirty) setAttention(Date.now());
        else go(...args);
      },
  };
}
