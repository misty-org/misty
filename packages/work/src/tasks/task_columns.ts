import type { TaskStatus } from "@misty/ui/tasks";
import {
  defaultColumns,
  taskColumn,
  type ProjectSetup,
  type TaskChange,
  type TaskPlace,
} from "./task_types";

export interface StatusChoice {
  value: string;
  label: string;
  kind: TaskStatus;
}

export function statusChoices(setup: ProjectSetup | undefined): StatusChoice[] {
  const columns = setup?.columns ?? defaultColumns;
  return [
    { value: "backlog", label: "Backlog", kind: "backlog" },
    ...columns.map((column) => ({
      value: column.id || `kind:${column.kind}`,
      label: column.name,
      kind: column.kind,
    })),
    { value: "canceled", label: "Canceled", kind: "canceled" },
  ];
}

export function statusChoiceValue(task: TaskPlace, setup: ProjectSetup | undefined) {
  if (task.status === "backlog" || task.status === "canceled") return task.status;
  const column = taskColumn(task, setup);
  return column?.id || `kind:${task.status}`;
}

export function statusChoiceName(task: TaskPlace, setup: ProjectSetup | undefined) {
  const value = statusChoiceValue(task, setup);
  return statusChoices(setup).find((choice) => choice.value === value)?.label ?? task.status;
}

export function statusChoiceChange(value: string): TaskChange {
  if (value === "backlog" || value === "canceled") return { status: value };
  if (value.startsWith("kind:")) return { status: value.slice(5) as TaskStatus };
  return { column_id: value };
}
