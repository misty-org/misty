import { Button, ButtonPair, Icon, Notice, StepPage } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Mail } from "lucide-react-native";
import { useEffect, useState } from "react";
import { Linking } from "react-native";
import { problemText } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import type { Pages } from "@/shell/pages";
import { Waiting } from "./Waiting";

/** Waits for the link in the email to be opened, on this phone or anywhere else, then signs in. */
export function CheckEmailScreen({ navigation, route }: NativeStackScreenProps<Pages, "CheckEmail">) {
  const { email } = route.params;
  const signedIn = useAccount((state) => state.signedIn);
  const [problem, setProblem] = useState<string>();
  const [round, setRound] = useState(0);
  useEffect(() => {
    const leaving = new AbortController();
    client.emailConfirmed(email, leaving.signal).then(
      (account) => (leaving.signal.aborted ? undefined : signedIn(account)),
      (error) => !leaving.signal.aborted && setProblem(problemText(error)),
    );
    return () => leaving.abort();
  }, [email, round, signedIn]);
  const again = () => {
    setProblem(undefined);
    setRound((count) => count + 1);
  };
  return (
    <StepPage
      icon={<Icon icon={Mail} size={36} color="cream-bright" />}
      title="Check your email"
      line={`We sent a link to ${email}. Open it to finish creating your account.`}
      actions={
        <ButtonPair>
          <Button size="lg" variant="quiet" label="Change email" onPress={navigation.goBack} />
          <Button size="lg" variant="primary" label="Open Mail" onPress={() => void Linking.openURL("message://").catch(() => undefined)} />
        </ButtonPair>
      }
    >
      {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: again }} /> : <Waiting text="You're signed in here as soon as it's opened. If it isn't there, look in your spam folder." />}
    </StepPage>
  );
}
