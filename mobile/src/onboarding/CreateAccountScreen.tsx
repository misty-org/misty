import { Button, Field, Notice, PasswordField, StepPage } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useEffect, useRef, useState } from "react";
import { View, type TextInputInstance } from "react-native";
import { GoogleButton, useGoogle } from "@/account/GoogleButton";
import { PasswordRules, rulesRoom } from "@/account/PasswordRules";
import { emailProblem, goodPassword, usernameOf, usernameProblem } from "@/account/rules";
import { useAttempt } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import type { Pages } from "@/shell/pages";

type Left = "username" | "email";

/** Makes an account. Each field says what is wrong once it has been left, not while it is first typed. */
export function CreateAccountScreen({ navigation }: NativeStackScreenProps<Pages, "CreateAccount">) {
  const { signedIn, server } = useAccount();
  const google = useGoogle(server);
  const [waiting, setWaiting] = useState(false);
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [left, setLeft] = useState<Left[]>([]);
  const usernameField = useRef<TextInputInstance>(null);
  const emailField = useRef<TextInputInstance>(null);
  const passwordField = useRef<TextInputInstance>(null);
  const { busy, problem, field, attempt, clear } = useAttempt();
  useEffect(() => {
    if (field) (field === "username" ? usernameField : emailField).current?.focus();
  }, [field]);
  const leave = (field: Left) => setLeft((now) => [...now, field]);
  const ready = !usernameProblem(username) && !emailProblem(email) && goodPassword(password);
  const create = async () => {
    if (!ready) return;
    const address = email.trim();
    await attempt(async () => {
      const result = await client.register({ username: usernameOf(username), email: address, password });
      if (result === "confirm_email") navigation.navigate("CheckEmail", { email: address });
      else await signedIn(result);
    });
  };
  return (
    <StepPage
      onBack={navigation.goBack}
      title="Create your account"
      clear={rulesRoom}
      actions={<Button size="lg" variant="primary" label="Create account" busy={busy} disabled={!ready || waiting} onPress={() => void create()} />}
    >
      <View className="gap-5">
        {problem && !field ? <Notice tone="error" message={problem} /> : null}
        <Field
          autoFocus
          ref={usernameField}
          label="Username"
          hint="What others see you as"
          value={username}
          onChangeText={(text) => {
            setUsername(text);
            clear();
          }}
          onBlur={() => leave("username")}
          error={field === "username" ? problem : username && left.includes("username") ? usernameProblem(username) : undefined}
          autoCapitalize="none"
          autoCorrect={false}
          spellCheck={false}
          autoComplete="off"
          maxLength={30}
          returnKeyType="next"
          onSubmitEditing={() => emailField.current?.focus()}
        />
        <Field
          ref={emailField}
          label="Email"
          value={email}
          onChangeText={(text) => {
            setEmail(text);
            clear();
          }}
          onBlur={() => leave("email")}
          error={field === "email" ? problem : email && left.includes("email") ? emailProblem(email) : undefined}
          keyboardType="email-address"
          autoCapitalize="none"
          autoCorrect={false}
          spellCheck={false}
          autoComplete="email"
          textContentType="username"
          returnKeyType="next"
          onSubmitEditing={() => passwordField.current?.focus()}
        />
        <View className="gap-2.5">
          <PasswordField fresh ref={passwordField} label="Password" value={password} onChangeText={setPassword} returnKeyType="done" onSubmitEditing={() => void create()} />
          <PasswordRules password={password} />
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
      </View>
    </StepPage>
  );
}
