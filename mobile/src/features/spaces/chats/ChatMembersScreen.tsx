import { peopleWithRole } from "@misty/live/spaces/spaceRights";
import { ChatRow, EmptyState, PageHeader, SectionHeading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useChats } from "@/state/chatStore";
import { useNameColors, useSpace } from "@/state/spaceStore";
import type { Person } from "@/state/chatTypes";
import type { Pages } from "@/app/shell/pages";
import { Face, aboutPerson } from "./Face";
import { PersonSheet } from "./PersonSheet";

/** Who is in a channel or a group, those around now first. */
export function ChatMembersScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ChatMembers">) {
  const { bottom } = useSafeAreaInsets();
  const chat = useChats((state) => state.chats.find((item) => item.id === route.params.id));
  const people = useChats((state) => state.people);
  const [personId, setPersonId] = useState<string>();
  const inside = people.filter((person) => chat?.memberIds.includes(person.id));
  const record = useSpace(chat?.spaceId);
  const colors = useNameColors(chat?.spaceId ?? "");
  // As on the desktop: roles listed apart come first, with whoever is around under the highest one they have.
  const placed = new Set<string>();
  const apart = (record?.roles ?? [])
    .filter((role) => role.hoist && !role.is_default)
    .map((role): [string, Person[]] => {
      const having = new Set(
        peopleWithRole(record?.members, role.id).map((member) => member.user_id),
      );
      const shown = inside.filter(
        (person) =>
          having.has(person.id) && person.presence !== "offline" && !placed.has(person.id),
      );
      for (const person of shown) placed.add(person.id);
      return [role.name, shown];
    });
  const groups: [string, Person[]][] = [
    ...apart,
    ["Online", inside.filter((person) => person.presence !== "offline" && !placed.has(person.id))],
    ["Offline", inside.filter((person) => person.presence === "offline")],
  ];
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Members" onBack={navigation.goBack} />
      {chat ? (
        <ScrollView
          className="flex-1"
          contentContainerStyle={{ paddingTop: 4.5, paddingBottom: bottom + 18 }}
        >
          {groups.map(([title, members]) =>
            members.length ? (
              <View key={title}>
                <SectionHeading title={title} count={members.length} />
                {members.map((person) => (
                  <ChatRow
                    key={person.id}
                    face={<Face person={person} presence />}
                    name={person.name}
                    nameColor={colors.get(person.id)}
                    line={aboutPerson(person, people)}
                    onPress={() => setPersonId(person.id)}
                  />
                ))}
              </View>
            ) : null,
          )}
        </ScrollView>
      ) : (
        <EmptyState title="This chat is gone" />
      )}
      <PersonSheet personId={personId} onClose={() => setPersonId(undefined)} />
    </View>
  );
}
