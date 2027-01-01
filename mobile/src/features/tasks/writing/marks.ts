import { imageTitle, readImageTitle } from "@misty/core/tasks/taskWriting";
import type { Written } from "@/features/library/edit/markdown";

/** Puts something on lines of its own, with the caret after it or where `at` says it goes. */
export function putBlock({ text, start, end }: Written, block: string, at = block.length): Written {
  const before = text.slice(0, start).replace(/[ \t]+$/, "");
  const after = text.slice(end).replace(/^[ \t]+/, "");
  const lead = !before || before.endsWith("\n\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
  const tail = !after ? "\n" : after.startsWith("\n\n") ? "" : after.startsWith("\n") ? "\n" : "\n\n";
  const caret = before.length + lead.length + at;
  return { text: before + lead + block + tail + after, start: caret, end: caret };
}

/** Types words in place of what is selected. */
export function putWords({ text, start, end }: Written, words: string): Written {
  const caret = start + words.length;
  return { text: text.slice(0, start) + words + text.slice(end), start: caret, end: caret };
}

/** Fences what is selected as code, or an empty place to type it. */
export const codeBlock = (written: Written) => putBlock(written, `\`\`\`\n${written.text.slice(written.start, written.end)}\n\`\`\``, 4 + written.end - written.start);

export const newTable = (written: Written) => putBlock(written, "|  |  |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |", 2);

type Lines = { lines: string[]; /** Which one the caret is in, and how far. */ at: number; column: number };

function linesOf({ text, start }: Written): Lines {
  const before = text.slice(0, start).split("\n");
  return { lines: text.split("\n"), at: before.length - 1, column: before.at(-1)!.length };
}

/** The text again, with the caret so far into one of its lines. */
function written(lines: string[], at: number, column: number): Written {
  const line = Math.max(0, Math.min(at, lines.length - 1));
  const caret = lines.slice(0, line).reduce((sum, each) => sum + each.length + 1, 0) + Math.min(column, lines[line]?.length ?? 0);
  return { text: lines.join("\n"), start: caret, end: caret };
}

/** The code block the caret is in: the line it opens on and its language. */
export function codeAt(now: Written): { line: number; language: string } | undefined {
  const { lines, at } = linesOf(now);
  let open: { line: number; language: string } | undefined;
  for (let line = 0; line <= at; line++) {
    const fence = /^\s*```\s*(\S*)/.exec(lines[line]!);
    if (!fence) continue;
    if (!open) open = { line, language: fence[1]! };
    else if (line < at) open = undefined;
  }
  return open;
}

export function setLanguage(now: Written, line: number, language: string): Written {
  const { lines, at, column } = linesOf(now);
  const next = lines.map((each, index) => (index === line ? each.replace(/```.*/, `\`\`\`${language}`) : each));
  return written(next, at, at === line ? next[line]!.length : column);
}

const picture = /!\[((?:\\.|[^\]\\])*)\]\(([^)\s]+)(?:\s+"((?:\\.|[^"\\])*)")?\)/g;
export type Picture = { start: number; end: number; alt: string; url: string; width: number | null; caption: string };

/** The picture the caret is in. */
export function pictureAt({ text, start }: Written): Picture | undefined {
  for (const found of text.matchAll(picture)) {
    const end = found.index + found[0].length;
    if (start >= found.index && start <= end) return { start: found.index, end, alt: found[1]!, url: found[2]!, ...readImageTitle(found[3]?.replace(/\\(["\\])/g, "$1")) };
  }
  return undefined;
}

export function setPicture({ text }: Written, at: Picture, width: number | null, caption: string): Written {
  const title = imageTitle(width, caption)?.replace(/["\\]/g, "\\$&");
  const next = `![${at.alt}](${at.url}${title ? ` "${title}"` : ""})`;
  return { text: text.slice(0, at.start) + next + text.slice(at.end), start: at.start + next.length, end: at.start + next.length };
}

const linked = /(?<!!)\[((?:\\.|[^\]\\])+)\]\(([^)\s]+)\)/g;

/** The link the caret is in, or the words that would become one. */
export function linkAt({ text, start, end }: Written): { start: number; end: number; words: string; href: string } {
  for (const found of text.matchAll(linked)) {
    const last = found.index + found[0].length;
    if (start >= found.index && end <= last) return { start: found.index, end: last, words: found[1]!, href: found[2]! };
  }
  return { start, end, words: text.slice(start, end), href: "" };
}

/** Makes a link, changes where one goes, or takes it off when there is no address. */
export function setLink(now: Written, href: string): Written {
  const at = linkAt(now);
  const next = href ? `[${at.words || href}](${href})` : at.words;
  return { text: now.text.slice(0, at.start) + next + now.text.slice(at.end), start: at.start + next.length, end: at.start + next.length };
}

const isRow = (line: string | undefined) => line !== undefined && /^\s*\|/.test(line);
const cellsOf = (line: string) => line.trim().replace(/^\|/, "").replace(/(?<!\\)\|$/, "").split(/(?<!\\)\|/).map((cell) => cell.trim());
const rowOf = (cells: string[]) => `| ${cells.join(" | ")} |`;

export type TableChange = "row-above" | "row-below" | "column-before" | "column-after" | "delete-row" | "delete-column" | "delete-table";

/** The table the caret is in. */
function tableAt(now: Written) {
  const { lines, at, column } = linesOf(now);
  if (!isRow(lines[at])) return undefined;
  let first = at;
  let last = at;
  while (isRow(lines[first - 1])) first--;
  while (isRow(lines[last + 1])) last++;
  if (last - first < 1 || !cellsOf(lines[first + 1]!).every((cell) => /^:?-+:?$/.test(cell))) return undefined;
  const cell = Math.max(0, (lines[at]!.slice(0, column).match(/(?<!\\)\|/g)?.length ?? 1) - 1);
  return { lines, first, last, row: at - first, cell };
}

/** Whether the caret is in a table, and there in its heading, which has nothing over it and stays. */
export const placeInTable = (now: Written) => {
  const table = tableAt(now);
  return table && (table.row < 2 ? "heading" : "row");
};

export function changeTable(now: Written, change: TableChange): Written {
  const table = tableAt(now);
  if (!table) return now;
  const { lines, first, last } = table;
  const rows = lines.slice(first, last + 1).map(cellsOf);
  const count = rows[0]!.length;
  const cell = Math.min(table.cell, count - 1);
  // The second row only holds how columns are aligned, and nothing goes over the heading.
  let row = table.row === 1 ? 0 : table.row;
  let next = rows;
  if (change === "delete-table") return written([...lines.slice(0, first), ...lines.slice(last + 1)], first, 0);
  if (change === "row-above" || change === "row-below") {
    row = Math.max(2, change === "row-above" ? row : row + 1);
    next = [...rows.slice(0, row), Array.from({ length: count }, () => ""), ...rows.slice(row)];
  } else if (change === "delete-row") {
    if (row < 2) return now;
    next = rows.filter((_, index) => index !== row);
    row = Math.min(row, next.length - 1);
  } else if (change === "delete-column") {
    if (count < 2) return written([...lines.slice(0, first), ...lines.slice(last + 1)], first, 0);
    next = rows.map((cells) => cells.filter((_, index) => index !== cell));
  } else {
    const at = change === "column-before" ? cell : cell + 1;
    next = rows.map((cells, index) => [...cells.slice(0, at), index === 1 ? "---" : "", ...cells.slice(at)]);
  }
  return written([...lines.slice(0, first), ...next.map(rowOf), ...lines.slice(last + 1)], first + row, 2);
}
