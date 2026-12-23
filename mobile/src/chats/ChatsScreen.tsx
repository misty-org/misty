import {
  ActionSheet,
  ChatRow,
  ChoiceGroup,
  EmptyState,
  Icon,
  NavGroup,
  NavRow,
  PageTitle,
  useTabBarRoom,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Bell, BellOff, CheckCheck, Hash, Volume2 } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { chatName, isDirect, me, unreadIn, useChats } from "@/model/chat_store";
import type { Chat, Message } from "@/model/chat_types";
import type { PagesNavigation } from "@/shell/pages";
import { ChatFace, Faces } from "./Face";
import { VoiceSheet } from "./VoiceSheet";
import { shortTime } from "./time";

type List = "channels" | "direct";

/** The open Space's channels, and the direct messages in it. */
export function ChatsScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { spaces, spaceId, chats, people, messages, openSpace, read, setMuted } = useChats();
  const [list, setList] = useState<List>("channels");
  const [picking, setPicking] = useState(false);
  const [folded, setFolded] = useState<string[]>([]);
  const [heldId, setHeldId] = useState<string>();
  const [holding, setHolding] = useState(false);
  const [voiceId, setVoiceId] = useState<string>();
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();

  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  const last = useMemo(() => {
    const found = new Map<string, Message>();
    for (const item of messages)
      if (!item.threadOf && !item.draft && item.at >= (found.get(item.chatId)?.at ?? 0)) found.set(item.chatId, item);
    return found;
  }, [messages]);

  const here = chats.filter((item) => item.spaceId === spaceId);
  const channels = here.filter((item) => !isDirect(item));
  const directs = here
    .filter(isDirect)
    .sort((a, b) => (last.get(b.id)?.at ?? Infinity) - (last.get(a.id)?.at ?? Infinity));
  const categories = [...new Set(channels.map((item) => item.category ?? "Channels"))];
  const held = chats.find((item) => item.id === heldId);

  const open = (id: string) => navigation.navigate("Chat", { id });
  const hold = (id: string) => {
    setHeldId(id);
    setHolding(true);
  };

  const channel = (chat: Chat) => {
    if (chat.kind === "voice") {
      // Whoever is speaking comes first, so their ring is never hidden behind the count.
      const inside = people
        .filter((person) => chat.inVoice?.includes(person.id))
        .sort((a, b) => Number(chat.speaking?.includes(b.id)) - Number(chat.speaking?.includes(a.id)));
      const names = inside.map((person) => person.name).join(", ");
      return (
        <NavRow
          key={chat.id}
          mark={<Icon icon={Volume2} color="cream-muted" />}
          label={chat.name}
          hint={inside.length ? `voice channel, ${names}` : "voice channel, empty"}
          end={<Faces people={inside} speaking={chat.speaking} label={names} />}
          onPress={() => setVoiceId(chat.id)}
        />
      );
    }
    return (
      <NavRow
        key={chat.id}
        mark={<Icon icon={Hash} color={chat.unread && !chat.muted ? "cream-bright" : "cream-muted"} />}
        label={chat.name}
        unread={chat.unread}
        muted={chat.muted}
        onPress={() => open(chat.id)}
        onLongPress={() => hold(chat.id)}
      />
    );
  };

  const direct = (chat: Chat) => {
    const message = last.get(chat.id);
    const author = message && (message.authorId === me ? "You" : chat.kind === "group" ? people.find((person) => person.id === message.authorId)?.name.split(" ")[0] : undefined);
    return (
      <ChatRow
        key={chat.id}
        face={<ChatFace chat={chat} people={people} />}
        name={chatName(chat, people)}
        line={message ? `${author ? `${author}: ` : ""}${message.text.replace(/\s+/g, " ")}` : "Nothing said yet"}
        when={message && shortTime(message.at)}
        unread={chat.unread}
        muted={chat.muted}
        onPress={() => open(chat.id)}
        onLongPress={() => hold(chat.id)}
      />
    );
  };

  return (
    <>
      <ScrollView ref={scroller} contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
        <PageTitle title={spaces.find((item) => item.id === spaceId)?.name ?? "Chats"} onPress={() => setPicking(true)} />
        <View className="px-4 pt-2 pb-1">
          <ChoiceGroup
            label="Show"
            value={list}
            onChange={setList}
            options={[
              { value: "channels", label: "Channels", count: list === "direct" ? unreadIn(channels) : 0 },
              { value: "direct", label: "Direct Messages", count: list === "channels" ? unreadIn(directs) : 0 },
            ]}
          />
        </View>
        {list === "channels" ? (
          categories.map((category) => {
            const open = !folded.includes(category);
            const rows = channels.filter((item) => (item.category ?? "Channels") === category);
            return (
              <NavGroup
                key={category}
                title={category}
                open={open}
                onToggle={() => setFolded(open ? [...folded, category] : folded.filter((item) => item !== category))}
              >
                {rows.filter((item) => open || (item.unread && !item.muted)).map(channel)}
              </NavGroup>
            );
          })
        ) : directs.length ? (
          <View className="pt-1">{directs.map(direct)}</View>
        ) : (
          <EmptyState title="No direct messages yet" action={{ label: "New message", onPress: onNew }} />
        )}
      </ScrollView>
      <ActionSheet
        open={picking}
        onClose={() => setPicking(false)}
        label="Spaces"
        rows={spaces.map((space) => {
          const unread = unreadIn(chats.filter((item) => item.spaceId === space.id));
          return {
            label: space.name,
            detail: unread ? `${unread} unread` : undefined,
            selected: space.id === spaceId,
            onPress: () => openSpace(space.id),
          };
        })}
      />
      <ActionSheet
        open={holding}
        onClose={() => setHolding(false)}
        label={held ? chatName(held, people) : "Chat"}
        rows={
          held
            ? [
                ...(held.unread ? [{ label: "Mark as read", icon: CheckCheck, onPress: () => read(held.id) }] : []),
                held.muted
                  ? { label: "Unmute", icon: Bell, onPress: () => setMuted(held.id, false) }
                  : { label: "Mute", icon: BellOff, onPress: () => setMuted(held.id, true) },
              ]
            : []
        }
      />
      <VoiceSheet chat={chats.find((item) => item.id === voiceId)} onClose={() => setVoiceId(undefined)} />
    </>
  );
}
