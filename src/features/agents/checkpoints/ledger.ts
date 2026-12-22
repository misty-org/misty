type LedgerState = "pending" | "done" | "failed" | "blocked" | "skipped";

export interface LedgerRow {
  id: string;
  requirement: string;
  state: LedgerState;
  evidence?: { kind: "tab" | "note" | "file" | "receipt"; ref: string; summary?: string };
  reason?: string;
  needs?: "none" | "input" | "takeover";
  hint?: string;
}

const marker = "<!--misty-ledger:";
const states = new Set<string>(["pending", "done", "failed", "blocked", "skipped"]);

export function splitLedger(text: string): { text: string; rows: LedgerRow[] } {
  const start = text.lastIndexOf(marker);
  if (start < 0) return { text, rows: [] };
  const end = text.indexOf("-->", start);
  if (end < 0) return { text, rows: [] };
  const rest = text.slice(0, start) + text.slice(end + 3);
  try {
    const parsed: unknown = JSON.parse(text.slice(start + marker.length, end));
    if (!Array.isArray(parsed)) return { text: rest.trim(), rows: [] };
    const rows = parsed.filter(
      (row): row is LedgerRow =>
        !!row &&
        typeof row === "object" &&
        typeof (row as LedgerRow).id === "string" &&
        typeof (row as LedgerRow).requirement === "string" &&
        states.has((row as LedgerRow).state),
    );
    return { text: rest.trim(), rows };
  } catch {
    return { text: rest.trim(), rows: [] };
  }
}

export const isOpen = (row: LedgerRow) => row.state !== "done" && row.state !== "skipped";
