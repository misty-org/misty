import { useSpaceConversationList, useSpaceEveryoneUnread } from "@/features/spaces";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
export function useChatUnread(activeSpaceId: string, valid = true) {
  const { data } = useSpaceConversationList(activeSpaceId);
  const general = useSpaceEveryoneUnread(activeSpaceId);
  const notices = useMessageNotices((state) => state.value);
  if (!valid) return 0;
  if (activeSpaceId) {
    const generalUnread = noticesMuted(notices, activeSpaceId, "") ? 0 : general;
    const channelUnread = (data ?? []).reduce(
      (total, c) =>
        c.readable === false || c.kind === "voice" || noticesMuted(notices, activeSpaceId, c.id)
          ? total
          : total + Math.max(0, c.unread_count ?? 0),
      generalUnread,
    );
    return channelUnread;
  }
  return 0;
}
