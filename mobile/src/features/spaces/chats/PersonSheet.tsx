import {
  BottomSheet,
  Button,
  ConfirmSheet,
  Text,
  afterSheet,
  presenceNames,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { Ban, CircleOff, MessageCircle } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { client, useAccount } from "@/state/accountStore";
import { me, useChats } from "@/state/chatStore";
import { openDirect } from "@/state/spaceStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { Face, aboutPerson } from "./Face";

/** Someone's profile, opened from their face or their name. */
export function PersonSheet({ personId, onClose }: { personId?: string; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const people = useChats((state) => state.people);
  const blocked = useAccount((state) => state.blocked);
  const [asking, setAsking] = useState(false);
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
  const isBlocked = Boolean(blocked?.some((item) => item.id === person.id));
  const block = async (on: boolean) => {
    await (on ? client.block(person.id) : client.unblock(person.id));
    await useAccount.getState().loadBlocked();
  };
  return (
    <>
      <BottomSheet open={Boolean(personId)} onClose={onClose} label={person.name}>
        <View className="items-center gap-1 px-6 pt-2 pb-4">
          <View className="mb-2">
            <Face person={person} size="xl" presence />
          </View>
          <Text
            size="title"
            tone="bright"
            weight="semibold"
            accessibilityRole="header"
            className="text-center"
          >
            {person.name}
          </Text>
          {about ? (
            <Text tone="muted" className="text-center">
              {about}
            </Text>
          ) : null}
          <Text size="meta" tone="muted">
            {presenceNames[person.presence]}
          </Text>
        </View>
        {problem ? (
          <Text size="meta" tone="danger" className="px-6 pb-3 text-center">
            {problem}
          </Text>
        ) : null}
        {person.id === me || person.ownerId ? null : (
          <View className="gap-2 px-3">
            <Button
              size="lg"
              variant="primary"
              label="Message"
              icon={MessageCircle}
              busy={doing === "message"}
              disabled={Boolean(doing)}
              onPress={() =>
                void run("message", async () => {
                  const id = await openDirect([person.id]);
                  onClose();
                  navigation.push("Chat", { id });
                })
              }
            />
            {isBlocked ? (
              <Button
                size="lg"
                variant="quiet"
                label="Unblock"
                icon={CircleOff}
                busy={doing === "block"}
                disabled={Boolean(doing)}
                onPress={() => void run("block", () => block(false))}
              />
            ) : (
              <Button
                size="lg"
                variant="quiet"
                label="Block"
                icon={Ban}
                disabled={Boolean(doing) || !blocked}
                onPress={() => {
                  onClose();
                  afterSheet(() => setAsking(true));
                }}
              />
            )}
          </View>
        )}
      </BottomSheet>
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title={`Block ${person.name}?`}
        body="They can’t message you directly, and you won’t see what they write. Unblock them in Settings, under Blocked people."
        confirm="Block"
        danger
        onConfirm={() => block(true)}
      />
    </>
  );
}
