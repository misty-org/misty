import { Icon, Text } from "@misty-ui/mobile";
import { Check, Circle } from "lucide-react-native";
import { View } from "react-native";
import { passwordRules, tooLong } from "./rules";

/** What a form keeps in view under a new password, so these stay over the keyboard. */
export const rulesRoom = 120;

/** What a new password needs, each ticked as it is met. */
export function PasswordRules({ password }: { password: string }) {
  const long = tooLong(password);
  if (long)
    return (
      <Text size="meta" tone="danger" className="px-1">
        {long}
      </Text>
    );
  return (
    <View className="gap-1 px-1">
      {passwordRules.map(({ label, met }) => {
        const done = met(password);
        return (
          <View
            key={label}
            accessible
            accessibilityLabel={`${label}, ${done ? "met" : "not met"}`}
            className="flex-row items-center gap-2"
          >
            <Icon
              icon={done ? Check : Circle}
              size={13}
              color={done ? "state-done" : "cream-muted"}
            />
            <Text size="meta" tone={done ? "default" : "muted"}>
              {label}
            </Text>
          </View>
        );
      })}
    </View>
  );
}
