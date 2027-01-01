import { Button, Field, Icon, StepPage } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Mail } from "lucide-react-native";
import { useState } from "react";
import { emailProblem } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { client } from "@/state/accountStore";
import type { Pages } from "@/app/shell/pages";

/** Emails a link to choose a new password. It never says whether the address has an account. */
export function ForgotPasswordScreen({
  navigation,
  route,
}: NativeStackScreenProps<Pages, "ForgotPassword">) {
  const [email, setEmail] = useState(route.params?.email ?? "");
  const [sent, setSent] = useState(false);
  const { busy, problem, attempt, clear } = useAttempt();
  const ready = !emailProblem(email);
  const send = async () => {
    if (ready && (await attempt(() => client.sendReset(email.trim())))) setSent(true);
  };
  if (sent)
    return (
      <StepPage
        icon={<Icon icon={Mail} size={36} color="cream-bright" />}
        title="Check your email"
        line={`If ${email.trim()} has a Misty account, a link to choose a new password is on its way.`}
        actions={
          <Button size="lg" variant="primary" label="Back to sign in" onPress={navigation.goBack} />
        }
      />
    );
  return (
    <StepPage
      onBack={navigation.goBack}
      title="Forgot your password?"
      line="We'll email you a link to choose a new one."
      actions={
        <Button
          size="lg"
          variant="primary"
          label="Send link"
          busy={busy}
          disabled={!ready}
          onPress={() => void send()}
        />
      }
    >
      <Field
        autoFocus
        label="Email"
        value={email}
        onChangeText={(text) => {
          setEmail(text);
          clear();
        }}
        error={problem}
        keyboardType="email-address"
        autoCapitalize="none"
        autoCorrect={false}
        spellCheck={false}
        autoComplete="email"
        textContentType="username"
        returnKeyType="send"
        onSubmitEditing={() => void send()}
      />
    </StepPage>
  );
}
