import { ChatRow } from "@misty/ui-native";
import { messageLine, useChats } from "@/model/chat_store";
import type { Message } from "@/model/chat_types";
import { Face, authorOf } from "./Face";
import { shortTime } from "./time";

/** One message out of its chat, in a list such as what is pinned. */
export function MessageResult({ message, line, unread, onPress }: { message: Message; line?: string; unread?: number; onPress: () => void }) {
  const people = useChats((state) => state.people);
  const author = authorOf(message, people);
  return (
    <ChatRow
      face={<Face person={author} />}
      name={author.name}
      line={line ? `${messageLine(message)} · ${line}` : messageLine(message)}
      when={shortTime(message.at)}
      unread={unread}
      onPress={onPress}
    />
  );
}
