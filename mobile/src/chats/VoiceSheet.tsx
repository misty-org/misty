import { BottomSheet, ChatRow, Text } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import type { Chat } from "@/model/chat_types";
import { Face } from "./Face";

/** Who is in a voice channel. The phone can't join a call yet, so it offers no way to. */
export function VoiceSheet({ chat, onClose }: { chat?: Chat; onClose: () => void }) {
  const people = useChats((state) => state.people);
  const [shown, setShown] = useState(chat);
  if (chat && chat !== shown) setShown(chat);
  const here = people.filter((person) => shown?.inVoice?.includes(person.id));
  return (
    <BottomSheet open={Boolean(chat)} onClose={onClose} title={shown?.name}>
      {here.map((person) => (
        <ChatRow
          key={person.id}
          face={<Face person={person} />}
          name={person.name}
          line={shown?.speaking?.includes(person.id) ? "Speaking" : undefined}
        />
      ))}
      {here.length ? null : <Text tone="muted" className="px-6 py-4 text-center">Nobody is here</Text>}
      <View className="px-6 pt-3">
        <Text size="meta" tone="muted" className="text-center">You can't join calls from the phone yet</Text>
      </View>
    </BottomSheet>
  );
}
