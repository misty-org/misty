import type {
  ChannelAudience,
  ChannelKind,
  ChannelLinkKind,
  ForumLayout,
  SpaceChannelCategory,
  SpaceChannelLink,
  SpaceConversation,
  SpaceForumTag,
} from "./conversationTypes";
import type { AccountNotificationPrefsDTO } from "./messageNotices";
import type { SpaceThread } from "./messageTypes";
import type { ChannelOverwrite } from "./roleTypes";
import type { UserSpaceSidebarPrefs } from "./sidebarPrefsTypes";
import type { SpaceRequest } from "@misty/core/request";

/** The channels, categories and direct chats of a Space. */
export function createSpaceChannelsAPI(request: SpaceRequest) {
  return {
    conversations: (spaceId: string) =>
      request<{
        conversations: SpaceConversation[];
        categories?: SpaceChannelCategory[];
        everyone_unread_count?: number;
        everyone_mention_count?: number;
      }>(`/spaces/${encodeURIComponent(spaceId)}/conversations`),
    notificationPrefs: () => request<AccountNotificationPrefsDTO>("/me/notification-prefs"),
    saveNotificationPrefs: (prefs: AccountNotificationPrefsDTO) =>
      request<AccountNotificationPrefsDTO>("/me/notification-prefs", {
        method: "PUT",
        body: JSON.stringify(prefs),
      }),
    createConversation: (
      spaceId: string,
      title: string,
      options: {
        topic?: string;
        kind?: ChannelKind;
        audience?: ChannelAudience;
        isAnnouncement?: boolean;
        forumGuidelines?: string;
        forumRequireTag?: boolean;
        forumDefaultLayout?: ForumLayout;
        categoryId?: string | null;
        userId?: string;
        participantUserIds?: string[];
      } = {},
    ) =>
      request<SpaceConversation>(`/spaces/${encodeURIComponent(spaceId)}/conversations`, {
        method: "POST",
        body: JSON.stringify(conversationBody(title, options)),
      }),
    archiveConversation: (spaceId: string, conversationId: string, archived: boolean) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/archive`,
        { method: "POST", body: JSON.stringify({ archived }) },
      ),
    duplicateConversation: (spaceId: string, conversationId: string, title?: string) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/duplicate`,
        { method: "POST", body: JSON.stringify(title ? { title } : {}) },
      ),
    setCategoryOverwrites: (spaceId: string, categoryId: string, overwrites: ChannelOverwrite[]) =>
      request<SpaceChannelCategory>(
        `/spaces/${encodeURIComponent(spaceId)}/categories/${encodeURIComponent(categoryId)}/overwrites`,
        { method: "PUT", body: JSON.stringify({ overwrites }) },
      ),
    hideConversation: (spaceId: string, conversationId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/hide`,
        { method: "POST" },
      ),
    joinConversation: (spaceId: string, conversationId: string) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/join`,
        { method: "POST" },
      ),
    leaveConversation: (spaceId: string, conversationId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/leave`,
        { method: "POST" },
      ),
    addConversationMembers: (spaceId: string, conversationId: string, userIds: string[]) =>
      request<{ conversation: SpaceConversation; added_user_ids: string[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/members`,
        {
          method: "POST",
          body: JSON.stringify({ user_ids: userIds }),
        },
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
    updateConversation: (spaceId: string, conversationId: string, title: string, topic?: string) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
        {
          method: "PATCH",
          body: JSON.stringify({ title, ...(topic !== undefined ? { topic } : {}) }),
        },
      ),
    updateConversationTopic: (spaceId: string, conversationId: string, topic: string) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
        { method: "PATCH", body: JSON.stringify({ topic }) },
      ),
    channelLinks: (spaceId: string, conversationId = "") =>
      request<{ links: SpaceChannelLink[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/channel-links${conversationId ? `?conversation_id=${encodeURIComponent(conversationId)}` : ""}`,
      ).then((res) => res.links ?? []),
    createChannelLink: (
      spaceId: string,
      input: {
        conversation_id?: string;
        kind: ChannelLinkKind;
        label: string;
        url?: string;
        target_id?: string;
      },
    ) =>
      request<{ link: SpaceChannelLink }>(`/spaces/${encodeURIComponent(spaceId)}/channel-links`, {
        method: "POST",
        body: JSON.stringify(input),
      }).then((res) => res.link),
    reorderChannelLinks: (spaceId: string, conversationId: string, ids: string[]) =>
      request(`/spaces/${encodeURIComponent(spaceId)}/channel-links/order`, {
        method: "PUT",
        body: JSON.stringify({ conversation_id: conversationId, ids }),
      }),
    deleteChannelLink: (spaceId: string, linkId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/channel-links/${encodeURIComponent(linkId)}`,
        { method: "DELETE" },
      ),
    sidebarPrefs: (spaceId: string) =>
      request<UserSpaceSidebarPrefs>(`/spaces/${encodeURIComponent(spaceId)}/sidebar-prefs`),
    saveSidebarPrefs: (spaceId: string, prefs: UserSpaceSidebarPrefs) =>
      request<UserSpaceSidebarPrefs>(`/spaces/${encodeURIComponent(spaceId)}/sidebar-prefs`, {
        method: "PUT",
        body: JSON.stringify(prefs),
      }),
    markSpaceReadAll: (
      spaceId: string,
      options: { categoryId?: string; conversationIds?: string[]; includeGeneral?: boolean } = {},
    ) =>
      request<{ marked: string[] }>(`/spaces/${encodeURIComponent(spaceId)}/read-all`, {
        method: "POST",
        body: JSON.stringify({
          ...(options.categoryId ? { category_id: options.categoryId } : {}),
          ...(options.conversationIds?.length ? { conversation_ids: options.conversationIds } : {}),
          ...(options.includeGeneral !== undefined
            ? { include_general: options.includeGeneral }
            : {}),
        }),
      }),
    deleteOrClearConversation: (spaceId: string, conversationId: string) =>
      deleteConversation(request, spaceId, conversationId),
    updateForumSettings: (
      spaceId: string,
      conversationId: string,
      patch: {
        forum_guidelines?: string;
        forum_require_tag?: boolean;
        forum_default_layout?: ForumLayout;
      },
    ) =>
      request<SpaceConversation>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/forum`,
        { method: "PATCH", body: JSON.stringify(patch) },
      ),
    createForumTag: (
      spaceId: string,
      conversationId: string,
      input: { name: string; emoji?: string; moderated?: boolean },
    ) =>
      request<SpaceForumTag>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/forum/tags`,
        { method: "POST", body: JSON.stringify(input) },
      ),
    deleteForumTag: (spaceId: string, conversationId: string, tagId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/forum/tags/${encodeURIComponent(tagId)}`,
        { method: "DELETE" },
      ),
    forumPosts: (
      spaceId: string,
      conversationId: string,
      options: {
        sort?: "activity" | "newest" | "replies";
        tag?: string;
        q?: string;
        includeClosed?: boolean;
      } = {},
    ) => {
      const qs = new URLSearchParams();
      if (options.sort) qs.set("sort", options.sort);
      if (options.tag) qs.set("tag", options.tag);
      if (options.q) qs.set("q", options.q);
      if (options.includeClosed) qs.set("include_closed", "1");
      const suffix = qs.toString() ? `?${qs.toString()}` : "";
      return request<{ posts: SpaceThread[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}/posts${suffix}`,
      );
    },
    setThreadTags: (spaceId: string, rootId: string, tagIds: string[]) =>
      request<{ thread: SpaceThread }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(rootId)}/thread/tags`,
        { method: "PUT", body: JSON.stringify({ tag_ids: tagIds }) },
      ),
  };
}

function conversationBody(
  title: string,
  options: {
    topic?: string;
    kind?: ChannelKind;
    audience?: ChannelAudience;
    isAnnouncement?: boolean;
    forumGuidelines?: string;
    forumRequireTag?: boolean;
    forumDefaultLayout?: ForumLayout;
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
    ...(options.topic?.trim() ? { topic: options.topic.trim() } : {}),
    kind,
    ...(options.isAnnouncement ? { is_announcement: true } : {}),
    ...(kind === "forum"
      ? {
          ...(options.forumGuidelines?.trim()
            ? { forum_guidelines: options.forumGuidelines.trim() }
            : {}),
          ...(options.forumRequireTag ? { forum_require_tag: true } : {}),
          ...(options.forumDefaultLayout
            ? { forum_default_layout: options.forumDefaultLayout }
            : {}),
        }
      : {}),
    ...(options.participantUserIds?.length
      ? { participant_user_ids: options.participantUserIds }
      : {}),
    ...category,
  };
}

function deleteConversation(request: SpaceRequest, spaceId: string, conversationId: string) {
  return request(
    `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(conversationId)}`,
    { method: "DELETE" },
  );
}
