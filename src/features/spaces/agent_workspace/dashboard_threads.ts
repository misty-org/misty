// Adapt Orca's agent-status/presentation/dashboard-snapshot to the same
// authorized index as Workbench Threads. No messages or run controls here.
import { useState } from "react";
import type { DashboardAgent } from "@misty/ui";
import { agentThreadPath } from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import {
  reloadSpaceConversations,
  useSpaceConversationList,
} from "@/features/spaces/chat/space_conversations_resource";
import { currentLinkedOwner, linkedOwner } from "./linked_thread";
import { useHubThreads, type HubThreadRow } from "./hub_live";

function status(
  row: HubThreadRow,
  account: string,
): Pick<DashboardAgent, "lane" | "detail"> | undefined {
  if (row.run_state || row.lease_user_id) {
    if (row.lease_user_id !== account) return;
    if (row.run_state === "approval") return { lane: "attention", detail: "Awaiting approval" };
    if (row.run_state === "input") return { lane: "attention", detail: "Waiting for input" };
    return { lane: "working", detail: "Running in a thread" };
  }
  if (row.last_outcome_by !== account || !row.last_outcome) return;
  if (row.last_outcome === "failed") return { lane: "attention", detail: "Run failed" };
  if (row.last_outcome === "limited") return { lane: "attention", detail: "Usage limit reached" };
  if (row.last_outcome === "stopped") return { lane: "idle", detail: "Stopped" };
  const seen =
    row.last_seq !== undefined && row.read_seq !== undefined && row.read_seq >= row.last_seq;
  return { lane: seen ? "idle" : "done", detail: "Completed" };
}

export function dashboardThreads(
  account: string,
  spaceId: string,
  channels: readonly SpaceConversation[],
  threads: readonly HubThreadRow[],
  reveal: (route: string) => void,
): DashboardAgent[] {
  if (!account || !spaceId) return [];
  const available = new Map(
    channels
      .filter(
        (row) =>
          row.space_id === spaceId &&
          row.kind === "agent" &&
          row.readable !== false &&
          !row.archived_at &&
          row.agent_id,
      )
      .map((row) => [row.id, row]),
  );
  return threads.flatMap((thread) => {
    const channel = available.get(thread.conversation_id);
    if (
      !channel ||
      !thread.id ||
      thread.importing ||
      thread.archived_at ||
      (thread.space_id && thread.space_id !== spaceId) ||
      thread.agent_id !== channel.agent_id
    )
      return [];
    const state = status(thread, account);
    if (!state) return [];
    return [
      {
        ...state,
        id: "thread:" + thread.id,
        source: "thread" as const,
        title: thread.title || channel.title || "Agent session",
        agent: channel.title || "Agent thread",
        onOpen: () => reveal(agentThreadPath(spaceId, channel.id, thread.id)),
      },
    ];
  });
}

/** The dashboard is remounted on every account, profile, window or Space change. */
export function useDashboardThreads(
  account: string,
  spaceId: string | null,
  reveal: (route: string) => void,
) {
  const [owner] = useState(() => linkedOwner(account, spaceId ?? ""));
  const scope =
    spaceId && owner.account === account && owner.spaceId === spaceId && currentLinkedOwner(owner)
      ? spaceId
      : "";
  const list = useHubThreads(scope, false);
  const channels = useSpaceConversationList(scope);
  const failed = !!scope && !!(list.error || channels.error);
  return {
    cards: failed
      ? []
      : dashboardThreads(account, scope, channels.data ?? [], list.threads ?? [], (route) => {
          if (currentLinkedOwner(owner)) reveal(route);
        }),
    failed,
    loading: !!scope && (list.loading || channels.loading),
    reload: () => {
      if (!scope || !currentLinkedOwner(owner)) return;
      void list.reload();
      void reloadSpaceConversations(scope).catch(() => undefined);
    },
    more:
      scope && list.hasMore && !failed
        ? () => {
            if (currentLinkedOwner(owner)) void list.more();
          }
        : undefined,
  };
}
