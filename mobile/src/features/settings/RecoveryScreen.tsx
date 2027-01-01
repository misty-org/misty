import {
  Badge,
  Button,
  ButtonPair,
  Field,
  Icon,
  Notice,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Clock, ShieldCheck } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import type { Pages } from "@/app/shell/pages";
import { phoneName, phoneWord } from "@/app/shell/thisPhone";
import { SettingsPage } from "./SettingsPage";

function formatRemaining(readyAtIso: string, nowMs: number): string {
  const diffMs = Date.parse(readyAtIso) - nowMs;
  if (!Number.isFinite(diffMs) || diffMs <= 0) return "Ready now";
  const totalMinutes = Math.ceil(diffMs / 60_000);
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours === 0) return `${minutes}m left`;
  return `${hours}h ${minutes}m left`;
}

/**
 * 24-hour Lost-Last-Device Recovery screen:
 * Start recovery with a 2FA backup code, watch the 24-hour waiting period, and complete or cancel it.
 */
export function RecoveryScreen({ navigation }: NativeStackScreenProps<Pages, "Recovery">) {
  const { recoveries, problem, load, startRecovery, completeRecovery, cancelRecovery } =
    useDeviceTrust();
  const { doing, problem: actionProblem, setProblem, run } = useDoing();

  const [backupCode, setBackupCode] = useState("");
  const [deviceName, setDeviceName] = useState(phoneName);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [notice, setNotice] = useState<string>();

  useFocusEffect(
    useCallback(() => {
      void load();
    }, [load]),
  );

  useEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), 30_000);
    return () => clearInterval(timer);
  }, []);

  const waitingRecovery = recoveries.find((item) => item.state === "waiting");
  const isReady = waitingRecovery ? Date.parse(waitingRecovery.ready_at) <= nowMs : false;
  const errorBanner = actionProblem ?? problem;

  return (
    <SettingsPage title="Device recovery" onBack={navigation.goBack}>
      {errorBanner ? (
        <Notice
          tone="error"
          className="mx-3"
          message={errorBanner}
          action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
        />
      ) : null}
      {notice ? (
        <Notice
          className="mx-3"
          message={notice}
          action={{ label: "OK", onPress: () => setNotice(undefined) }}
        />
      ) : null}

      {waitingRecovery ? (
        <View className="mx-3 gap-3 rounded-xl border-[0.5px] border-state-waiting bg-composer p-3.5">
          <View className="flex-row flex-wrap items-center justify-between gap-2">
            <View className="max-w-full shrink flex-row items-center gap-2">
              {isReady ? (
                <Icon icon={ShieldCheck} color="tone-green" />
              ) : (
                <Icon icon={Clock} color="tone-amber" />
              )}
              <Text weight="semibold" tone="bright" className="shrink">
                {waitingRecovery.new_device_name || "Recovery in progress"}
              </Text>
            </View>
            <Badge
              label={formatRemaining(waitingRecovery.ready_at, nowMs)}
              tone={isReady ? "green" : "amber"}
            />
          </View>
          <Text size="meta" tone="muted">
            {isReady
              ? "The 24-hour waiting period has ended. Complete recovery now to confirm this device as your trusted device."
              : `Ready at ${new Date(waitingRecovery.ready_at).toLocaleString()}. Anyone with an existing trusted device can cancel this during the 24-hour hold.`}
          </Text>
          <ButtonPair>
            <Button
              size="lg"
              variant="danger"
              label="Cancel recovery"
              busy={doing === "cancel"}
              disabled={Boolean(doing)}
              onPress={() =>
                void run("cancel", async () => {
                  await cancelRecovery(waitingRecovery.id);
                  setNotice("Recovery request was canceled.");
                })
              }
            />
            <Button
              size="lg"
              variant="primary"
              label="Complete"
              busy={doing === "complete"}
              disabled={!isReady || Boolean(doing)}
              onPress={() =>
                void run("complete", async () => {
                  await completeRecovery(waitingRecovery.id);
                  setNotice(`Recovery completed. This ${phoneWord} is now confirmed.`);
                })
              }
            />
          </ButtonPair>
        </View>
      ) : (
        <View className="gap-4 px-3">
          <SectionHeading title="Lost your last trusted device?" />
          <Text size="meta" tone="muted" className="px-1">
            If you no longer have access to any confirmed computer or phone, enter one of your
            two-factor backup codes to start a 24-hour recovery hold for this {phoneWord}.
          </Text>
          <Field
            label="Backup code"
            placeholder="XXXX-XXXX"
            value={backupCode}
            onChangeText={setBackupCode}
            autoCapitalize="characters"
            autoCorrect={false}
            spellCheck={false}
            className="font-mono"
          />
          <Field
            label={`This ${phoneWord}'s name`}
            value={deviceName}
            onChangeText={setDeviceName}
          />
          <Button
            size="lg"
            variant="primary"
            label="Start 24-hour recovery"
            busy={doing === "start"}
            disabled={!backupCode.trim() || !deviceName.trim() || Boolean(doing)}
            onPress={() =>
              void run("start", async () => {
                await startRecovery(backupCode, deviceName);
                setBackupCode("");
                setNotice(
                  "24-hour recovery started. Come back once the timer finishes to complete it.",
                );
              })
            }
          />
        </View>
      )}
    </SettingsPage>
  );
}
