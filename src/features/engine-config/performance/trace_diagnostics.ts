// Adapted from T3 Code's server/diagnostics/TraceDiagnostics.ts at
// 3230a8a3 (MIT © 2026 T3 Tools Inc.). Misty's spans describe local API calls.
import type { RequestTrace } from "@/api/client/request_traces";

export const slowSpanThresholdMs = 1_000;
const topLimit = 10;
const recentLimit = 20;

export function failure(trace: RequestTrace) {
  if (typeof trace.outcome !== "number") return trace.outcome !== "Canceled";
  return trace.outcome < 200 || trace.outcome >= 400;
}
export const describeOutcome = (trace: RequestTrace) =>
  typeof trace.outcome === "number" ? "HTTP " + trace.outcome : trace.outcome;

type Summary = {
  name: string;
  count: number;
  failureCount: number;
  totalDurationMs: number;
  maxDurationMs: number;
  latest: RequestTrace;
};

export function traceDiagnostics(rows: readonly RequestTrace[]) {
  const spansByName = new Map<string, Summary>();
  const failuresByKey = new Map<string, { count: number; latest: RequestTrace }>();
  let slowSpanCount = 0;
  let failureCount = 0;
  let interruptionCount = 0;
  let parseErrorCount = 0;
  for (const row of rows) {
    const { name, durationMs, outcome } = row;
    const failed = failure(row);
    if (outcome === "Canceled") interruptionCount++;
    else if (durationMs >= slowSpanThresholdMs) slowSpanCount++;
    if (outcome === "Invalid response") parseErrorCount++;
    const summary = spansByName.get(name) ?? {
      name,
      count: 0,
      failureCount: 0,
      totalDurationMs: 0,
      maxDurationMs: 0,
      latest: row,
    };
    summary.count++;
    summary.totalDurationMs += durationMs;
    summary.maxDurationMs = Math.max(summary.maxDurationMs, durationMs);
    if (row.endedAt > summary.latest.endedAt) summary.latest = row;
    if (failed) {
      failureCount++;
      summary.failureCount++;
      const key = name + "\0" + describeOutcome(row);
      const entry = failuresByKey.get(key) ?? { count: 0, latest: row };
      entry.count++;
      if (row.endedAt > entry.latest.endedAt) entry.latest = row;
      failuresByKey.set(key, entry);
    }
    spansByName.set(name, summary);
  }
  return {
    failureCount,
    interruptionCount,
    parseErrorCount,
    slowSpanCount,
    latestFailures: rows
      .filter(failure)
      .sort((a, b) => b.endedAt - a.endedAt)
      .slice(0, recentLimit),
    commonFailures: Array.from(failuresByKey.values())
      .sort((a, b) => b.count - a.count || b.latest.endedAt - a.latest.endedAt)
      .slice(0, topLimit),
    slowestSpans: rows
      .filter((row) => row.outcome !== "Canceled")
      .sort((a, b) => b.durationMs - a.durationMs)
      .slice(0, topLimit),
    topSpansByCount: Array.from(spansByName.values())
      .sort((a, b) => b.count - a.count || b.maxDurationMs - a.maxDurationMs)
      .slice(0, topLimit),
  };
}
