import { useCallback, useEffect, useState } from "react";
import { spaceRequest } from "@/features/spaces/api/api";
import { agentThreadEvent } from "@/features/agents/channel-threads/thread_events";
import type { MemberAgentStatus } from "@/features/spaces/list/member_agents";

export interface HubThreadRow {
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
  last_outcome_by: string | null;
  last_activity_at: string;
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

export function useHubThreads(spaceId: string) {
  const [threads, setThreads] = useState<HubThreadRow[] | null>(null);
  const [error, setError] = useState("");

  const reload = useCallback(async () => {
    try {
      const page = await spaceRequest<{ threads: HubThreadRow[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/agent-threads`,
      );
      setThreads(page.threads ?? []);
      setError("");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  }, [spaceId]);

  useEffect(() => {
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

  return { threads, error, reload };
}
