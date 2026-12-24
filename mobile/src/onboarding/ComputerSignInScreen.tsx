import { Button, PaneLoading, StepPage, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { useAttempt } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import type { Pages } from "@/shell/pages";
import { Waiting } from "./Waiting";

/** Signs in without a password: a computer that is already signed in lets this phone in. */
export function ComputerSignInScreen({ navigation }: NativeStackScreenProps<Pages, "ComputerSignIn">) {
  const signedIn = useAccount((state) => state.signedIn);
  const [given, setGiven] = useState<{ code: string; expiresAt: number }>();
  const [over, setOver] = useState(false);
  const { problem, attempt } = useAttempt();
  const start = useCallback(() => {
    setGiven(undefined);
    setOver(false);
    void attempt(async () => setGiven(await client.startComputerSignIn()));
  }, [attempt]);
  useEffect(start, [start]);
  useEffect(() => {
    if (!given) return;
    const leaving = new AbortController();
    const ends = setTimeout(() => {
      // The computer has said yes already, and what is left is to confirm this phone.
      if (useAccount.getState().confirming) return;
      leaving.abort();
      setOver(true);
    }, given.expiresAt - Date.now());
    client.computerSignInApproved(given.code, leaving.signal).then(
      (account) => (leaving.signal.aborted ? undefined : signedIn(account)),
      () => !leaving.signal.aborted && setOver(true),
    );
    return () => {
      clearTimeout(ends);
      leaving.abort();
    };
  }, [given, signedIn]);
  return (
    <StepPage
      onBack={navigation.goBack}
      title="Sign in with your computer"
      line="On a computer that is signed in to Misty, open Settings, then Sessions, and choose Sign in a device. Type this code there."
      actions={over ? <Button size="lg" variant="primary" label="Get a new code" onPress={start} /> : undefined}
    >
      {!given ? (
        <View className="h-40"><PaneLoading label="Getting a code" problem={problem} onRetry={start} /></View>
      ) : (
        <View className="gap-6">
          <View className={over ? "opacity-40" : undefined}>
            <Text selectable mono tone="bright" weight="medium" accessibilityLabel={[...given.code].join(" ")} adjustsFontSizeToFit numberOfLines={1} className="rounded-xl bg-row-hover py-6 text-center text-[34px] leading-[42px] tracking-[2px]">{given.code}</Text>
          </View>
          {over ? <Text tone="muted" className="px-1">This code has ended, or was refused.</Text> : <Waiting text="You're signed in here once you allow it on your computer." />}
        </View>
      )}
    </StepPage>
  );
}
