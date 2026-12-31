import { taskStatusName, type TaskStatus } from "@misty-ui/shared/tasks";
import {
  defaultColumns,
  taskColumn,
  type SpaceTask,
  type TeamSetup,
  type TaskChange,
  type TaskPlace,
} from "./taskTypes";

export interface StatusChoice {
  value: string;
  label: string;
  kind: TaskStatus;
}

export function statusChoices(setup: TeamSetup | undefined): StatusChoice[] {
  const columns = setup?.columns ?? defaultColumns;
  return [
    ...(setup?.triage ? [{ value: "triage", label: "Triage", kind: "triage" as const }] : []),
    { value: "backlog", label: "Backlog", kind: "backlog" },
    ...columns.map((column) => ({
      value: column.id || `kind:${column.kind}`,
      label: column.name,
      kind: column.kind,
    })),
    { value: "canceled", label: "Canceled", kind: "canceled" },
  ];
}

/** Whether a change takes a task out of triage without the priority its team asks for first. */
export function needsPriority(
  task: TaskPlace & Pick<SpaceTask, "priority">,
  change: TaskChange,
  setup: TeamSetup | undefined,
): boolean {
  if (!setup?.triage || !setup.triage_priority || task.status !== "triage") return false;
  if ((change.priority ?? task.priority) !== "none") return false;
  const to =
    change.status ??
    setup.columns.find((column) => column.id && column.id === change.column_id)?.kind;
  return Boolean(to) && to !== "triage" && to !== "done" && to !== "canceled";
}

/** The statuses that aren't a column of a team. */
const apart: readonly string[] = ["triage", "backlog", "canceled"];
const isApart = (status: string): status is "triage" | "backlog" | "canceled" =>
  apart.includes(status);

export function statusChoiceValue(task: TaskPlace, setup: TeamSetup | undefined) {
  if (isApart(task.status)) return task.status;
  const column = taskColumn(task, setup);
  return column?.id || `kind:${task.status}`;
}

export function statusChoiceName(task: TaskPlace, setup: TeamSetup | undefined) {
  const value = statusChoiceValue(task, setup);
  return (
    statusChoices(setup).find((choice) => choice.value === value)?.label ??
    taskStatusName(task.status)
  );
}

export function statusChoiceChange(value: string): TaskChange {
  if (isApart(value)) return { status: value };
  if (value.startsWith("kind:")) return { status: value.slice(5) as TaskStatus };
  return { column_id: value };
}
