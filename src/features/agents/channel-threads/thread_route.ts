import { spaceChatPath } from "@/features/spaces";

export function agentThreadPath(spaceId: string, channelId: string, threadId?: string) {
  const query = new URLSearchParams({ conversation: channelId });
  if (threadId) query.set("thread", threadId);
  return spaceChatPath(spaceId, query);
}
