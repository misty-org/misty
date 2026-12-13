import { useChatFindStore } from "@/features/chat-find";

export function requestChatFind(channelId: string, query: string) {
  useChatFindStore.getState().open(channelId, query.trim());
}
