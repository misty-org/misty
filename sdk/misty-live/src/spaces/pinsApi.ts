import type { SpaceMessage } from "./messageTypes";
import type { SpaceRequest } from "@misty/core/request";

function pinsBase(spaceId: string, conversationId: string) {
  const space = `/spaces/${encodeURIComponent(spaceId)}`;
  return conversationId ? `${space}/conversations/${encodeURIComponent(conversationId)}` : space;
}

export function createSpacePinsAPI(request: SpaceRequest) {
  return {
    pinMessage: (spaceId: string, conversationId: string, messageId: string) =>
      request(
        `${pinsBase(spaceId, conversationId)}/messages/${encodeURIComponent(messageId)}/pin`,
        {
          method: "PUT",
        },
      ),
    unpinMessage: (spaceId: string, conversationId: string, messageId: string) =>
      request(
        `${pinsBase(spaceId, conversationId)}/messages/${encodeURIComponent(messageId)}/pin`,
        {
          method: "DELETE",
        },
      ),
    pinnedMessages: (spaceId: string, conversationId: string) =>
      request<{ messages: SpaceMessage[] }>(`${pinsBase(spaceId, conversationId)}/pins`).then(
        (result) => result.messages ?? [],
      ),
  };
}
