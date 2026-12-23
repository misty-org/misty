import type {
  ChannelAudience,
  ChannelKind,
  SpaceChannelCategory,
  SpaceConversation,
} from "./conversation_types";
import type { SpaceRequest } from "./space_request";

/** The channels, categories and direct chats of a Space. */
export function createSpaceChannelsAPI(request: SpaceRequest) {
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
  };
}

function conversationBody(
  title: string,
  options: {
    kind?: ChannelKind;
    audience?: ChannelAudience;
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
  const kind = options.kind ?? "text";
  return {
    title,
    kind,
    ...category,
  };
}

function deleteConversation(request: SpaceRequest, spaceId: string, conversationId: string) {
  return request(
    `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
    { method: "DELETE" },
  );
}
