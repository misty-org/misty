import { OptionRow, Text } from "@misty/ui-native";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";

/** The Spaces a memory file can go to. */
export function SpaceChoices({ value, except, onPick }: { value?: string; except?: string | null; onPick: (spaceId: string) => void }) {
  const spaces = useChats((state) => state.spaces).filter((space) => space.id !== except);
  if (!spaces.length) return <Text tone="muted" className="px-4 py-2">You aren't in another Space yet.</Text>;
  return (
    <View accessibilityRole="radiogroup" accessibilityLabel="Space">
      {spaces.map((space) => <OptionRow key={space.id} label={space.name} selected={space.id === value} onPress={() => onPick(space.id)} />)}
    </View>
  );
}
