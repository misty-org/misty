// Adapted from T3 Code's client-runtime/state/{threadInbox,threadList,
// threadGroups}.ts (MIT © 2026 T3 Tools Inc., 3230a8a3).
import { useLayoutEffect, useRef, useState } from "react";
import type { StateMarkKind } from "@misty/ui";
import {
  isRunning,
  isWaiting,
  lifecycleBucketOf,
  type HubThreadRow,
  type ThreadLifecycleBucket,
} from "./hub_live";

export type ThreadSection = ThreadLifecycleBucket | "working";
export const threadSections: readonly { id: ThreadSection; title: string }[] = [
  { id: "pinned", title: "Pinned" },
  { id: "active", title: "Active" },
  { id: "working", title: "Working" },
  { id: "snoozed", title: "Snoozed" },
  { id: "settled", title: "Settled" },
];
const exitGrace = 2000;
const staleExit = 60_000;
type Run = { phase: "working" | "returning" | "returned"; at: number; deadline?: number };
type Observed = ReadonlyMap<string, Run>;
const identity = (row: HubThreadRow) => JSON.stringify([row.conversation_id, row.id]);
const timestamp = (iso: string | null | undefined) => (iso ? Date.parse(iso) || 0 : 0);
export const groupOf = (row: HubThreadRow) => row.group_name?.trim() || undefined;
const needsInput = (row: HubThreadRow) => isWaiting(row) || row.can_approve;

// T3's collapsed group priority also applies to a single visible thread.
// Never let the failure from a previous turn mask a run that is now working.
export function displayThreadState(
  rows: readonly HubThreadRow[],
  now: number,
  includeUnread = false,
): { state?: StateMarkKind; stateLabel?: string } {
  if (rows.some(needsInput)) return { state: "waiting" };
  if (
    rows.some(
      (row) =>
        !isRunning(row) && row.last_outcome === "limited" && timestamp(row.limited_until) > now,
    )
  )
    return { state: "waiting", stateLabel: "Usage limit reached" };
  if (rows.some((row) => !isRunning(row) && row.last_outcome === "failed"))
    return { state: "failed" };
  if (rows.some(isRunning)) return { state: "working" };
  if (includeUnread && rows.some((row) => (row.last_seq ?? 0) > (row.read_seq ?? 0)))
    return { state: "unread" };
  return {};
}

// Hold only shelf placement across a short gap between turns. Never infer a
// running agent from the grace period or give stale work another two seconds.
export function observeThreadRuns(rows: readonly HubThreadRow[], previous: Observed, now: number) {
  const runs = new Map<string, Run>();
  let nextDeadline = Infinity;
  for (const row of rows) {
    if (row.archived_at || groupOf(row) || lifecycleBucketOf(row, now) !== "active") continue;
    const key = identity(row);
    const before = previous.get(key);
    const ended = timestamp(row.last_outcome_at);
    if (isRunning(row) && !needsInput(row)) {
      runs.set(key, { phase: "working", at: ended });
      continue;
    }
    if (!before) continue;
    if (before.phase === "returned") {
      runs.set(key, before);
      continue;
    }
    const completed = ended !== before.at && before.phase === "working" ? ended : 0;
    const immediate =
      needsInput(row) ||
      row.last_outcome === "failed" ||
      row.last_outcome === "limited" ||
      row.last_outcome === "stopped";
    const deadline = before.deadline ?? now + exitGrace;
    const at = before.phase === "returning" ? before.at : completed || now;
    if (!immediate && deadline > now && (!completed || completed > now - staleExit)) {
      runs.set(key, { phase: "returning", at, deadline });
      nextDeadline = Math.min(nextDeadline, deadline);
    } else runs.set(key, { phase: "returned", at });
  }
  return { runs, nextDeadline };
}

export function useObservedRuns(enabled: boolean, rows: readonly HubThreadRow[]) {
  const last = useRef<Observed>(new Map());
  const [observed, setObserved] = useState<Observed>(last.current);
  useLayoutEffect(() => {
    if (!enabled) {
      if (last.current.size) {
        last.current = new Map();
        setObserved(last.current);
      }
      return;
    }
    let timer: number | undefined;
    const update = () => {
      const now = Date.now();
      const { runs, nextDeadline } = observeThreadRuns(rows, last.current, now);
      last.current = runs;
      setObserved(runs);
      if (Number.isFinite(nextDeadline))
        timer = window.setTimeout(update, Math.max(0, nextDeadline - now));
    };
    update();
    return () => window.clearTimeout(timer);
  }, [enabled, rows]);
  return observed;
}

type SectionOptions = { workingShelf: boolean; groupSections: boolean };
export function partitionThreadShelves(
  rows: readonly HubThreadRow[],
  options: SectionOptions,
  observed: Observed,
  now: number,
  automatic: (row: HubThreadRow) => ThreadLifecycleBucket | undefined,
) {
  const sections: Record<ThreadSection, HubThreadRow[]> = {
    pinned: [],
    active: [],
    working: [],
    snoozed: [],
    settled: [],
  };
  const pinnedGroups = new Set<string>();
  for (const row of rows) {
    const section = automatic(row) ?? lifecycleBucketOf(row, now);
    const group = groupOf(row);
    const phase = observed.get(identity(row))?.phase;
    if (section === "pinned" && options.groupSections && group) pinnedGroups.add(group);
    if (
      section === "active" &&
      options.workingShelf &&
      !group &&
      !needsInput(row) &&
      // Preserve the selected shelf for the render immediately before the
      // tracker classifies a just-ended run in its layout effect.
      (isRunning(row) || phase === "working" || phase === "returning")
    )
      sections.working.push(row);
    else sections[section].push(row);
  }
  // Pin only the real member on the server. Its active siblings follow it
  // visually, and snoozed and settled members keep their own placement.
  if (pinnedGroups.size) {
    sections.active = sections.active.filter((row) => {
      if (!pinnedGroups.has(groupOf(row) ?? "")) return true;
      sections.pinned.push(row);
      return false;
    });
  }
  if (options.workingShelf) {
    const order = (row: HubThreadRow) =>
      Math.max(
        timestamp(row.last_activity_at),
        timestamp(row.last_outcome_at),
        observed.get(identity(row))?.at ?? 0,
      );
    sections.active.sort(
      (a, b) => Number(needsInput(b)) - Number(needsInput(a)) || order(b) - order(a),
    );
    sections.working.sort((a, b) => timestamp(b.last_activity_at) - timestamp(a.last_activity_at));
  }
  return sections;
}

export type ThreadCluster = { group?: string; members: HubThreadRow[] };
export function clusterThreads(
  rows: readonly HubThreadRow[],
  section: ThreadSection,
  grouped: boolean,
) {
  const clusters: ThreadCluster[] = [];
  const groups = new Map<string, ThreadCluster>();
  for (const row of rows) {
    const group = grouped ? groupOf(row) : undefined;
    if (!group) {
      clusters.push({ members: [row] });
      continue;
    }
    let cluster = groups.get(group);
    if (!cluster) {
      cluster = { group, members: [] };
      groups.set(group, cluster);
      clusters.push(cluster);
    }
    cluster.members.push(row);
  }
  if (groups.size && (section === "active" || section === "snoozed")) {
    return [...groups.values(), ...clusters.filter((item) => !item.group)];
  }
  return clusters;
}
