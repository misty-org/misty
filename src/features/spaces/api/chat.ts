import type { SpaceMessage, SpaceThread } from "./dto/entities";
import type { MessageSpan } from "./dto/common";

import type { SpaceRequest } from "./space_request_types";

export const spaceMessagePageSize = 50;
export const spaceMessageSendTimeoutMs = 30_000;

export function createSpaceChatAPI(request: SpaceRequest) {
  return {
    messages: (
      spaceId: string,
      before = 0,
      onCached?: (value: { messages: SpaceMessage[] }) => void,
    ) =>
      request<{ messages: SpaceMessage[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages?before=${before}&limit=${spaceMessagePageSize}`,
        { onCached },
      ),
    sendMessage: (
      spaceId: string,
      content: MessageSpan[],
      artifactIds: string[] = [],
      attachmentIds: string[] = [],
      replyToMessageId = "",
      clientNonce = "",
      threadRootId = "",
    ) =>
      request<{
        message: SpaceMessage;
      }>(`/spaces/${encodeURIComponent(spaceId)}/messages`, {
        method: "POST",
        signal: AbortSignal.timeout(spaceMessageSendTimeoutMs),
        body: JSON.stringify({
          content,
          artifact_ids: artifactIds,
          attachment_ids: attachmentIds,
          reply_to_message_id: replyToMessageId,
          thread_root_id: threadRootId,
          client_nonce: clientNonce,
        }),
      }),
    agentReply: (
      spaceId: string,
      conversationId: string,
      reply: {
        agent_id: string;
        reply_to_message_id: string;
        content: MessageSpan[];
        steps: string[];
        model: string;
        client_nonce: string;
      },
      headers: Record<string, string> = {},
    ) =>
      request<{ message: SpaceMessage }>(
        conversationId
          ? `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/messages/agent-replies`
          : `/spaces/${encodeURIComponent(spaceId)}/messages/agent-replies`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json", ...headers },
          signal: AbortSignal.timeout(spaceMessageSendTimeoutMs),
          body: JSON.stringify(reply),
        },
      ),
    messagesAround: (spaceId: string, messageId: string, each = 1) =>
      request<{ messages: SpaceMessage[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/around?each=${each}`,
      ),
    threadReplies: (
      spaceId: string,
      rootId: string,
      before = 0,
      onCached?: (value: { messages: SpaceMessage[]; has_older: boolean }) => void,
    ) =>
      request<{ messages: SpaceMessage[]; has_older: boolean }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/replies?before=${before}&limit=50`,
        { onCached },
      ),
    markThreadRead: (spaceId: string, rootId: string, seq = 0) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread/read`,
        { method: "POST", body: JSON.stringify({ seq }) },
      ),
    threads: (spaceId: string) =>
      request<{ threads: SpaceThread[] }>(`/spaces/${encodeURIComponent(spaceId)}/threads`),
    updateMessage: (
      spaceId: string,
      messageId: string,
      content: MessageSpan[],
      artifactIds: string[] = [],
    ) =>
      request<SpaceMessage>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}`,
        { method: "PUT", body: JSON.stringify({ content, artifact_ids: artifactIds }) },
      ),
    deleteMessage: (spaceId: string, messageId: string) =>
      request(`/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}`, {
        method: "DELETE",
      }),
    addMessageReaction: (spaceId: string, messageId: string, emoji: string) =>
      request<SpaceMessage>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/reactions/${encodeURIComponent(emoji)}`,
        { method: "PUT" },
      ),
    removeMessageReaction: (spaceId: string, messageId: string, emoji: string) =>
      request<SpaceMessage>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/reactions/${encodeURIComponent(emoji)}`,
        { method: "DELETE" },
      ),
    markRead: (spaceId: string, seq: number) =>
      request(`/spaces/${encodeURIComponent(spaceId)}/read`, {
        method: "POST",
        body: JSON.stringify({ seq }),
      }),
  };
}
