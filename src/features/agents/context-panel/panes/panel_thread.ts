// T3 Code threadSubagentsPanel.logic.ts, 3230a8a3 (MIT © 2026 T3 Tools Inc.).
// A member needs both a live shell and permission on this exact thread.
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import type { SideChatTarget } from "@/features/agents/conversations/view/side_chat_drafts";
import { useThreadStore } from "@/features/agents/channel-threads/thread_store";
import type { AgentThreadRow, ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import { agentThreadPath } from "@/features/agents/channel-threads/thread_route";
import { requestOpenRoute } from "@/shared/lib/open_route";

export function panelIdentity() {
  return JSON.stringify([readAPISessionGeneration(), currentProfile().id, currentWindowId()]);
}

export function panelThread(
  target: SideChatTarget,
  threadId: string,
  identity: string,
): AgentThreadRow | undefined {
  const { account, origin } = target;
  const { channelId, spaceId, agentId, projectId } = origin;
  const { channels, threads } = useThreadStore.getState();
  const channel = channels[channelId];
  const reference = channel?.referenceSession;
  if (
    !account ||
    !threadId ||
    !origin.threadId ||
    !currentProfile().id ||
    !spaceId ||
    !agentId ||
    !channelId ||
    account !== agentAccountId() ||
    account !== readAPIAccountId() ||
    isAPISessionTransitioning() ||
    isAPISignedOut() ||
    spaceWindow().spaceId !== spaceId ||
    panelIdentity() !== identity ||
    !channel?.loaded ||
    channel.error ||
    reference?.accountId !== account ||
    reference.generation !== readAPISessionGeneration()
  )
    return;
  for (const id of new Set([origin.threadId, threadId])) {
    const entry = threads[id];
    if (entry && entry.place.threadId !== id) return;
    if (
      [channel.place, entry?.place].some(
        (place) =>
          place &&
          (place.agentId !== agentId ||
            place.channelId !== channelId ||
            place.spaceId !== spaceId ||
            place.projectId !== projectId),
      )
    )
      return;
    const rows = channel.threads.filter((row) => row.id === id);
    const row = rows[0];
    if (rows.length !== 1 || row.space_id !== spaceId || row.conversation_id !== channelId) return;
  }
  return channel.threads.find((row) => row.id === threadId);
}

export function openPanelThread({ spaceId, channelId, threadId }: ThreadPlace) {
  requestOpenRoute(agentThreadPath(spaceId, channelId, threadId), true);
}
