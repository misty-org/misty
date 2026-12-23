import { useThemeColor } from "@misty/ui-native";
import { TextInput, View } from "react-native";

export type Rewriting = { title: string; description: string; at: "title" | "description" };

/** The title and description as fields, saved together from the foot of the page. */
export function Rewriter({ value, onChange }: { value: Rewriting; onChange: (value: Rewriting) => void }) {
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");
  return (
    <View className="px-4 pb-2">
      <TextInput
        multiline
        submitBehavior="blurAndSubmit"
        scrollEnabled={false}
        autoFocus={value.at === "title"}
        value={value.title}
        onChangeText={(title) => onChange({ ...value, title })}
        placeholder="Task title"
        accessibilityLabel="Task title"
        placeholderTextColor={muted}
        selectionColor={bright}
        maxLength={240}
        className="font-sans text-[20px] font-semibold text-cream-bright"
      />
      <TextInput
        multiline
        scrollEnabled={false}
        autoFocus={value.at === "description"}
        value={value.description}
        onChangeText={(description) => onChange({ ...value, description })}
        placeholder="Add description…"
        accessibilityLabel="Description"
        placeholderTextColor={muted}
        selectionColor={bright}
        className="mt-3 min-h-24 font-sans text-[16px] text-cream"
      />
    </View>
  );
}
