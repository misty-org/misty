import { EmptyState, PageHeader, PaneLoading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useCallback, useEffect } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { messageOf } from "@/state/spaceMessage";
import { defaultChatId } from "@/state/chatTypes";
import type { Pages } from "@/app/shell/pages";
import { MessageResult } from "./MessageResult";

/** What is pinned in a chat, or the threads in it this person takes part in. */
export function ChatMessagesScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ChatMessages">) {
  const { id, kind } = route.params;
  const { bottom } = useSafeAreaInsets();
  const spaceId = useChats((state) => state.chats.find((item) => item.id === id)?.spaceId);
  const pins = useChats((state) => state.pins[id]);
  const threads = useChats((state) => (spaceId ? state.threads[spaceId] : undefined));
  const { problem, run } = useDoing();
  const load = useCallback(() => {
    if (!spaceId) return;
    const { loadPins, loadThreads } = useChats.getState();
    void run("load", () => (kind === "pinned" ? loadPins(id) : loadThreads(spaceId)));
  }, [id, kind, run, spaceId]);
  useEffect(load, [load]);
  const known = kind === "pinned" ? pins : threads;
  const shown =
    kind === "pinned"
      ? (pins ?? []).map((row) => ({ message: messageOf(row), line: undefined, unread: undefined }))
      : (threads ?? [])
          .filter(({ root }) => (root.conversation_id || defaultChatId(root.space_id)) === id)
          .map(({ root, reply_count: count, unread_count: unread }) => ({
            message: messageOf(root),
            line: `${count} ${count === 1 ? "reply" : "replies"}`,
            unread,
          }));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={kind === "pinned" ? "Pinned messages" : "Threads"}
        onBack={navigation.goBack}
      />
      {!known && spaceId ? (
        <PaneLoading label="Loading" problem={problem} onRetry={load} />
      ) : shown.length ? (
        <ScrollView
          className="flex-1"
          contentContainerStyle={{ paddingVertical: 9, paddingBottom: bottom + 9 }}
        >
          {shown.map(({ message, line, unread }) => (
            <MessageResult
              key={message.id}
              message={message}
              line={line}
              unread={unread}
              onPress={() => {
                if (kind === "threads")
                  navigation.navigate("Thread", { id: message.id, spaceId: message.spaceId });
                else if (message.threadOf)
                  navigation.navigate("Thread", {
                    id: message.threadOf,
                    spaceId: message.spaceId,
                    messageId: message.id,
                  });
                else navigation.popTo("Chat", { id, messageId: message.id });
              }}
            />
          ))}
        </ScrollView>
      ) : (
        <EmptyState title={kind === "pinned" ? "Nothing pinned yet" : "No threads yet"} />
      )}
    </View>
  );
}
