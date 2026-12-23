import { ChatRow } from "@misty/ui-native";
import { messageLine, useChats } from "@/model/chat_store";
import type { Message } from "@/model/chat_types";
import { Face } from "./Face";
import { shortTime } from "./time";

/** One message out of its chat, in a list such as what is pinned. */
export function MessageResult({ message, place, onPress }: { message: Message; place?: string; onPress: () => void }) {
  const author = useChats((state) => state.people.find((item) => item.id === message.authorId));
  if (!author) return null;
  return (
    <ChatRow
      face={<Face person={author} />}
      name={place ? `${author.name} in ${place}` : author.name}
      line={messageLine(message)}
      when={shortTime(message.at)}
      onPress={onPress}
    />
  );
}
