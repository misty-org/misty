// Adapted from Orca's resource-usage-chat-row. Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useShallow } from "zustand/react/shallow";
import { agentThreadPath, useThreadStore } from "@/features/agents";
import { useSpaceConversationList } from "@/features/spaces";

// Only turns running in this renderer set mine. A streamed turn belonging to
// another machine (even one signed in to this account) does not count.
export function useResourceChats(
  account: string,
  spaceId: string | null,
  open: (route: string) => void,
) {
  const conversations = useSpaceConversationList(spaceId ?? "");
  const channels = useThreadStore((s) => (spaceId ? s.channels : undefined));
  // Return stable IDs as transcript batches arrive. No message content enters the manager.
  const local = useThreadStore(
    useShallow((state) => {
      const active: string[] = [];
      if (!spaceId || !channels) return active;
      for (const channel of Object.values(channels)) {
        if (channel.place.spaceId !== spaceId || channel.error) continue;
        for (const thread of channel.threads) {
          const entry = state.threads[thread.id];
          if (
            !entry ||
            entry.place.spaceId !== spaceId ||
            entry.place.channelId !== channel.place.channelId ||
            entry.place.threadId !== thread.id ||
            entry.place.agentId !== channel.place.agentId ||
            entry.place.projectId !== channel.place.projectId
          )
            continue;
          if (
            Object.values(entry.live).some(
              (turn) =>
                turn.mine &&
                turn.userId === account &&
                (turn.message.state === "pending" || turn.message.state === "streaming"),
            )
          )
            active.push(
              JSON.stringify([
                channel.place.channelId,
                channel.place.agentId,
                channel.place.projectId,
                thread.id,
              ]),
            );
        }
      }
      return active;
    }),
  );
  if (!spaceId || !channels || !local.length || !conversations.data || conversations.error)
    return [];
  const available = new Map(
    conversations.data
      .filter(
        (c) =>
          c.kind === "agent" && c.space_id === spaceId && c.readable !== false && !c.archived_at,
      )
      .map((c) => [c.id, c]),
  );
  const ids = new Set(local);
  const rows = [];
  for (const channel of Object.values(channels)) {
    const { channelId, agentId, projectId } = channel.place;
    const conversation = available.get(channelId);
    if (
      channel.error ||
      channel.place.spaceId !== spaceId ||
      !conversation ||
      (conversation.agent_id && conversation.agent_id !== agentId) ||
      (conversation.project_id && conversation.project_id !== projectId)
    )
      continue;
    for (const thread of channel.threads) {
      if (
        thread.space_id !== spaceId ||
        thread.conversation_id !== channelId ||
        !thread.open ||
        !ids.delete(JSON.stringify([channelId, agentId, projectId, thread.id]))
      )
        continue;
      rows.push({
        id: thread.id,
        title: channel.titles[thread.id] || thread.title || conversation.title || "Agent session",
        agent: conversation.title,
        onOpen: () => open(agentThreadPath(spaceId, channelId, thread.id)),
      });
    }
  }
  return rows.sort((a, b) => a.title.localeCompare(b.title) || a.id.localeCompare(b.id));
}
