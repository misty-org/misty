import { Avatar, Text } from "@misty-ui/mobile";
import { View } from "react-native";

/** Who wrote something, and when. */
export function Byline({ author, words }: { author: string; words?: string }) {
  return (
    <View className="flex-row items-center gap-2">
      <Avatar id={author} name={author || "?"} size="xs" />
      <Text size="meta" tone="bright" weight="medium">
        {author || "unknown"}
      </Text>
      {words ? (
        <Text size="meta" tone="muted" className="shrink">
          {words}
        </Text>
      ) : null}
    </View>
  );
}
