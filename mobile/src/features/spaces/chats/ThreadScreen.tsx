import { EmptyState, PageHeader, PaneLoading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { View } from "react-native";
import { useLive } from "@/state/live";
import { chatName, useChats, useMessage } from "@/state/chatStore";
import type { Pages } from "@/app/shell/pages";
import { ChatView } from "./ChatView";

/** The replies under one message. */
export function ThreadScreen({ route, navigation }: NativeStackScreenProps<Pages, "Thread">) {
  const { id, spaceId, messageId } = route.params;
  const root = useMessage(spaceId, id);
  const chat = useChats((state) => state.chats.find((item) => item.id === root?.chatId));
  const people = useChats((state) => state.people);
  const offline = useLive((state) => state.state !== "connected");
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Thread"
        line={chat && (chat.kind === "text" ? `#${chat.name}` : chatName(chat, people))}
        onBack={navigation.goBack}
      />
      {root && chat ? (
        <ChatView key={root.id} chat={chat} root={root} messageId={messageId} />
      ) : root === undefined ? (
        <PaneLoading
          label="Opening the thread"
          problem={
            offline ? "Misty can’t be reached. Check your connection and try again." : undefined
          }
          onRetry={() =>
            void useChats
              .getState()
              .find(spaceId, id)
              .catch(() => undefined)
          }
        />
      ) : (
        <EmptyState title="This thread is gone" />
      )}
    </View>
  );
}
