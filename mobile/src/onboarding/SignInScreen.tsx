import { Button, Field, Notice, PasswordField, SectionHeading, StepPage } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useRef, useState } from "react";
import { View, type TextInputInstance } from "react-native";
import { GoogleButton, useGoogle } from "@/account/GoogleButton";
import { OtherAccounts } from "@/account/OtherAccounts";
import { emailProblem } from "@/account/rules";
import { useAttempt } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import { openAccount } from "@/model/switch_account";
import type { Pages } from "@/shell/pages";

/** Signs in. It is also where someone lands when their session has ended. */
export function SignInScreen({ navigation }: NativeStackScreenProps<Pages, "SignIn">) {
  const { signedIn, stop, account, forget, server, others } = useAccount();
  const google = useGoogle(server);
  const [waiting, setWaiting] = useState(false);
  const [opening, setOpening] = useState<string>();
  const { problem: unopened, attempt: tryOpen } = useAttempt();
  const ended = stop === "expired";
  const [email, setEmail] = useState(ended ? (account?.email ?? "") : "");
  const [password, setPassword] = useState("");
  const passwordField = useRef<TextInputInstance>(null);
  const { busy, problem, attempt, clear } = useAttempt();
  const ready = !emailProblem(email) && Boolean(password);
  const signIn = () => {
    if (!ready) return;
    const address = email.trim();
    void attempt(async () => {
      const result = await client.signIn(address, password);
      if (result === "second_factor") navigation.navigate("SecondFactor");
      else if (result === "confirm_email") navigation.navigate("CheckEmail", { email: address });
      else await signedIn(result);
    });
  };
  // Another way in. The password goes, or iOS offers to save one that didn't work.
  const leaveFor = (go: () => void) => () => {
    setPassword("");
    clear();
    go();
  };
  return (
    <StepPage
      onBack={ended ? undefined : navigation.goBack}
      // Room under the password for the way to a new one, and for what went wrong.
      clear={problem ? 150 : 96}
      title={ended ? "Sign in again" : "Sign in"}
      line={ended ? "Your session ended. Work on your computers isn't affected." : undefined}
      actions={
        <>
          <Button size="lg" variant="primary" label="Sign in" busy={busy} disabled={!ready || waiting} onPress={signIn} />
          <Button size="lg" label="Sign in with your computer" disabled={busy || waiting} onPress={leaveFor(() => navigation.navigate("ComputerSignIn"))} />
        </>
      }
    >
      <View className="gap-5">
        <Field
          autoFocus={!ended}
          label="Email"
          value={email}
          onChangeText={(text) => {
            setEmail(text);
            clear();
          }}
          keyboardType="email-address"
          autoCapitalize="none"
          autoCorrect={false}
          spellCheck={false}
          autoComplete="username"
          textContentType="username"
          returnKeyType="next"
          onSubmitEditing={() => passwordField.current?.focus()}
        />
        <PasswordField
          ref={passwordField}
          label="Password"
          value={password}
          onChangeText={(text) => {
            setPassword(text);
            clear();
          }}
          error={problem}
          returnKeyType="go"
          onSubmitEditing={signIn}
        />
        <View className="flex-row flex-wrap gap-2">
          <Button variant="quiet" className="-ml-1.5" label="Forgot your password?" onPress={leaveFor(() => navigation.navigate("ForgotPassword", { email: email.trim() }))} />
          {ended ? <Button variant="quiet" label="Use another account" onPress={leaveFor(() => setTimeout(forget, 100))} /> : null}
        </View>
        {google ? (
          <GoogleButton
            disabled={busy}
            onBusy={setWaiting}
            act={async (turn) => {
              const result = await client.signInWithGoogle(turn);
              if (result === "second_factor") navigation.navigate("SecondFactor");
              else await signedIn(result);
            }}
          />
        ) : null}
        {ended && others.length ? (
          <View className="-mx-3">
            <SectionHeading title="Switch accounts" />
            {unopened ? <Notice tone="error" className="mx-3 mb-2" message={unopened} /> : null}
            <OtherAccounts
              accounts={others}
              opening={opening}
              onPress={({ account: other }) => {
                setPassword("");
                setOpening(other.id);
                void tryOpen(() => openAccount(other.id)).then((worked) => !worked && setOpening(undefined));
              }}
            />
          </View>
        ) : null}
      </View>
    </StepPage>
  );
}
