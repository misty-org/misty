import { Button, Field, GroupRow, PaneLoading, RowGroup, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { UsersRound } from "lucide-react-native";
import { useFocusEffect } from "@react-navigation/native";
import { useCallback, useState } from "react";
import { View } from "react-native";
import { ProofField } from "@/features/account/Proof";
import { useAttempt, useLoad } from "@/features/account/useAttempt";
import { longDate } from "@/features/account/words";
import { client, useAccount } from "@/state/accountStore";
import type { OwnedSpace, Proof } from "@/state/accountTypes";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

const word = "DELETE";

/** Deletes the account. Spaces the person owns come first, since other people are in them. */
export function DeleteAccountScreen({
  navigation,
}: NativeStackScreenProps<Pages, "DeleteAccount">) {
  const forget = useAccount((state) => state.forget);
  const [owned, setOwned] = useState<OwnedSpace[]>();
  const load = useCallback(async () => setOwned(await client.ownedSpaces()), []);
  const { problem, retry } = useLoad(load);
  // Handing one over or deleting it happens on the Space's own pages.
  useFocusEffect(useCallback(() => void load().catch(() => undefined), [load]));
  const [typed, setTyped] = useState("");
  const [proof, setProof] = useState<Proof>();
  const [proving, setProving] = useState(false);
  const { busy, problem: refused, attempt, clear } = useAttempt();
  const ready = typed.trim() === word && Boolean(proof) && !proving;
  const remove = () =>
    void attempt(async () => {
      if (!proof) return;
      const goneAt = await client.deleteAccount(proof).catch((reason: unknown) => {
        // Google's proof works once.
        if ("googleToken" in proof) setProof(undefined);
        throw reason;
      });
      // Emptied before the page goes, or iOS offers to save the password of an account that is gone.
      setTyped("");
      setProof(undefined);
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
        <Text className="px-4">
          Hand over or delete the Spaces you own first. Other people may still be using them.
        </Text>
        <RowGroup note="Make someone else its owner under People, or delete it at the end of its settings.">
          {owned.map((space) => (
            <GroupRow
              key={space.id}
              label={space.name}
              icon={UsersRound}
              onPress={() => navigation.navigate("Space", { id: space.id })}
            />
          ))}
        </RowGroup>
      </SettingsPage>
    );
  return (
    <SettingsPage
      title="Delete account"
      onBack={navigation.goBack}
      foot={
        <Button
          size="lg"
          variant="danger"
          label="Delete my account"
          busy={busy}
          disabled={!ready}
          onPress={remove}
        />
      }
    >
      <View className="gap-5 px-3">
        <Text className="px-1">
          Your profile, files and Space memberships are removed after 30 days. You're signed out
          everywhere right away, and this can't be undone.
        </Text>
        <Field
          label={`Type ${word} to confirm`}
          value={typed}
          onChangeText={setTyped}
          autoCapitalize="characters"
          autoCorrect={false}
          spellCheck={false}
          autoComplete="off"
        />
        <ProofField
          proof={proof}
          onProof={(next) => {
            setProof(next);
            clear();
          }}
          error={refused}
          disabled={busy}
          onBusy={setProving}
        />
      </View>
    </SettingsPage>
  );
}
