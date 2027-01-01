import { Button, Notice, StepPage, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { QrCode } from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { problemText } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import type { Pages } from "@/app/shell/pages";

/** Signing in opens the Spaces. A computer the person is signed in on has to say this phone is theirs before it reaches their agents. */
export function ConfirmPhoneScreen({ navigation }: NativeStackScreenProps<Pages, "ConfirmPhone">) {
  const unconfirmed = useAccount((state) => state.unconfirmed);
  const [code, setCode] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const [round, setRound] = useState(0);
  useEffect(() => {
    const leaving = new AbortController();
    client.waitToBeConfirmed(leaving.signal, setCode).catch((error: unknown) => {
      if (leaving.signal.aborted) return;
      setCode(undefined);
      setProblem(problemText(error));
    });
    return () => leaving.abort();
  }, [round]);
  useEffect(() => {
    if (!unconfirmed) navigation.popToTop();
  }, [navigation, unconfirmed]);
  const again = () => {
    setProblem(undefined);
    setRound((count) => count + 1);
  };
  return (
    <StepPage
      onBack={navigation.goBack}
      title="Connect your computer"
      line="On your computer, open Hub, then Devices."
      actions={
        <>
          <Button
            size="lg"
            variant="primary"
            icon={QrCode}
            label="Scan QR code"
            onPress={() => navigation.navigate("ComputerSignIn", { scan: true })}
          />
          <Button
            size="lg"
            variant="quiet"
            label="I don't have my other devices"
            onPress={() => navigation.navigate("Recovery")}
          />
        </>
      }
    >
      {problem ? (
        <Notice tone="error" message={problem} action={{ label: "Try again", onPress: again }} />
      ) : null}
      {code ? (
        <View className="gap-2">
          <Text tone="muted" className="px-1">
            Or enter this code there
          </Text>
          <Text
            selectable
            mono
            tone="bright"
            weight="medium"
            accessibilityLabel={[...code].join(" ")}
            adjustsFontSizeToFit
            numberOfLines={1}
            className="rounded-xl bg-row-hover py-6 text-center text-[34px] leading-[42px] tracking-[2px]"
          >
            {code}
          </Text>
        </View>
      ) : null}
    </StepPage>
  );
}
