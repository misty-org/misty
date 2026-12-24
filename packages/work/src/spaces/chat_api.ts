import type { MessageSpan, SpaceMessage, SpaceThread } from "./message_types";
import type { SpaceRequest } from "./space_request";

export const spaceMessagePageSize = 50;
const sendTimeoutMs = 30_000;

/** Gives up on a message that takes too long, where the client can. */
export const sendSignal = () =>
  typeof AbortSignal !== "undefined" && typeof AbortSignal.timeout === "function"
    ? AbortSignal.timeout(sendTimeoutMs)
    : undefined;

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
        signal: sendSignal(),
        body: JSON.stringify({
          content,
          artifact_ids: artifactIds,
          attachment_ids: attachmentIds,
          reply_to_message_id: replyToMessageId,
          thread_root_id: threadRootId,
          client_nonce: clientNonce,
        }),
      }),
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
