import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";

export function agentThreadPath(spaceId: string, channelId: string, threadId?: string) {
  const query = new URLSearchParams({ conversation: channelId });
  if (threadId) query.set("thread", threadId);
  return spacesGateway.get().chatPath(spaceId, query);
}
