import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef } from "react";
import {
  conversationPath,
  isChatOnScreen,
  peekSpaceConversation,
  spaceChatPath,
  spaceReadEvent,
  spaceRequest,
  useBlockedIds,
  useSpacesStore,
} from "@features/spaces";
import { isPrivateAudience } from "@misty/live/spaces/channelAudience";
import { messagePlainPreview } from "@misty/live/spaces/messageFormat";
import type { AccountNotificationPrefsDTO } from "@misty/live/spaces/messageNotices";
import type { MessageSpan } from "@misty/live/spaces/messageTypes";
import {
  effectiveNoticeLevel,
  isQuietHoursActive,
  noticesMuted,
  provideNotificationPrefsTransport,
  syncAccountNotificationPrefs,
  useMessageNotices,
} from "@shared/lib/messageNotices";
import { hasTauriInternals } from "@shared/platform/tauri";
import { recordNotification } from "@features/settings/notifications";
import { playCallSound } from "@features/spaces/voice";
import { isDoNotDisturb } from "./statusStore";

provideNotificationPrefsTransport({
  load: () => spaceRequest<AccountNotificationPrefsDTO>("/me/notification-prefs"),
  save: (dto) =>
    spaceRequest<AccountNotificationPrefsDTO>("/me/notification-prefs", {
      method: "PUT",
      body: JSON.stringify(dto),
    }),
});

interface MessageLike {
  id?: unknown;
  sender_user_id?: unknown;
  sender_name?: unknown;
  sender_kind?: unknown;
  thread_root_id?: unknown;
  reply_to_message_id?: unknown;
  reply_to_sender_user_id?: unknown;
  silent?: unknown;
  reply_notify?: unknown;
  conversation_audience?: unknown;
  content?: unknown;
}

function lineOf(content: unknown): string {
  if (!Array.isArray(content)) return "";
  return messagePlainPreview(content as MessageSpan[], { hideSpoilers: true });
}

function mentions(content: unknown, userId: string, roleIds: readonly string[]): boolean {
  return (
    Array.isArray(content) &&
    content.some(
      (span: { type?: unknown; user_id?: unknown; role_id?: unknown }) =>
        span.type === "mention" &&
        (span.user_id === userId ||
          (typeof span.role_id === "string" && roleIds.includes(span.role_id))),
    )
  );
}

function myRoleIds(spaceId: string, userId: string): string[] {
  return (
    useSpacesStore.getState().membersBySpace[spaceId]?.find((member) => member.user_id === userId)
      ?.role_ids ?? []
  );
}

const noticedLimit = 500;
const noticed = new Set<string>();

function remember(messageId: string) {
  noticed.add(messageId);
  if (noticed.size <= noticedLimit) return;
  const oldest = noticed.values().next().value;
  if (oldest !== undefined) noticed.delete(oldest);
}

export function MessageNotifier({ accountId }: { accountId: string }) {
  const blockedIds = useBlockedIds();
  const blocked = useRef(blockedIds);
  useEffect(() => {
    blocked.current = blockedIds;
  }, [blockedIds]);
  useEffect(() => {
    if (!accountId) return;
    void syncAccountNotificationPrefs();
    const onRead = (event: Event) => {
      const detail = (
        event as CustomEvent<{
          spaceId?: string;
          event?: { type?: string; payload?: Record<string, unknown> };
        }>
      ).detail;
      const evType = detail?.event?.type;
      if (evType === "read.notification_prefs") {
        void syncAccountNotificationPrefs();
        return;
      }
      if (evType === "read.reminder_fired") {
        const payload = detail?.event?.payload ?? {};
        const reminderId = String(payload.reminder_id ?? "");
        const spaceId = String(payload.space_id ?? detail?.spaceId ?? "");
        const conversationId = String(payload.conversation_id ?? "");
        const messageId = String(payload.message_id ?? "");
        const senderName = String(payload.sender_name ?? "Someone");
        const preview = String(payload.preview ?? "");
        const note = String(payload.note ?? "");
        if (!spaceId || !messageId) return;
        const baseRoute = conversationId
          ? conversationPath(spaceId, { id: conversationId })
          : spaceChatPath(spaceId);
        const route = `${baseRoute}${baseRoute.includes("?") ? "&" : "?"}message=${encodeURIComponent(messageId)}`;
        const body = note ? `${note} — ${preview}` : preview;
        recordNotification({
          dedupeKey: `reminder:${reminderId || messageId}`,
          severity: "needs_action",
          source: "mention",
          title: `Reminder: ${senderName}`,
          body: body || "Saved message reminder",
          route,
          actorName: senderName,
        });
      }
    };
    window.addEventListener(spaceReadEvent, onRead);
    return () => window.removeEventListener(spaceReadEvent, onRead);
  }, [accountId]);
  useEffect(() => {
    if (!hasTauriInternals()) return;
    const onMessage = (event: Event) => {
      const detail = (
        event as CustomEvent<{
          spaceId?: string;
          conversationId?: string;
          event?: { type?: string; payload?: MessageLike & { message_id?: unknown } };
          quiet?: boolean;
        }>
      ).detail;
      const spaceId = detail?.spaceId;
      const message = detail?.event?.payload;
      const type = detail?.event?.type;
      if (!spaceId || !message || detail?.quiet) return;
      if (type !== "message.created" && type !== "message.updated") return;
      const messageId = type === "message.updated" ? message.message_id : message.id;
      if (typeof messageId !== "string" || noticed.has(messageId)) return;
      if (message.sender_user_id === accountId || message.sender_kind === "system") return;
      if (message.silent === true) return;
      if (typeof message.sender_user_id !== "string") return;
      if (blocked.current.has(message.sender_user_id)) return;
      const mentioned = mentions(message.content, accountId, myRoleIds(spaceId, accountId));
      const repliedToMe =
        type === "message.created" &&
        message.reply_notify !== false &&
        typeof message.reply_to_sender_user_id === "string" &&
        message.reply_to_sender_user_id === accountId;
      if (type === "message.updated" && !mentioned) return;
      if (isDoNotDisturb()) return;
      const prefs = useMessageNotices.getState().value;
      if (prefs.quietHours && isQuietHoursActive(prefs.quietHours)) return;
      const conversationId = detail.conversationId ?? "";
      const cachedConversation = conversationId
        ? peekSpaceConversation(spaceId, conversationId)
        : undefined;
      if (cachedConversation && cachedConversation.joined === false) return;
      const isDirectOrGroup =
        message.conversation_audience === "direct" ||
        message.conversation_audience === "group" ||
        Boolean(cachedConversation && isPrivateAudience(cachedConversation));
      const categoryId = cachedConversation?.category_id ?? null;
      const muted = noticesMuted(prefs, spaceId, conversationId, { categoryId });
      const level = effectiveNoticeLevel(prefs, { spaceId, conversationId, categoryId });
      const aimed = mentioned || repliedToMe || isDirectOrGroup;
      const sender = String(message.sender_name ?? "").trim() || "Someone";
      if (level === "off") return;
      if (level === "mentions" && !aimed) return;
      if (muted && !mentioned && !repliedToMe) return;
      const space = useSpacesStore.getState().spaces.find((item) => item.id === spaceId);
      const title = space ? `${sender} in ${space.name}` : sender;
      const route = conversationId
        ? conversationPath(spaceId, { id: conversationId })
        : spaceChatPath(spaceId);
      if (isChatOnScreen(spaceId, conversationId)) return;
      remember(messageId);
      const bodyText = lineOf(message.content);
      if (mentioned || repliedToMe) {
        const noticeTitle = mentioned
          ? space
            ? `${sender} mentioned you in ${space.name}`
            : `${sender} mentioned you`
          : space
            ? `${sender} replied to you in ${space.name}`
            : `${sender} replied to you`;
        recordNotification({
          dedupeKey: `chat-mention:${messageId}`,
          severity: "needs_action",
          source: "mention",
          title: noticeTitle,
          body: bodyText,
          route,
          actorName: sender,
          playSound: false,
        });
      }
      if (prefs.sound) playCallSound("message");
      if (document.hasFocus()) return;
      void invoke("chat_message_notify", {
        messageId,
        title,
        body: bodyText,
        route,
      }).catch(() => undefined);
    };
    window.addEventListener("misty:space-message-event", onMessage);
    return () => window.removeEventListener("misty:space-message-event", onMessage);
  }, [accountId]);
  return null;
}
