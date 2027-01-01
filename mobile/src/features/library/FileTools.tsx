import { Text } from "@misty-ui/mobile";
import type { ReactNode } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";

/** The room a file leaves at its end, so its last line clears the tools. */
export function useToolsRoom() {
  return Math.max(useSafeAreaInsets().bottom, 9) + 49.5 + 18;
}

/** A file's own tools, floating over it where the app's places float elsewhere. */
export function FileTools({ words, children }: { words?: string; children?: ReactNode }) {
  const { bottom } = useSafeAreaInsets();
  return (
    <View
      pointerEvents="box-none"
      style={{ bottom: Math.max(bottom, 9) }}
      className="absolute inset-x-0 flex-row justify-end px-4"
    >
      <View className="min-h-11 flex-row items-center gap-1.5 rounded-full border-[0.5px] border-charcoal-border-strong bg-charcoal-card px-2">
        {words ? (
          <Text size="meta" tone="muted" className="px-1.5 tabular-nums">
            {words}
          </Text>
        ) : null}
        {children}
      </View>
    </View>
  );
}
