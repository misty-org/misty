import { Button, Field, Text } from "@misty/ui-native";
import { useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { client } from "@/model/account_store";
import type { GoogleTurn } from "@/model/account_types";
import { takeGoogleCode } from "@/model/google_sign_in";
import { NoAnswer } from "../../modules/session";
import { problemText } from "./use_attempt";

/** Whether the server lets people in with Google. Nothing is offered until it has said so. */
export function useGoogle(server: string) {
  const [offered, setOffered] = useState<string>();
  useEffect(() => {
    let shown = true;
    client.googleAvailable().then(
      (enabled) => shown && enabled && setOffered(server),
      () => undefined,
    );
    return () => void (shown = false);
  }, [server]);
  return offered === server;
}

/** Google's sign-in, over the app. Closing its page says nothing, since the person did that. */
export function GoogleButton({ disabled, onBusy, act }: { disabled?: boolean; onBusy?: (busy: boolean) => void; act: (turn: GoogleTurn) => Promise<unknown> }) {
  const [step, setStep] = useState<"idle" | "going" | "code">("idle");
  const [code, setCode] = useState("");
  const [problem, setProblem] = useState<string>();
  const turn = useRef<AbortController | undefined>(undefined);
  useEffect(() => () => turn.current?.abort(), []);
  const go = async () => {
    const control = new AbortController();
    turn.current = control;
    setStep("going");
    setCode("");
    setProblem(undefined);
    onBusy?.(true);
    try {
      await act({ signal: control.signal, onAwaitingCode: () => setStep("code") });
    } catch (error) {
      if (!(error instanceof NoAnswer && error.why === "aborted")) setProblem(problemText(error));
    }
    setStep("idle");
    onBusy?.(false);
  };
  const finish = () => setProblem(takeGoogleCode(code) ? undefined : "Enter the 10-character code from your browser.");
  return (
    <View className="gap-3">
      {step === "idle" ? (
        <Button size="lg" label="Continue with Google" disabled={disabled} onPress={() => void go()} />
      ) : (
        <>
          {step === "code" ? (
            <>
              <Field
                label="Code from your browser"
                placeholder="ABCDE-FGHJK"
                value={code}
                onChangeText={(text) => {
                  setCode(text);
                  setProblem(undefined);
                }}
                autoCapitalize="characters"
                autoCorrect={false}
                spellCheck={false}
                autoComplete="off"
                returnKeyType="done"
                onSubmitEditing={finish}
                className="font-mono"
              />
              <Button size="lg" variant="primary" label="Finish signing in" disabled={!code.trim()} onPress={finish} />
            </>
          ) : null}
          <Button size="lg" variant="quiet" label="Cancel Google sign-in" onPress={() => turn.current?.abort()} />
        </>
      )}
      {problem ? <Text accessibilityRole="alert" size="meta" tone="danger" className="px-1">{problem}</Text> : null}
    </View>
  );
}
