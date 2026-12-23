import { ChatRow, PageHeader, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useChats } from "@/model/chat_store";
import type { Person } from "@/model/chat_types";
import type { Pages } from "@/shell/pages";
import { Face, aboutPerson } from "./Face";
import { PersonSheet } from "./PersonSheet";

/** Who is in a channel or a group, those around now first. */
export function ChatMembersScreen({ route, navigation }: NativeStackScreenProps<Pages, "ChatMembers">) {
  const { bottom } = useSafeAreaInsets();
  const chat = useChats((state) => state.chats.find((item) => item.id === route.params.id));
  const people = useChats((state) => state.people);
  const [personId, setPersonId] = useState<string>();
  const inside = people.filter((person) => chat?.memberIds.includes(person.id));
  const groups: [string, Person[]][] = [
    ["Online", inside.filter((person) => person.presence !== "offline")],
    ["Offline", inside.filter((person) => person.presence === "offline")],
  ];
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Members" onBack={navigation.goBack} />
      <ScrollView className="flex-1" contentContainerStyle={{ paddingTop: 4.5, paddingBottom: bottom + 18 }}>
        {groups.map(([title, members]) =>
          members.length ? (
            <View key={title}>
              <SectionHeading title={title} count={members.length} />
              {members.map((person) => (
                <ChatRow
                  key={person.id}
                  face={<Face person={person} presence />}
                  name={person.name}
                  line={aboutPerson(person, people)}
                  onPress={() => setPersonId(person.id)}
                />
              ))}
            </View>
          ) : null,
        )}
      </ScrollView>
      <PersonSheet personId={personId} onClose={() => setPersonId(undefined)} />
    </View>
  );
}
