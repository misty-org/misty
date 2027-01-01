import { Button, CodeField, Field, StepPage } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { useAttempt } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import type { Pages } from "@/app/shell/pages";

/** The second thing asked for on an account with two-factor on. */
export function SecondFactorScreen({ navigation }: NativeStackScreenProps<Pages, "SecondFactor">) {
  const signedIn = useAccount((state) => state.signedIn);
  const [backup, setBackup] = useState(false);
  const [code, setCode] = useState("");
  const { busy, problem, attempt, clear } = useAttempt();
  const type = (text: string) => {
    setCode(text);
    clear();
  };
  const send = (typed: string) =>
    void attempt(async () => signedIn(await client.secondFactor(typed.trim().toUpperCase()))).then(
      (worked) => !worked && !backup && setCode(""),
    );
  const other = () => {
    setBackup(!backup);
    type("");
  };
  return (
    <StepPage
      onBack={navigation.goBack}
      title={backup ? "Enter a backup code" : "Enter your code"}
      line={
        backup
          ? "One of the codes you saved when you turned on two-factor. Each works once."
          : "Six digits from your authenticator app."
      }
      actions={
        <>
          {backup ? (
            <Button
              size="lg"
              variant="primary"
              label="Sign in"
              busy={busy}
              disabled={code.trim().length < 8}
              onPress={() => send(code)}
            />
          ) : null}
          <Button
            size="lg"
            variant="quiet"
            label={backup ? "Use your authenticator app" : "Use a backup code"}
            disabled={busy}
            onPress={other}
          />
        </>
      }
    >
      {backup ? (
        <Field
          autoFocus
          label="Backup code"
          value={code}
          onChangeText={type}
          error={problem}
          autoCapitalize="characters"
          autoCorrect={false}
          spellCheck={false}
          autoComplete="off"
          onSubmitEditing={() => send(code)}
          className="font-mono"
        />
      ) : (
        <CodeField
          autoFocus
          label="Code from your authenticator app"
          value={code}
          onChangeText={type}
          onFull={send}
          error={problem}
          disabled={busy}
        />
      )}
    </StepPage>
  );
}
