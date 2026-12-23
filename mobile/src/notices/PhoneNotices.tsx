import { noticePlace, sawAgentNotices } from "@misty/work/notices/phone_notices";
import { useNavigation } from "@react-navigation/native";
import { useEffect } from "react";
import { AppState } from "react-native";
import { useChats } from "@/model/chat_store";
import { defaultChatId } from "@/model/chat_types";
import { conversationOf, keepNoticesSaved } from "@/model/notice_store";
import { server } from "@/model/server";
import type { PagesNavigation } from "@/shell/pages";
import { clearAgentNotice, clearChatNotice, onNoticeOpened } from "../../modules/notices";

/** Opens what a tapped notification is about, and takes away the ones that are no longer news. It draws nothing. */
export function PhoneNotices() {
  const navigation = useNavigation<PagesNavigation>();
  useEffect(
    () =>
      onNoticeOpened((notice) => {
        const place = noticePlace(notice);
        if (place?.kind === "chat") {
          useChats.getState().openSpace(place.spaceId);
          navigation.navigate("Chat", { id: place.conversationId || defaultChatId(place.spaceId) });
        } else if (place?.kind === "conversation") navigation.navigate("Conversation", { id: place.id });
        else if (place?.kind === "security") navigation.navigate("Settings");
        else if (place) navigation.popToTop();
      }),
    [navigation],
  );
  useEffect(keepNoticesSaved, []);
  useEffect(() => {
    // Agents have one notification, and the Work tab shows more than it says.
    const seen = () => {
      clearAgentNotice();
      void sawAgentNotices(server).catch(() => undefined);
    };
    if (AppState.currentState === "active") seen();
    const heard = AppState.addEventListener("change", (state) => (state === "active" || state === "background") && seen());
    return () => heard.remove();
  }, []);
  useEffect(
    () =>
      useChats.subscribe(({ chats }, before) => {
        if (chats === before.chats) return;
        const unread = new Set(before.chats.flatMap((chat) => (chat.unread ? [chat.id] : [])));
        for (const chat of chats) if (!chat.unread && unread.has(chat.id)) clearChatNotice(chat.spaceId, conversationOf(chat) || "everyone");
      }),
    [],
  );
  return null;
}
