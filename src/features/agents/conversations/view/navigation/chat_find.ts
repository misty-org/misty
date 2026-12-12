import { runSearch } from "@/features/agents/channel-threads/channel_view";

export function requestChatFind(channelId: string, query: string) {
  runSearch(channelId, query.trim());
}
