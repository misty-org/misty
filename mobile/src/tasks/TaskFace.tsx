import { UnassignedFace } from "@misty/ui-native";
import { Face } from "@/chats/Face";
import { useChats } from "@/model/chat_store";

/** Whoever has a task, or the dashed ring of nobody. */
export function TaskFace({ personId, size = "xs" }: { personId?: string; size?: "xs" | "sm" }) {
  const person = useChats((state) => state.people.find((item) => item.id === personId));
  return person ? <Face person={person} size={size} /> : <UnassignedFace size={size} bare />;
}
