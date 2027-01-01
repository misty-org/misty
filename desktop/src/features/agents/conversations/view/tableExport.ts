import { invoke } from "@api/native/invoke";

/** The parts of a table's node that its words are read from. */
export interface TableNode {
  tagName?: string;
  value?: string;
  properties?: Record<string, unknown>;
  children?: unknown[];
}

const kids = (node: TableNode) => (node.children ?? []) as TableNode[];

function words(node: TableNode): string {
  if (typeof node.value === "string") return node.value;
  if (node.tagName === "br") return "\n";
  const emoji = node.properties?.dataEmoji;
  return typeof emoji === "string" ? emoji : kids(node).map(words).join("");
}

/** What every cell of a table in a reply says, row by row. */
export function tableRows(node: TableNode): string[][] {
  if (node.tagName === "tr")
    return [
      kids(node)
        .filter(({ tagName }) => tagName === "th" || tagName === "td")
        .map((cell) => words(cell).trim()),
    ];
  return kids(node).flatMap(tableRows);
}

const plainNumber = /^-?(?:0|[1-9]\d{0,2}(?:,\d{3})+|[1-9]\d*)(?:\.\d+)?%?$/;

/**
 * What to type into a cell to get the same words. A leading apostrophe keeps them as text: a reply
 * must never put a formula in the person's file, and "007" or "1-2" isn't a number or a date.
 */
export const cellInput = (text: string) =>
  !plainNumber.test(text) && /^[^\p{L}]/u.test(text) ? `'${text}` : text;

/** The table as an Excel file. */
async function tableWorkbook(rows: readonly string[][]): Promise<Blob> {
  const { sessionId } = await invoke<{ sessionId: string }>("sheets_open", {
    bytes: null,
    filename: null,
    author: null,
  });
  try {
    const edits = rows.flatMap((cells, row) =>
      cells.flatMap((text, col) => (text ? [{ row, col, input: cellInput(text) }] : [])),
    );
    await invoke("sheets_action", { sessionId, action: "setCells", payload: { edits } });
    const bytes = await invoke<ArrayBuffer | number[]>("sheets_export", {
      sessionId,
      format: "xlsx",
    });
    return new Blob([new Uint8Array(bytes)], {
      type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    });
  } finally {
    void invoke("sheets_close", { sessionId }).catch(() => undefined);
  }
}

export async function saveTable(rows: readonly string[][]) {
  const url = URL.createObjectURL(await tableWorkbook(rows));
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = "table.xlsx";
  anchor.rel = "noopener";
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}
