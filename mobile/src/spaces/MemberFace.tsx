import { Avatar } from "@misty/ui-native";
import { Face } from "@/chats/Face";
import { useChats } from "@/model/chat_store";

/** The face of someone a Space knows by ID, also of someone who isn't in it yet. */
export function MemberFace({ id, name }: { id: string; name: string }) {
  const person = useChats((state) => state.people.find((item) => item.id === id));
  return person ? <Face person={person} size="sm" presence /> : <Avatar id={id} name={name} size="sm" />;
}
