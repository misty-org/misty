import { Spinner, Text } from "@misty-ui/mobile";
import { View } from "react-native";

/** Says what the page is waiting for, on a page that moves on by itself. */
export function Waiting({ text }: { text: string }) {
  return (
    <View accessible accessibilityLabel={text} className="flex-row items-center gap-2.5 px-1">
      <Spinner label="Waiting" />
      <Text size="meta" tone="muted" className="min-w-0 flex-1">
        {text}
      </Text>
    </View>
  );
}
