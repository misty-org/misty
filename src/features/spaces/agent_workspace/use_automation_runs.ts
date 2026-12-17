// Adapted from Orca's automations/runs/use-automation-runs-dashboard.ts and
// automation-runs-dashboard-model.ts. Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useEffect, useState } from "react";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch } from "@/features/app-windows";
import { currentLinkedOwner, linkedOwner } from "./linked_thread";
import { hubAutomation, type AutomationSchedule, type ScheduleAttempt } from "./hub_automation";

const FETCH_CONCURRENCY = 4;
type HistoryRequest = Pick<AutomationSchedule, "space_id" | "id" | "channel_id" | "config_version">;
type History = {
  runsByRowKey: Map<string, ScheduleAttempt[]>;
  nextCursors: Map<string, string>;
  depths: Map<string, number>;
  failures: Set<string>;
  now: number;
};
type DashboardState = History & {
  queryKey: string;
  loadingMore?: boolean;
  loadMore?: () => void;
};

export async function loadAutomationRuns(
  requests: readonly HistoryRequest[],
  signal: AbortSignal,
  previous?: History,
  more = false,
  current = () => true,
): Promise<History> {
  // Copy maps, and only replace the rows being refreshed. Pagination appends
  // one page per schedule with a cursor, never requests exhausted schedules.
  const runsByRowKey = new Map(previous?.runsByRowKey);
  const nextCursors = new Map(previous?.nextCursors);
  const depths = new Map(previous?.depths);
  const failures = new Set(previous?.failures);
  let nextIndex = 0;
  const fetchNext = async (): Promise<void> => {
    while (!signal.aborted && nextIndex < requests.length && current()) {
      const row = requests[nextIndex++]!;
      let before = more ? previous?.nextCursors.get(row.id) : undefined;
      if (more && !before) continue;
      const prior = previous?.runsByRowKey.get(row.id);
      const runs = more && prior ? [...prior] : [];
      const seen = new Set(runs.map((run) => run.id));
      const depth = previous?.depths.get(row.id) ?? 0;
      let pages = more ? depth : 0;
      try {
        do {
          if (signal.aborted || !current()) return;
          const page = await hubAutomation.scheduleRuns(
            row.space_id,
            row.id,
            row.channel_id,
            row.config_version,
            signal,
            before,
          );
          if (signal.aborted || !current()) return;
          for (const run of page.runs) {
            if (seen.has(run.id)) continue;
            const last = runs.at(-1);
            if (last && Date.parse(run.attempted_at) > Date.parse(last.attempted_at))
              throw new Error("Run history changed. Refresh to try again.");
            seen.add(run.id);
            runs.push(run);
          }
          before = page.before;
          // A repeated or foreign cursor must never spin or reveal a stale row.
          if (before && before !== runs.at(-1)?.id) throw new Error("Invalid run cursor.");
          pages++;
        } while (before && !more && pages < depth);
        runsByRowKey.set(row.id, runs);
        depths.set(row.id, pages);
        if (before) nextCursors.set(row.id, before);
        else nextCursors.delete(row.id);
        failures.delete(row.id);
      } catch {
        // A rejected read can mean lost channel access. Discard every page
        // from that schedule, retaining independently authorized schedules.
        if (signal.aborted) return;
        runsByRowKey.delete(row.id);
        nextCursors.delete(row.id);
        depths.delete(row.id);
        failures.add(row.id);
      }
    }
  };
  await Promise.all(
    Array.from({ length: Math.min(FETCH_CONCURRENCY, requests.length) }, fetchNext),
  );
  return { runsByRowKey, nextCursors, depths, failures, now: Date.now() };
}

export function useAutomationRuns(tasks: readonly AutomationSchedule[], revision: number) {
  const [result, setResult] = useState<DashboardState>();
  const first = tasks[0];
  const queryKey = JSON.stringify({
    revision,
    owner: first && linkedOwner(first.created_by, first.space_id),
    requests: tasks.map((task) => ({
      space_id: task.space_id,
      created_by: task.created_by,
      id: task.id,
      channel_id: task.channel_id,
      config_version: task.config_version,
      last_run_at: task.last_run_at,
      last_status: task.last_status,
    })),
  });
  useEffect(() => {
    const controller = new AbortController();
    const {
      requests,
      owner,
    }: {
      requests: (HistoryRequest & { created_by: string })[];
      owner?: ReturnType<typeof linkedOwner>;
    } = JSON.parse(queryKey);
    const scoped =
      owner &&
      requests.every((row) => row.space_id === owner.spaceId && row.created_by === owner.account);
    const current = () => !!owner && !!scoped && currentLinkedOwner(owner);
    let latest: History | undefined;
    let refreshing = false;
    const retire = () => {
      controller.abort();
      latest = undefined;
      setResult({
        queryKey,
        now: Date.now(),
        runsByRowKey: new Map(),
        nextCursors: new Map(),
        depths: new Map(),
        failures: new Set(requests.map((row) => row.id)),
      });
    };
    async function load(batch: HistoryRequest[], more = false) {
      if (refreshing || controller.signal.aborted) return;
      refreshing = true;
      if (more && latest) setResult({ ...latest, queryKey, loadingMore: true, loadMore });
      try {
        const state = await loadAutomationRuns(batch, controller.signal, latest, more, current);
        if (controller.signal.aborted) return;
        if (!current()) return retire();
        latest = state;
        setResult({ ...state, queryKey, loadMore: state.nextCursors.size ? loadMore : undefined });
      } finally {
        refreshing = false;
      }
    }
    function loadMore() {
      if (latest?.nextCursors.size) void load(requests, true);
    }
    // A focused poll re-reads all already-loaded pages for schedules with
    // pending work, so a finished queue lease cannot remain actionable.
    const refresh = () => {
      if (!latest || refreshing || document.visibilityState !== "visible" || !current()) return;
      const active = requests.filter((row) =>
        latest?.runsByRowKey
          .get(row.id)
          ?.some((run) => run.status === "queued" || run.status === "running"),
      );
      if (active.length) void load(active);
    };
    if (!requests.length) {
      setResult(undefined);
      return;
    }
    const unsubscribe = onSpaceWindowSwitch(retire);
    window.addEventListener(apiSessionInvalidEvent, retire);
    void load(requests);
    const timer = window.setInterval(refresh, 30_000);
    window.addEventListener("focus", refresh);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      controller.abort();
      unsubscribe();
      window.removeEventListener(apiSessionInvalidEvent, retire);
      window.clearInterval(timer);
      window.removeEventListener("focus", refresh);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [queryKey]);

  if (!tasks.length)
    return { now: Date.now(), failures: [], entries: [], loadingMore: false, loadMore: undefined };
  if (queryKey !== result?.queryKey) return;
  return {
    now: result.now,
    failures: tasks.filter((task) => result.failures.has(task.id)),
    loadMore: result.loadMore,
    loadingMore: result.loadingMore,
    entries: tasks
      .flatMap((task) =>
        (result.runsByRowKey.get(task.id) ?? []).map((run) => ({
          key: JSON.stringify([task.id, task.config_version, run.id]),
          task,
          run,
          at: Date.parse(run.attempted_at),
        })),
      )
      .sort((left, right) => right.at - left.at),
  };
}
