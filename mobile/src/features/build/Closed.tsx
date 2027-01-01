import { Button, Text } from "@misty-ui/mobile";
import { View } from "react-native";

/** Stands where the message box is while nothing can be written: why, and what can be done about it. */
export const Closed = ({
  line,
  action,
}: {
  line: string;
  action?: { label: string; busy?: boolean; onPress: () => void };
}) => (
  <View className="mx-3 gap-2.5 rounded-xl bg-row-hover px-3.5 py-3">
    <Text size="meta" tone="muted">
      {line}
    </Text>
    {action ? (
      <Button
        label={action.label}
        busy={action.busy}
        onPress={action.onPress}
        className="self-end"
      />
    ) : null}
  </View>
);
