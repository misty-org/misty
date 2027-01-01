import { Button, PasswordField, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useRef, useState } from "react";
import { View, type TextInputInstance } from "react-native";
import { PasswordRules, rulesRoom } from "@/features/account/PasswordRules";
import { goodPassword } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { client } from "@/state/accountStore";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** Changes the password. The eye on the field shows what was typed, so it is asked for once. */
export function PasswordScreen({ navigation }: NativeStackScreenProps<Pages, "Password">) {
  const [now, setNow] = useState("");
  const [next, setNext] = useState("");
  const nextField = useRef<TextInputInstance>(null);
  const { busy, problem, attempt, clear } = useAttempt();
  const ready = Boolean(now) && goodPassword(next);
  const save = async () => {
    if (ready && (await attempt(() => client.changePassword(now, next)))) navigation.goBack();
  };
  return (
    <SettingsPage
      title="Password"
      clear={rulesRoom}
      onBack={navigation.goBack}
      foot={
        <Button
          size="lg"
          variant="primary"
          label="Change password"
          busy={busy}
          disabled={!ready}
          onPress={() => void save()}
        />
      }
    >
      <View className="gap-5 px-3">
        <PasswordField
          autoFocus
          label="Current password"
          value={now}
          onChangeText={(text) => {
            setNow(text);
            clear();
          }}
          error={problem}
          returnKeyType="next"
          onSubmitEditing={() => nextField.current?.focus()}
        />
        <View className="gap-2.5">
          <PasswordField
            fresh
            ref={nextField}
            label="New password"
            value={next}
            onChangeText={setNext}
            returnKeyType="done"
            onSubmitEditing={() => void save()}
          />
          <PasswordRules password={next} />
        </View>
        <Text size="meta" tone="muted" className="px-1">
          Every other device has to sign in again with the new password.
        </Text>
      </View>
    </SettingsPage>
  );
}
