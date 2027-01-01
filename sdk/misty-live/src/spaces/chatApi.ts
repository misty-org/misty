import type {
  MessageReference,
  MessageSpan,
  ReactionUser,
  SpaceMessage,
  SpaceThread,
} from "./messageTypes";
import type { SpaceRequest } from "@misty/core/request";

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
      alsoSendToChannel = false,
      options?: { silent?: boolean; replyNotify?: boolean },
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
          also_send_to_channel: alsoSendToChannel || undefined,
          silent: options?.silent || undefined,
          reply_notify: options?.replyNotify,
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
    channelThreads: (spaceId: string, conversationId: string, includeClosed = true) =>
      request<{ threads: SpaceThread[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/threads?scope=channel&conversation_id=${encodeURIComponent(conversationId)}&include_closed=${includeClosed ? "1" : "0"}`,
      ),
    getThread: (spaceId: string, rootId: string) =>
      request<{ thread: SpaceThread }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread`,
      ),
    startThread: (
      spaceId: string,
      input: {
        conversation_id?: string;
        root_message_id?: string;
        name: string;
        is_private?: boolean;
        member_user_ids?: string[];
        content?: MessageSpan[];
        tag_ids?: string[];
        attachment_ids?: string[];
      },
    ) =>
      request<{ thread: SpaceThread }>(`/spaces/${encodeURIComponent(spaceId)}/threads`, {
        method: "POST",
        body: JSON.stringify(input),
      }),
    updateThread: (
      spaceId: string,
      rootId: string,
      patch: { name?: string; state?: "open" | "closed" | "locked"; auto_close_hours?: number },
    ) =>
      request<{ thread: SpaceThread }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread`,
        { method: "PATCH", body: JSON.stringify(patch) },
      ),
    setThreadFollow: (spaceId: string, rootId: string, following: boolean) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread/follow`,
        { method: following ? "PUT" : "DELETE" },
      ),
    setThreadMute: (spaceId: string, rootId: string, muted: boolean) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread/mute`,
        { method: muted ? "PUT" : "DELETE" },
      ),
    addThreadMembers: (spaceId: string, rootId: string, userIds: string[]) =>
      request<{ added_user_ids: string[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread/members`,
        { method: "POST", body: JSON.stringify({ user_ids: userIds }) },
      ),
    removeThreadMember: (spaceId: string, rootId: string, userId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread/members/${encodeURIComponent(userId)}`,
        { method: "DELETE" },
      ),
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
    forwardMessage: (spaceId: string, messageId: string, targetConversationId: string, note = "") =>
      request<{ message: SpaceMessage }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/forward`,
        {
          method: "POST",
          body: JSON.stringify({ target_conversation_id: targetConversationId, note }),
        },
      ),
    messageReference: (spaceId: string, messageId: string) =>
      request<MessageReference>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/reference`,
      ),
    reactionUsers: (spaceId: string, messageId: string, emoji: string) =>
      request<{ users: ReactionUser[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/reactions/${encodeURIComponent(emoji)}/users`,
      ).then((res) => res.users ?? []),
    searchSpaceMessages: (
      spaceId: string,
      params: {
        q?: string;
        from?: string;
        in?: string;
        mentions?: string;
        has?: string;
        before?: string;
        after?: string;
        pinned?: boolean;
        author_kind?: "person" | "bot" | "";
        sort?: "relevance" | "newest";
        limit?: number;
        offset?: number;
      },
    ) => {
      const qs = new URLSearchParams();
      if (params.q) qs.set("q", params.q);
      if (params.from) qs.set("from", params.from);
      if (params.in) qs.set("in", params.in);
      if (params.mentions) qs.set("mentions", params.mentions);
      if (params.has) qs.set("has", params.has);
      if (params.before) qs.set("before", params.before);
      if (params.after) qs.set("after", params.after);
      if (params.pinned) qs.set("pinned", "1");
      if (params.author_kind) qs.set("author_kind", params.author_kind);
      if (params.sort) qs.set("sort", params.sort);
      if (params.limit) qs.set("limit", String(params.limit));
      if (params.offset) qs.set("offset", String(params.offset));
      return request<{
        messages: SpaceMessage[];
        count: number;
        total: number;
        has_more: boolean;
        offset: number;
      }>(`/spaces/${encodeURIComponent(spaceId)}/messages/search?${qs.toString()}`);
    },
    sharedMedia: (
      spaceId: string,
      conversationId: string,
      options: {
        kind?: "files" | "links" | "all";
        q?: string;
        from?: string;
        offset?: number;
      } = {},
    ) => {
      const qs = new URLSearchParams();
      if (conversationId) qs.set("conversation_id", conversationId);
      if (options.kind) qs.set("kind", options.kind);
      if (options.q) qs.set("q", options.q);
      if (options.from) qs.set("from", options.from);
      if (options.offset) qs.set("offset", String(options.offset));
      return request<{
        files: Array<{
          attachment: import("./messageTypes").MessageAttachment;
          message_id: string;
          sender_user_id: string;
          sender_name: string;
          created_at: string;
        }>;
        links: Array<{
          url: string;
          message_id: string;
          sender_user_id: string;
          sender_name: string;
          preview: string;
          created_at: string;
        }>;
      }>(`/spaces/${encodeURIComponent(spaceId)}/shared-media?${qs.toString()}`);
    },
    messageByDate: (spaceId: string, conversationId: string, dateYmd: string) => {
      const qs = new URLSearchParams({ date: dateYmd });
      if (conversationId) qs.set("conversation_id", conversationId);
      return request<{ message_id: string }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/by-date?${qs.toString()}`,
      );
    },
  };
}
