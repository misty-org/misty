import { EmptyState, PageHeader } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ScrollView, View } from "react-native";
import { useChats } from "@/model/chat_store";
import type { Pages } from "@/shell/pages";
import { MessageResult } from "./MessageResult";

/** What is pinned in a chat, or the messages in it that have threads. */
export function ChatMessagesScreen({ route, navigation }: NativeStackScreenProps<Pages, "ChatMessages">) {
  const { id, kind } = route.params;
  const messages = useChats((state) => state.messages);
  const threads = new Set(messages.flatMap((item) => (item.threadOf && !item.draft ? [item.threadOf] : [])));
  const shown = messages
    .filter((item) => item.chatId === id && (kind === "pinned" ? item.pinned : threads.has(item.id)))
    .sort((a, b) => b.at - a.at);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={kind === "pinned" ? "Pinned messages" : "Threads"} onBack={navigation.goBack} />
      {shown.length ? (
        <ScrollView className="flex-1" contentContainerClassName="py-2">
          {shown.map((message) => (
            <MessageResult
              key={message.id}
              message={message}
              onPress={() => {
                if (kind === "threads") navigation.navigate("Thread", { id: message.id });
                else if (message.threadOf) navigation.navigate("Thread", { id: message.threadOf, messageId: message.id });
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
