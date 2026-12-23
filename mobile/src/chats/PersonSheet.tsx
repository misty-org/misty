import { BottomSheet, Button, Text, presenceNames } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { MessageCircle } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { me, useChats } from "@/model/chat_store";
import type { PagesNavigation } from "@/shell/pages";
import { Face, aboutPerson } from "./Face";

/** Someone's profile, opened from their face or their name. */
export function PersonSheet({ personId, onClose }: { personId?: string; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const people = useChats((state) => state.people);
  const direct = useChats((state) => state.direct);
  // Keeps the last person drawn while the sheet slides away.
  const [shownId, setShownId] = useState(personId);
  if (personId && personId !== shownId) setShownId(personId);
  const person = people.find((item) => item.id === shownId);
  if (!person) return null;
  const about = aboutPerson(person, people);
  return (
    <BottomSheet open={Boolean(personId)} onClose={onClose} label={person.name}>
      <View className="items-center gap-1 px-6 pt-2 pb-4">
        <View className="mb-2"><Face person={person} size="xl" presence /></View>
        <Text size="title" tone="bright" weight="semibold" accessibilityRole="header" className="text-center">{person.name}</Text>
        {about ? <Text tone="muted" className="text-center">{about}</Text> : null}
        <Text size="meta" tone="muted">{presenceNames[person.presence]}</Text>
      </View>
      {person.id === me || person.ownerId ? null : (
        <Button
          size="lg"
          variant="primary"
          label="Message"
          icon={MessageCircle}
          className="mx-3"
          onPress={() => {
            onClose();
            navigation.push("Chat", { id: direct([person.id]) });
          }}
        />
      )}
    </BottomSheet>
  );
}
