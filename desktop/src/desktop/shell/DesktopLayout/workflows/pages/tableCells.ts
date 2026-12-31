import type { TableColumn } from "@/desktop/shell/DesktopLayout/workflows/workflowHost";

export type TableRowData = { id: string } & Record<string, unknown>;

export interface CellAt {
  row: number;
  column: number;
}

/** The cells between two corners. */
export interface CellBox {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export const boxOf = (a: CellAt, b: CellAt): CellBox => ({
  top: Math.min(a.row, b.row),
  bottom: Math.max(a.row, b.row),
  left: Math.min(a.column, b.column),
  right: Math.max(a.column, b.column),
});

export const cellText = (value: unknown): string =>
  value === null || value === undefined
    ? ""
    : typeof value === "object"
      ? JSON.stringify(value)
      : String(value);

/** What was typed, as the kind of value the column holds. */
export function readCell(text: string, type: TableColumn["type"]): unknown {
  if (type === "text") return text;
  if (!text.trim()) return null;
  if (type === "number") {
    const number = Number(text);
    if (Number.isNaN(number)) throw new Error("That column holds numbers.");
    return number;
  }
  if (type === "boolean") return /^(true|yes|1)$/i.test(text.trim());
  try {
    return JSON.parse(text);
  } catch {
    throw new Error("That column holds JSON.");
  }
}

export const emptyCell = (type: TableColumn["type"]): unknown =>
  type === "text" ? "" : type === "boolean" ? false : null;

/** What some cells hold, the way spreadsheets copy it. */
export const copiedCells = (
  rows: readonly TableRowData[],
  columns: readonly TableColumn[],
  box: CellBox,
): string =>
  rows
    .slice(box.top, box.bottom + 1)
    .map((row) =>
      columns
        .slice(box.left, box.right + 1)
        .map(({ name }) => {
          const text = cellText(row[name]);
          return /[\t\n\r"]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
        })
        .join("\t"),
    )
    .join("\n");

/** Cells copied from a table or a spreadsheet. Quotes may hold tabs and line ends. */
export function pastedCells(text: string): string[][] {
  const rows: string[][] = [[]];
  let cell = "";
  let quoted = false;
  const plain = text.replace(/\r\n?/g, "\n").replace(/\n$/, "");
  for (let at = 0; at < plain.length; at += 1) {
    const char = plain[at]!;
    if (quoted) {
      if (char !== '"') cell += char;
      else if (plain[at + 1] === '"') {
        cell += '"';
        at += 1;
      } else quoted = false;
    } else if (char === '"' && !cell) quoted = true;
    else if (char === "\t" || char === "\n") {
      rows.at(-1)!.push(cell);
      cell = "";
      if (char === "\n") rows.push([]);
    } else cell += char;
  }
  rows.at(-1)!.push(cell);
  return rows;
}

export interface TableOrder {
  column: string;
  down: boolean;
}

/** The rows that have a word, in the order of a column. Empty cells come last either way. */
export function arranged(
  rows: readonly TableRowData[],
  columns: readonly TableColumn[],
  search: string,
  order: TableOrder | null,
): readonly TableRowData[] {
  const word = search.trim().toLowerCase();
  const found = word
    ? rows.filter((row) =>
        columns.some(({ name }) => cellText(row[name]).toLowerCase().includes(word)),
      )
    : rows;
  if (!order) return found;
  const turn = order.down ? -1 : 1;
  return found.toSorted((a, b) => {
    const [one, other] = [a[order.column], b[order.column]];
    const [left, right] = [cellText(one), cellText(other)];
    if (!left || !right) return left ? -1 : right ? 1 : 0;
    return (
      turn *
      (typeof one === "number" && typeof other === "number"
        ? one - other
        : left.localeCompare(right, undefined, { numeric: true }))
    );
  });
}
