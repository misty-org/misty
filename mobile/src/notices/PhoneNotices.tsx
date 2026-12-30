import { noticePlace, sawNotices } from "@misty/work/notices/phone_notices";
import { useNavigation } from "@react-navigation/native";
import { useEffect } from "react";
import { AppState } from "react-native";
import { conversationOf, useChats } from "@/model/chat_store";
import { defaultChatId } from "@/model/chat_types";
import { keepNoticesSaved } from "@/model/notice_store";
import { server } from "@/model/server";
import { goHome } from "@/shell/go_home";
import type { PagesNavigation } from "@/shell/pages";
import { clearAgentNotice, clearChatNotice, clearTaskNotice, onNoticeOpened } from "../../modules/notices";

/** Opens what a tapped notification is about, and takes away the ones that are no longer news. It draws nothing. */
export function PhoneNotices() {
  const navigation = useNavigation<PagesNavigation>();
  useEffect(
    () =>
      onNoticeOpened((notice) => {
        const place = noticePlace(notice);
        if (place && "spaceId" in place) useChats.getState().openSpace(place.spaceId);
        if (place?.kind === "chat") {
          navigation.navigate("Chat", { id: place.conversationId || defaultChatId(place.spaceId) });
        } else if (place?.kind === "conversation") navigation.navigate("Conversation", { id: place.id });
        else if (place?.kind === "task") navigation.navigate("Task", { id: place.id, spaceId: place.spaceId });
        else if (place?.kind === "tasks") goHome(navigation, "tasks");
        else if (place?.kind === "shared_workspace") {
          if (place.chatId) {
            navigation.navigate("SharedChat", {
              spaceId: place.spaceId,
              workspaceId: place.workspaceId,
              id: place.chatId,
            });
          } else {
            navigation.navigate("SharedWorkspace", {
              spaceId: place.spaceId,
              id: place.workspaceId,
            });
          }
        } else if (place?.kind === "artifact") navigation.navigate("File", { id: place.artifactId });
        else if (place?.kind === "security") navigation.navigate("Sessions");
        else if (place) goHome(navigation, "bots");
      }),
    [navigation],
  );
  useEffect(keepNoticesSaved, []);
  useEffect(() => {
    // Agents have one notification and so do tasks, and their tabs show more than those say.
    const seen = () => {
      clearAgentNotice();
      clearTaskNotice();
      void sawNotices(server).catch(() => undefined);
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
