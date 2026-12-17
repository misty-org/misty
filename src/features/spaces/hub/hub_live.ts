import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { spaceRequest } from "@/features/spaces/api/api";
import { agentThreadEvent } from "@/features/agents";
import type { MemberAgentStatus } from "@/features/spaces/list/member_agents";

export interface HubThreadRow {
  space_id?: string;
  last_seq?: number;
  read_seq?: number;
  id: string;
  conversation_id: string;
  agent_id: string | null;
  title: string | null;
  lease_user_id: string | null;
  lease_device_id: string | null;
  run_sender_user_id: string | null;
  run_state: "working" | "approval" | "input" | null;
  can_approve: boolean;
  last_outcome: "done" | "failed" | "limited" | "stopped" | null;
  last_outcome_at: string | null;
  active_turn_id?: string | null;
  limited_until?: string | null;
  last_outcome_by: string | null;
  last_activity_at: string;
  archived_at?: string | null;
  queued?: number;
  importing?: boolean;
  pinned_at?: string | null;
  pin_order?: string | null;
  settled_at?: string | null;
  snoozed_until?: string | null;
  group_name?: string | null;
}

export type ThreadLifecycleBucket = "pinned" | "active" | "snoozed" | "settled";

export function lifecycleBucketOf(thread: HubThreadRow, nowMs = Date.now()): ThreadLifecycleBucket {
  if (thread.pinned_at) return "pinned";
  if (thread.snoozed_until && Date.parse(thread.snoozed_until) > nowMs) return "snoozed";
  if (thread.settled_at) return "settled";
  return "active";
}

export function groupThreadsByLifecycle(threads: readonly HubThreadRow[], nowMs = Date.now()) {
  const pinned: HubThreadRow[] = [];
  const active: HubThreadRow[] = [];
  const snoozed: HubThreadRow[] = [];
  const settled: HubThreadRow[] = [];
  const groups = new Map<string, HubThreadRow[]>();
  for (const thread of threads) {
    if (thread.group_name) {
      const list = groups.get(thread.group_name) ?? [];
      list.push(thread);
      groups.set(thread.group_name, list);
      continue;
    }
    const bucket = lifecycleBucketOf(thread, nowMs);
    if (bucket === "pinned") pinned.push(thread);
    else if (bucket === "snoozed") snoozed.push(thread);
    else if (bucket === "settled") settled.push(thread);
    else active.push(thread);
  }
  return { pinned, active, snoozed, settled, groups };
}

export type HubThreadPatch =
  | { pinned: boolean }
  | { settled?: boolean; snoozed_until?: string | null; group_name?: string | null };

export async function setThreadLifecycle(
  spaceId: string,
  channelId: string,
  threadId: string,
  patch: HubThreadPatch,
  expectedLastSeq?: number,
) {
  const base = `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(channelId)}/agent-threads/${encodeURIComponent(threadId)}`;
  // Pins have a separate, per-person endpoint. A JSON null does not set
  // either of the server's explicit clear flags on the lifecycle endpoint.
  if ("pinned" in patch)
    return spaceRequest<Pick<HubThreadRow, "pinned_at" | "pin_order">>(
      base + "/pinned",
      patch.pinned ? { method: "PUT", body: "{}" } : { method: "DELETE" },
    );
  return spaceRequest<Pick<HubThreadRow, "settled_at" | "snoozed_until" | "group_name">>(
    base + "/lifecycle",
    {
      method: "PATCH",
      body: JSON.stringify({
        expected_last_seq: expectedLastSeq,
        settled: patch.settled,
        ...(patch.snoozed_until === null
          ? { clear_snooze: true }
          : { snoozed_until: patch.snoozed_until }),
        ...(patch.group_name === null ? { clear_group: true } : { group_name: patch.group_name }),
      }),
    },
  );
}

export const isRunning = (thread: HubThreadRow) =>
  Boolean(thread.lease_user_id) || Boolean(thread.run_state);

export const isWaiting = (thread: HubThreadRow) =>
  thread.run_state === "approval" || thread.run_state === "input";

export function runningThreads(threads: readonly HubThreadRow[], hubChannelId: string) {
  return threads
    .filter((thread) => thread.conversation_id !== hubChannelId && isRunning(thread))
    .sort((a, b) => Number(isWaiting(b)) - Number(isWaiting(a)));
}

export function finishedToday(
  threads: readonly HubThreadRow[],
  hubChannelId: string,
  now = new Date(),
) {
  const today = now.toDateString();
  return threads.filter(
    (thread) =>
      thread.conversation_id !== hubChannelId &&
      !isRunning(thread) &&
      thread.last_outcome_at !== null &&
      new Date(thread.last_outcome_at).toDateString() === today,
  );
}

export interface PresenceRun {
  userId: string;
  agent: MemberAgentStatus;
}

export function hiddenRuns(
  presence: readonly PresenceRun[],
  running: readonly HubThreadRow[],
  me: string,
) {
  return presence.filter(
    ({ userId, agent }) =>
      userId !== me &&
      agent.state !== "resting" &&
      !running.some((thread) => thread.lease_user_id === userId && thread.agent_id === agent.id),
  );
}

export function sharedFiles(presence: readonly PresenceRun[]) {
  const owners = new Map<string, Set<string>>();
  for (const { userId, agent } of presence) {
    if (agent.state === "resting") continue;
    for (const file of agent.files ?? []) {
      const known = owners.get(file) ?? new Set<string>();
      known.add(userId);
      owners.set(file, known);
    }
  }
  return [...owners]
    .filter(([, users]) => users.size > 1)
    .map(([file, users]) => ({ file, userIds: [...users] }));
}

interface ThreadPage {
  archive_supported?: boolean;
  threads: HubThreadRow[];
  next?: string;
}

interface ThreadIndex extends ThreadPage {
  spaceId: string;
  pages: number;
  archiveFilter?: boolean;
}

async function readThreadIndex(
  spaceId: string,
  signal: AbortSignal,
  previous: ThreadIndex | undefined,
  append: boolean,
  archiveFilter?: boolean,
) {
  const path = `/spaces/${encodeURIComponent(spaceId)}/agent-threads`;
  // Reload the depth the person has requested. Page one also contains older
  // pinned and running threads which may appear again on a subsequent page.
  // T3 searches across the full archive, including older pages.
  const count = archiveFilter === true ? Infinity : append ? 1 : (previous?.pages ?? 1);
  const rows = new Map<string, HubThreadRow>();
  if (append) for (const row of previous?.threads ?? []) rows.set(row.id, row);
  let cursor = append ? previous?.next : undefined;
  let pages = append ? (previous?.pages ?? 0) : 0;
  const seen = new Set<string>();
  let supported = false;
  for (let i = 0; i < count; i++) {
    if (cursor) seen.add(cursor);
    const query = new URLSearchParams();
    if (archiveFilter !== undefined) query.set("archived", String(archiveFilter));
    if (cursor) query.set("before", cursor);
    const page = await spaceRequest<ThreadPage>(path + (query.size ? "?" + query : ""), { signal });
    // Legacy servers ignore unknown query parameters. Never show their
    // unfiltered results in Settings or pretend archive mutations succeeded.
    supported = page.archive_supported === true;
    if (archiveFilter === true && !supported)
      throw new Error("Update the Misty server to view archived threads.");
    signal.throwIfAborted();
    for (const row of page.threads ?? []) {
      if (!row.id || !row.conversation_id || (row.space_id && row.space_id !== spaceId)) continue;
      if (archiveFilter !== undefined && !!row.archived_at !== archiveFilter) continue;
      rows.set(row.id, row);
    }
    pages++;
    cursor = page.next && !seen.has(page.next) ? page.next : undefined;
    if (!cursor) break;
  }
  return {
    spaceId,
    pages,
    threads: [...rows.values()],
    next: cursor,
    archiveFilter,
    archive_supported: supported,
  };
}

export function useHubThreads(spaceId: string, archiveFilter?: boolean) {
  const [index, setIndex] = useState<ThreadIndex>();
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const mounted = useRef<{
    spaceId: string;
    index?: ThreadIndex;
    pending?: AbortController;
  } | null>(null);
  useLayoutEffect(() => {
    mounted.current = { spaceId };
    setIndex(undefined);
    setError("");
    setLoading(false);
    return () => {
      mounted.current?.pending?.abort();
      mounted.current = null;
    };
  }, [spaceId, archiveFilter]);

  const load = useCallback(
    async (append: boolean) => {
      const owner = mounted.current;
      if (!spaceId || owner?.spaceId !== spaceId) return;
      if (append && (!owner.index?.next || owner.pending)) return;
      owner.pending?.abort();
      const controller = new AbortController();
      owner.pending = controller;
      setLoading(true);
      try {
        const next = await readThreadIndex(
          spaceId,
          controller.signal,
          owner.index,
          append,
          archiveFilter,
        );
        if (controller.signal.aborted) return;
        owner.index = next;
        setIndex(next);
        setError("");
      } catch (reason) {
        if (controller.signal.aborted) return;
        const status =
          reason && typeof reason === "object" && "status" in reason ? reason.status : undefined;
        if (archiveFilter === true || status === 401 || status === 403 || status === 404) {
          owner.index = undefined;
          setIndex(undefined);
        }
        setError(reason instanceof Error ? reason.message : String(reason));
      } finally {
        if (!controller.signal.aborted) {
          owner.pending = undefined;
          setLoading(false);
        }
      }
    },
    [spaceId, archiveFilter],
  );
  const reload = useCallback(() => load(false), [load]);
  const more = useCallback(() => load(true), [load]);

  useEffect(() => {
    if (!spaceId) return;
    let timer: number | undefined;
    const changed = (event: Event) => {
      const detail = (event as CustomEvent<{ space_id?: string }>).detail;
      if (detail?.space_id && detail.space_id !== spaceId) return;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void reload(), 300);
    };
    const online = () => void reload();
    void reload();
    window.addEventListener(agentThreadEvent, changed);
    window.addEventListener("online", online);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener(agentThreadEvent, changed);
      window.removeEventListener("online", online);
    };
  }, [spaceId, reload]);

  const current =
    index?.spaceId === spaceId && index.archiveFilter === archiveFilter ? index : undefined;
  return {
    threads: current?.threads ?? null,
    archiveSupported: current?.archive_supported === true,
    error,
    reload,
    more,
    hasMore: !!current?.next,
    loading,
  };
}
