import { ActionSheet, EmptyState, Icon, IconButton, PageHeader, presenceNames } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Bell, BellOff, Hash, MessagesSquare, Pin, Users } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { chatName, isDirect, othersIn, useChats } from "@/model/chat_store";
import type { Pages } from "@/shell/pages";
import { ChatView } from "./ChatView";
import { ChatFace } from "./Face";

/** A channel, a direct chat or a group. */
export function ChatScreen({ route, navigation }: NativeStackScreenProps<Pages, "Chat">) {
  const chat = useChats((state) => state.chats.find((item) => item.id === route.params.id));
  const people = useChats((state) => state.people);
  const setMuted = useChats((state) => state.setMuted);
  const [asking, setAsking] = useState(false);
  if (!chat)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Chat" onBack={navigation.goBack} />
        <EmptyState title="This chat is gone" />
      </View>
    );
  const { id, muted } = chat;
  const other = chat.kind === "direct" ? othersIn(chat, people)[0] : undefined;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={chatName(chat, people)}
        line={other && (other.line ?? presenceNames[other.presence])}
        leading={isDirect(chat) ? <ChatFace chat={chat} people={people} size="sm" /> : <Icon icon={Hash} color="cream-muted" />}
        onBack={navigation.goBack}
        actions={
          // The same order as the desktop's channel bar.
          <View className="flex-row">
            <IconButton label="Threads" icon={MessagesSquare} onPress={() => navigation.navigate("ChatMessages", { id, kind: "threads" })} />
            <IconButton label={muted ? "Notifications, muted" : "Notifications"} icon={muted ? BellOff : Bell} onPress={() => setAsking(true)} />
            <IconButton label="Pinned messages" icon={Pin} onPress={() => navigation.navigate("ChatMessages", { id, kind: "pinned" })} />
            {other ? null : <IconButton label="Members" icon={Users} onPress={() => navigation.navigate("ChatMembers", { id })} />}
          </View>
        }
      />
      <ChatView key={id} chat={chat} messageId={route.params.messageId} />
      <ActionSheet
        open={asking}
        onClose={() => setAsking(false)}
        label="Notifications"
        rows={[
          { label: "All messages", icon: Bell, selected: !muted, onPress: () => setMuted(id, false) },
          { label: "Muted", icon: BellOff, selected: Boolean(muted), onPress: () => setMuted(id, true) },
        ]}
      />
    </View>
  );
}
