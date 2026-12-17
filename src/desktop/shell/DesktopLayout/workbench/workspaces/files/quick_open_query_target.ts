// Adapted from Orca's shared/quick-open/quick-open-query-target.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { isQuickOpenQueryTooLarge } from "./quick_open_path_search";

export type QuickOpenQueryTarget = { pathQuery: string; line?: number; column?: number };

export function parseQuickOpenQueryTarget(query: string): QuickOpenQueryTarget {
  if (isQuickOpenQueryTooLarge(query)) {
    return { pathQuery: query };
  }
  const trimmed = query.trim();
  const match = /^(.*?):([0-9]+)(?::([0-9]+))?$/.exec(trimmed);
  if (!match || !match[1] || /^[A-Za-z]$/.test(match[1]) || match[1].endsWith(":")) {
    return { pathQuery: trimmed };
  }
  const { line, column } = parseLineColumn(match[2], match[3]);
  if (line === null) {
    return { pathQuery: trimmed };
  }
  return { pathQuery: match[1], line, ...(column === null ? {} : { column }) };
}

export type LineHashLocation = { line: number | null; column: number | null };

function parsePosition(digits: string | undefined): number | null {
  const position = Number(digits);
  return Number.isSafeInteger(position) && position > 0 ? position : null;
}

/** Editors take 1-based positions, so a 0 (or overflowing) line or column reads as absent. */
export function parseLineColumn(
  lineDigits: string | undefined,
  columnDigits: string | undefined,
): LineHashLocation {
  const line = parsePosition(lineDigits);
  return { line, column: line === null ? null : parsePosition(columnDigits) };
}
