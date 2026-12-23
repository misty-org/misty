import type { SpaceMessage } from "./dto/entities";
import type { MessageSpan } from "./dto/common";
import type { SpaceRequest } from "./space_request_types";
import { spaceMessagePageSize, spaceMessageSendTimeoutMs } from "./chat";

export function createSpaceConversationsAPI(request: SpaceRequest) {
  return {
    markConversationRead: (spaceId: string, conversationId: string, seq: number) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/read`,
        { method: "POST", body: JSON.stringify({ seq }) },
      ),
    conversationMessages: (
      spaceId: string,
      conversationId: string,
      before = 0,
      onCached?: (value: { messages: SpaceMessage[] }) => void,
    ) =>
      request<{ messages: SpaceMessage[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/messages?before=${before}&limit=${spaceMessagePageSize}`,
        { onCached },
      ),
    sendConversationMessage: (
      spaceId: string,
      conversationId: string,
      content: MessageSpan[],
      artifactIds: string[] = [],
      attachmentIds: string[] = [],
      replyToMessageId = "",
      clientNonce = "",
      inputModality: "text" | "voice" = "text",
      threadRootId = "",
    ) =>
      request<{
        message: SpaceMessage;
      }>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/messages`,
        {
          method: "POST",
          signal: AbortSignal.timeout(spaceMessageSendTimeoutMs),
          body: JSON.stringify({
            content,
            artifact_ids: artifactIds,
            attachment_ids: attachmentIds,
            reply_to_message_id: replyToMessageId,
            thread_root_id: threadRootId,
            client_nonce: clientNonce,
            input_modality: inputModality,
          }),
        },
      ),
    updateConversationMessage: (
      spaceId: string,
      conversationId: string,
      messageId: string,
      content: MessageSpan[],
      artifactIds: string[] = [],
    ) =>
      request<SpaceMessage>(messagePath(spaceId, conversationId, messageId), {
        method: "PUT",
        body: JSON.stringify({ content, artifact_ids: artifactIds }),
      }),
    deleteConversationMessage: (spaceId: string, conversationId: string, messageId: string) =>
      request(messagePath(spaceId, conversationId, messageId), { method: "DELETE" }),
    addConversationMessageReaction: reactionRequest(request, "PUT"),
    removeConversationMessageReaction: reactionRequest(request, "DELETE"),
  };
}

function messagePath(spaceId: string, conversationId: string, messageId: string): string {
  return `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/messages/${encodeURIComponent(messageId)}`;
}

function reactionRequest(request: SpaceRequest, method: "PUT" | "DELETE") {
  return (spaceId: string, conversationId: string, messageId: string, emoji: string) =>
    request<SpaceMessage>(
      `${messagePath(spaceId, conversationId, messageId)}/reactions/${encodeURIComponent(emoji)}`,
      { method },
    );
}
