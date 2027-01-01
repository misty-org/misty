import {
  Button,
  ButtonStack,
  Field,
  Notice,
  PasswordField,
  SectionHeading,
  StepPage,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { QrCode } from "lucide-react-native";
import { useRef, useState } from "react";
import { View, type TextInputInstance } from "react-native";
import { OtherAccounts } from "@/features/account/OtherAccounts";
import { emailProblem } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import { mistyCloud, serverName } from "@/state/servers";
import { openAccount } from "@/state/switchAccount";
import type { Pages } from "@/app/shell/pages";

/** Signs in. It is also where someone lands when their session has ended. */
export function SignInScreen({ navigation }: NativeStackScreenProps<Pages, "SignIn">) {
  const { signedIn, stop, account, forget, server, others } = useAccount();
  const [opening, setOpening] = useState<string>();
  const { problem: unopened, attempt: tryOpen } = useAttempt();
  const ended = stop === "expired";
  const [email, setEmail] = useState(ended ? (account?.email ?? "") : "");
  const [password, setPassword] = useState("");
  const emailField = useRef<TextInputInstance>(null);
  const passwordField = useRef<TextInputInstance>(null);
  /** They pressed Sign in with something still missing. */
  const [pressed, setPressed] = useState(false);
  const { busy, problem, attempt, clear } = useAttempt();
  const signIn = () => {
    if (busy) return;
    setPressed(true);
    if (emailProblem(email)) return emailField.current?.focus();
    if (!password) return passwordField.current?.focus();
    const address = email.trim();
    void attempt(async () => {
      const result = await client.signIn(address, password);
      if (result === "second_factor") navigation.navigate("SecondFactor");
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
      // Room under the password for the button that sends it, and for what went wrong.
      clear={problem ? 170 : 120}
      title={ended ? "Sign in again" : "Sign in to Misty"}
      line={
        ended
          ? "Your session ended. Work on your computers isn't affected."
          : server === mistyCloud
            ? undefined
            : `On ${serverName(server)}`
      }
      foot={ended ? undefined : "No account yet? Make one in Misty on your computer."}
    >
      <View className="gap-5">
        <Field
          ref={emailField}
          label="Email"
          error={pressed ? (email.trim() ? emailProblem(email) : "Enter your email") : undefined}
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
          error={
            problem ??
            (pressed && !password && !emailProblem(email) ? "Enter your password" : undefined)
          }
          returnKeyType="go"
          onSubmitEditing={signIn}
        />
        <ButtonStack>
          <Button size="lg" variant="primary" label="Sign in" busy={busy} onPress={signIn} />
          <Button
            variant="quiet"
            className="self-center"
            label="Forgot your password?"
            onPress={leaveFor(() => navigation.navigate("ForgotPassword", { email: email.trim() }))}
          />
        </ButtonStack>
        {ended ? (
          <ButtonStack>
            <Button
              size="lg"
              icon={QrCode}
              label="Scan QR code"
              disabled={busy}
              onPress={leaveFor(() => navigation.navigate("ComputerSignIn", { scan: true }))}
            />
            <Button
              size="lg"
              variant="quiet"
              label="Use another account"
              onPress={leaveFor(() => setTimeout(forget, 100))}
            />
          </ButtonStack>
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
                void tryOpen(() => openAccount(other.id)).then(
                  (worked) => !worked && setOpening(undefined),
                );
              }}
            />
          </View>
        ) : null}
      </View>
    </StepPage>
  );
}
