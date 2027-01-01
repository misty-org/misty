import {
  BottomSheet,
  Button,
  ChatRow,
  CheckMark,
  EmptyState,
  Notice,
  SearchField,
  Text,
} from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { me, useChats } from "@/state/chatStore";
import { openDirect } from "@/state/spaceStore";
import { Face } from "./Face";

/** Picks who to write to in the open Space. More than one makes a group. */
export function NewMessageSheet(props: {
  open: boolean;
  onClose: () => void;
  onOpen: (chatId: string) => void;
}) {
  if (!props.open) return null;
  return <OpenNewMessageSheet {...props} />;
}

function OpenNewMessageSheet({
  open,
  onClose,
  onOpen,
}: {
  open: boolean;
  onClose: () => void;
  onOpen: (chatId: string) => void;
}) {
  const people = useChats((state) => state.people);
  const spaces = useChats((state) => state.spaces);
  const spaceId = useChats((state) => state.spaceId);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setQuery("");
      setPicked([]);
      setProblem(undefined);
    }
  }
  const space = spaces.find((item) => item.id === spaceId);
  const asked = query.trim().toLowerCase();
  const shown = people.filter(
    (person) =>
      person.id !== me &&
      !person.ownerId &&
      space?.memberIds.includes(person.id) &&
      person.name.toLowerCase().includes(asked),
  );
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="New message"
      footer={
        <View className="flex-row gap-2 px-3 pt-2">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} className="flex-1" />
          <Button
            size="lg"
            variant="primary"
            label={picked.length > 1 ? "Start group" : "Message"}
            className="flex-1"
            disabled={!picked.length}
            busy={Boolean(doing)}
            onPress={() =>
              void run("open", async () => {
                const id = await openDirect(picked);
                onClose();
                onOpen(id);
              })
            }
          />
        </View>
      }
    >
      {space ? (
        <SearchField
          label={`Search people in ${space.name}`}
          value={query}
          onChangeText={setQuery}
          className="mx-3 mb-2"
        />
      ) : (
        <EmptyState title="You’re not in a Space yet" />
      )}
      {problem ? <Notice tone="error" message={problem} className="mx-3 mb-2" /> : null}
      {shown.map((person) => {
        const checked = picked.includes(person.id);
        return (
          <ChatRow
            key={person.id}
            accessibilityRole="checkbox"
            accessibilityState={{ checked }}
            face={<Face person={person} presence />}
            name={person.name}
            line={person.line}
            end={<CheckMark checked={checked} />}
            onPress={() =>
              setPicked(checked ? picked.filter((id) => id !== person.id) : [...picked, person.id])
            }
          />
        );
      })}
      {shown.length || !space ? null : (
        <Text tone="muted" className="px-6 pt-8 text-center">
          {asked ? `Nobody matches “${query.trim()}”` : `Nobody else is in ${space.name} yet`}
        </Text>
      )}
    </BottomSheet>
  );
}
