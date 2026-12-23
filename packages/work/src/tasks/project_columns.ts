import type { ColumnKind } from "./task_types";

export type ColumnDraft = { id: string; name: string; kind: ColumnKind };

export const columnKinds: readonly ColumnKind[] = ["todo", "in_progress", "in_review", "done"];
export const columnNameLimit = 40;
export const fewestColumns = 2;

export const addedColumn = (columns: readonly ColumnDraft[]): ColumnDraft[] => [
  ...columns,
  { id: "", name: "New column", kind: "todo" },
];

export const changedColumn = (
  columns: readonly ColumnDraft[],
  at: number,
  change: Partial<ColumnDraft>,
): ColumnDraft[] =>
  columns.map((column, index) => (index === at ? { ...column, ...change } : column));

/** The columns with one of them `by` places further along, or as they were when there is no such place. */
export function movedColumn(
  columns: readonly ColumnDraft[],
  at: number,
  by: -1 | 1,
): ColumnDraft[] {
  const next = [...columns];
  const [moved] = next.splice(at, 1);
  if (!moved || at + by < 0 || at + by >= columns.length) return [...columns];
  next.splice(at + by, 0, moved);
  return next;
}
