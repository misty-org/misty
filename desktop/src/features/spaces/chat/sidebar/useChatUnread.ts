import {
  useSpaceConversationList,
  useSpaceEveryoneMentions,
  useSpaceEveryoneUnread,
  useSpacesConversations,
  type SpaceConversation,
} from "@/features/spaces";
import {
  noticesMuted,
  useMessageNotices,
  type MessageNoticePrefs,
} from "@/shared/lib/messageNotices";

function unreadIn(
  notices: MessageNoticePrefs,
  spaceId: string,
  conversations: readonly SpaceConversation[],
  everyone: number,
) {
  return conversations.reduce(
    (total, c) =>
      c.readable === false ||
      c.joined === false ||
      c.kind === "voice" ||
      noticesMuted(notices, spaceId, c.id, { categoryId: c.category_id })
        ? total
        : total + Math.max(0, c.unread_count ?? 0),
    noticesMuted(notices, spaceId, "") ? 0 : everyone,
  );
}

function mentionsIn(
  notices: MessageNoticePrefs,
  spaceId: string,
  conversations: readonly SpaceConversation[],
  everyoneMentions: number,
) {
  return conversations.reduce(
    (total, c) =>
      c.readable === false ||
      c.joined === false ||
      c.kind === "voice" ||
      noticesMuted(notices, spaceId, c.id, { categoryId: c.category_id })
        ? total
        : total + Math.max(0, c.mention_count ?? 0),
    noticesMuted(notices, spaceId, "") ? 0 : everyoneMentions,
  );
}

export function useChatUnread(activeSpaceId: string, valid = true) {
  const { data } = useSpaceConversationList(activeSpaceId);
  const everyone = useSpaceEveryoneUnread(activeSpaceId);
  const notices = useMessageNotices((state) => state.value);
  return valid && activeSpaceId ? unreadIn(notices, activeSpaceId, data ?? [], everyone) : 0;
}

export function useChatMentions(activeSpaceId: string, valid = true) {
  const { data } = useSpaceConversationList(activeSpaceId);
  const everyone = useSpaceEveryoneMentions(activeSpaceId);
  const notices = useMessageNotices((state) => state.value);
  return valid && activeSpaceId ? mentionsIn(notices, activeSpaceId, data ?? [], everyone) : 0;
}

/** What is unread in each of these Spaces. */
export function useSpacesUnread(spaceIds: readonly string[]): Map<string, number> {
  const notices = useMessageNotices((state) => state.value);
  return new Map(
    useSpacesConversations(spaceIds).map(({ spaceId, conversations, everyoneUnread }) => [
      spaceId,
      unreadIn(notices, spaceId, conversations, everyoneUnread),
    ]),
  );
}

/** Mention counts in each of these Spaces. */
export function useSpacesMentions(spaceIds: readonly string[]): Map<string, number> {
  const notices = useMessageNotices((state) => state.value);
  return new Map(
    useSpacesConversations(spaceIds).map(({ spaceId, conversations, everyoneMentions }) => [
      spaceId,
      mentionsIn(notices, spaceId, conversations, everyoneMentions),
    ]),
  );
}
