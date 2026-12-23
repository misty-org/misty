import { EmptyState, PageHeader } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import type { Pages } from "@/shell/pages";
import { ChatView } from "./ChatView";

/** The replies under one message. */
export function ThreadScreen({ route, navigation }: NativeStackScreenProps<Pages, "Thread">) {
  const root = useChats((state) => state.messages.find((item) => item.id === route.params.id));
  const chat = useChats((state) => state.chats.find((item) => item.id === root?.chatId));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Thread" onBack={navigation.goBack} />
      {root && chat ? (
        <ChatView key={root.id} chat={chat} root={root} messageId={route.params.messageId} />
      ) : (
        <EmptyState title="This thread is gone" />
      )}
    </View>
  );
}
