import { Button, Field, GroupRow, PaneLoading, PasswordField, RowGroup, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { UsersRound } from "lucide-react-native";
import { useCallback, useState } from "react";
import { View } from "react-native";
import { useAttempt, useLoad } from "@/account/use_attempt";
import { longDate } from "@/account/words";
import { client, useAccount } from "@/model/account_store";
import type { OwnedSpace } from "@/model/account_types";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

const word = "DELETE";

/** Deletes the account. Spaces the person owns come first, since other people are in them. */
export function DeleteAccountScreen({ navigation }: NativeStackScreenProps<Pages, "DeleteAccount">) {
  const forget = useAccount((state) => state.forget);
  const [owned, setOwned] = useState<OwnedSpace[]>();
  const load = useCallback(async () => setOwned(await client.ownedSpaces()), []);
  const { problem, retry } = useLoad(load);
  const [typed, setTyped] = useState("");
  const [password, setPassword] = useState("");
  const { busy, problem: refused, attempt, clear } = useAttempt();
  const ready = typed.trim() === word && Boolean(password);
  const remove = () =>
    void attempt(async () => {
      const goneAt = await client.deleteAccount(password);
      // Emptied before the page goes, or iOS offers to save the password of an account that is gone.
      setTyped("");
      setPassword("");
      await new Promise((resolve) => setTimeout(resolve, 100));
      forget(`Your account will be deleted on ${longDate(goneAt)}.`);
    });
  if (!owned)
    return (
      <SettingsPage title="Delete account" onBack={navigation.goBack}>
        <PaneLoading label="Checking your Spaces" problem={problem} onRetry={retry} />
      </SettingsPage>
    );
  if (owned.length)
    return (
      <SettingsPage title="Delete account" onBack={navigation.goBack}>
        <Text className="px-4">Hand over or delete the Spaces you own first. Other people may still be using them.</Text>
        <RowGroup note="You can do this in the Space's settings, in Misty on your computer.">
          {owned.map((space) => <GroupRow key={space.id} label={space.name} icon={UsersRound} />)}
        </RowGroup>
      </SettingsPage>
    );
  return (
    <SettingsPage
      title="Delete account"
      onBack={navigation.goBack}
      foot={<Button size="lg" variant="danger" label="Delete my account" busy={busy} disabled={!ready} onPress={remove} />}
    >
      <View className="gap-5 px-3">
        <Text className="px-1">Your profile, files and Space memberships are removed after 30 days. You're signed out everywhere right away, and this can't be undone.</Text>
        <Field label={`Type ${word} to confirm`} value={typed} onChangeText={setTyped} autoCapitalize="characters" autoCorrect={false} spellCheck={false} autoComplete="off" />
        <PasswordField
          label="Password"
          value={password}
          onChangeText={(text) => {
            setPassword(text);
            clear();
          }}
          error={refused}
        />
      </View>
    </SettingsPage>
  );
}
