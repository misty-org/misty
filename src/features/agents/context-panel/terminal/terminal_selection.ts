// Adapted from T3 Code ThreadTerminalDrawer.tsx and lib/terminalContext.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc.
import { createContext } from "react";
import type { Terminal } from "@xterm/xterm";

export const TerminalDraftAccess = createContext<{
  scope: string;
  preview(getTerminal: () => Terminal | null, selection: string): void;
} | null>(null);

export interface TerminalSelection {
  owner: Terminal;
  getTerminal: () => Terminal | null;
  raw: string;
  text: string;
  label: string;
  filename: string;
}

export function readTerminalSelection(
  getTerminal: () => Terminal | null,
  raw: string,
): TerminalSelection | null {
  // Scrollback can move while the menu is open. Re-read the row coordinates
  // only if the original bytes are still selected in the same terminal.
  const owner = getTerminal();
  if (!owner || !raw.trim() || owner.getSelection() !== raw) return null;
  const range = owner.getSelectionPosition();
  if (!range) return null;
  const rows = raw.replace(/\r\n?/g, "\n").split("\n");
  const first = rows.findIndex((line) => line.length > 0);
  const last = rows.findLastIndex((line) => line.length > 0);
  // xterm joins soft wraps in getSelection(). Work in buffer coordinates
  // from both ends. A selection ending at column zero excludes that row,
  // even when a soft wrap removed the trailing newline.
  const start = range.start.y + 1 + first;
  const trailing = Math.max(rows.length - last - 1, range.end.x === 0 ? 1 : 0);
  const end = Math.max(start, range.end.y + 1 - trailing);
  const lines = start === end ? "line " + start : "lines " + start + "-" + end;
  return {
    owner,
    getTerminal,
    raw,
    text: rows.slice(first, last + 1).join("\n"),
    label: "Terminal " + lines,
    filename: "terminal-" + lines.replace(" ", "-") + ".txt",
  };
}
