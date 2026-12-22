import type {
  ChannelAudience,
  ChannelOverwrite,
  ChannelKind,
  SpaceChannelCategory,
  SpaceConversation,
  SpaceMessage,
} from "./dto/entities";
import type { MessageSpan } from "./dto/common";
import type { SpaceRequest } from "./space_request_types";
import { spaceMessagePageSize, spaceMessageSendTimeoutMs } from "./chat";

export function createSpaceConversationsAPI(request: SpaceRequest) {
  return {
    conversations: (spaceId: string) =>
      request<{
        conversations: SpaceConversation[];
        categories?: SpaceChannelCategory[];
        everyone_unread_count?: number;
      }>(`/spaces/${encodeURIComponent(spaceId)}/conversations`),
    createConversation: (
      spaceId: string,
      title: string,
      options: {
        kind?: ChannelKind;
        audience?: ChannelAudience;
        agentId?: string;
        categoryId?: string | null;
        userId?: string;
        participantUserIds?: string[];
      } = {},
    ) =>
      request<SpaceConversation>(`/spaces/${encodeURIComponent(spaceId)}/conversations`, {
        method: "POST",
        body: JSON.stringify(conversationBody(title, options)),
      }),
    hideConversation: (spaceId: string, conversationId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/hide`,
        { method: "POST" },
      ),
    shareWithSpace: (spaceId: string, conversationId: string, overwrites?: ChannelOverwrite[]) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/multi`,
        overwrites?.length
          ? { method: "POST", body: JSON.stringify({ overwrites }) }
          : { method: "POST" },
      ),
    placeConversation: (
      spaceId: string,
      conversationId: string,
      categoryId: string | null,
      afterId: string | null,
    ) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/place`,
        {
          method: "PUT",
          body: JSON.stringify({ category_id: categoryId ?? "", after_id: afterId ?? "" }),
        },
      ),
    createCategory: (spaceId: string, name: string) =>
      request<SpaceChannelCategory>(`/spaces/${encodeURIComponent(spaceId)}/categories`, {
        method: "POST",
        body: JSON.stringify({ name }),
      }),
    updateCategory: (
      spaceId: string,
      categoryId: string,
      change: { name?: string; afterId?: string | null },
    ) =>
      request<SpaceChannelCategory>(
        `/spaces/${encodeURIComponent(spaceId)}/categories/${encodeURIComponent(categoryId)}`,
        {
          method: "PATCH",
          body: JSON.stringify({
            ...(change.name === undefined ? {} : { name: change.name }),
            ...(change.afterId === undefined ? {} : { after_id: change.afterId ?? "" }),
          }),
        },
      ),
    deleteCategory: (spaceId: string, categoryId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/categories/${encodeURIComponent(categoryId)}`,
        { method: "DELETE" },
      ),
    updateConversation: (spaceId: string, conversationId: string, title: string) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
        { method: "PATCH", body: JSON.stringify({ title }) },
      ),
    deleteOrClearConversation: (spaceId: string, conversationId: string) =>
      deleteConversation(request, spaceId, conversationId),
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

function conversationBody(
  title: string,
  options: {
    kind?: ChannelKind;
    audience?: ChannelAudience;
    agentId?: string;
    categoryId?: string | null;
    userId?: string;
    participantUserIds?: string[];
  },
) {
  const audience = options.audience ?? "space";
  const category = options.categoryId ? { category_id: options.categoryId } : {};
  if (audience === "direct")
    return { kind: "text", audience, user_id: options.userId ?? "", ...category };
  if (audience === "group")
    return {
      title,
      kind: "text",
      audience,
      participant_user_ids: options.participantUserIds ?? [],
      ...category,
    };
  const kind = audience === "single" ? "agent" : (options.kind ?? "text");
  return {
    title,
    kind,
    ...(audience === "space" ? {} : { audience }),
    ...(kind === "agent" && options.agentId ? { agent_id: options.agentId } : {}),
    ...category,
  };
}

function deleteConversation(request: SpaceRequest, spaceId: string, conversationId: string) {
  return request(
    `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
    { method: "DELETE" },
  );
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
