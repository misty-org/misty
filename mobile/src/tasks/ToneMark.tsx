import { TagDot } from "@misty-ui/mobile";
import { View } from "react-native";

/** A label's dot, in the column where a row's icon stands. */
export function ToneMark({ tone }: { tone: number }) {
  return (
    <View className="size-4 items-center justify-center">
      <TagDot color={tone} />
    </View>
  );
}
