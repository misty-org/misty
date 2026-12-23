import { BottomSheet, Button, Text, presenceNames } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { MessageCircle } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { me, useChats } from "@/model/chat_store";
import { openDirect } from "@/model/space_store";
import type { PagesNavigation } from "@/shell/pages";
import { Face, aboutPerson } from "./Face";

/** Someone's profile, opened from their face or their name. */
export function PersonSheet({ personId, onClose }: { personId?: string; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const people = useChats((state) => state.people);
  const { doing, problem, setProblem, run } = useDoing();
  // Keeps the last person drawn while the sheet slides away.
  const [shownId, setShownId] = useState(personId);
  if (personId && personId !== shownId) {
    setShownId(personId);
    setProblem(undefined);
  }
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
      {problem ? <Text size="meta" tone="danger" className="px-6 pb-3 text-center">{problem}</Text> : null}
      {person.id === me || person.ownerId ? null : (
        <Button
          size="lg"
          variant="primary"
          label="Message"
          icon={MessageCircle}
          className="mx-3"
          busy={Boolean(doing)}
          onPress={() =>
            void run("message", async () => {
              const id = await openDirect([person.id]);
              onClose();
              navigation.push("Chat", { id });
            })
          }
        />
      )}
    </BottomSheet>
  );
}
