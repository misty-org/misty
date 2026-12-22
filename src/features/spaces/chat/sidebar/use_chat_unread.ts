import { useSpaceConversationList, useSpaceEveryoneUnread } from "@/features/spaces";
import { useAccountDirectory } from "@/features/spaces/messages";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
export function useChatUnread(account: string, activeSpaceId: string, valid = true) {
  const { data } = useSpaceConversationList(activeSpaceId);
  const general = useSpaceEveryoneUnread(activeSpaceId);
  const notices = useMessageNotices((state) => state.value);
  const { conversations } = useAccountDirectory(account);
  if (!valid) return 0;
  const dmUnread = (conversations ?? []).reduce(
    (n, dm) => n + Math.max(0, dm.last_seq - dm.read_seq),
    0,
  );
  if (activeSpaceId) {
    const generalUnread = noticesMuted(notices, activeSpaceId, "") ? 0 : general;
    const channelUnread = (data ?? []).reduce(
      (total, c) =>
        c.archived_at ||
        c.readable === false ||
        c.kind === "voice" ||
        noticesMuted(notices, activeSpaceId, c.id)
          ? total
          : total + Math.max(0, c.unread_count ?? 0),
      generalUnread,
    );
    return channelUnread + dmUnread;
  }
  return dmUnread;
}
