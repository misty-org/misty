import { Button, ChoiceGroup, Field, Notice, PaneLoading, StepPage, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { QrCode } from "lucide-react-native";
import { useCallback, useEffect, useRef, useState } from "react";
import { Linking, View } from "react-native";
import { useAttempt } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import type { Pages } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { QrScannerError, scanQrCode } from "../../modules/qr_scanner";
import {
  claimPairingCode,
  formatPairingCodeInput,
  parsePairingCode,
  waitForPairingApproval,
  type ClaimedPhonePairing,
  type ManualConfirmationWait,
} from "./phone_pairing";
import { Waiting } from "./Waiting";

type SignInMode = "scan" | "code";

const modeOptions = [
  { value: "scan", label: "Scan QR" },
  { value: "code", label: "Show code" },
] as const;

function formatRemaining(ms: number): string {
  const totalSeconds = Math.max(0, Math.ceil(ms / 1_000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

/** Signs in without a password: scan a signed-in computer's QR code, or show a code to type there. */
export function ComputerSignInScreen({ navigation, route }: NativeStackScreenProps<Pages, "ComputerSignIn">) {
  const signedIn = useAccount((state) => state.signedIn);
  const [mode, setMode] = useState<SignInMode>(route.params?.mode ?? "scan");

  // QR scan / code-claim state.
  const [typedCode, setTypedCode] = useState("");
  const [scanning, setScanning] = useState(false);
  const [claiming, setClaiming] = useState(false);
  const [scanError, setScanError] = useState<string>();
  const [permissionDenied, setPermissionDenied] = useState(false);
  const [claimed, setClaimed] = useState<ClaimedPhonePairing>();
  const [manualConfirm, setManualConfirm] = useState<ManualConfirmationWait>();
  const [nowMs, setNowMs] = useState(() => Date.now());
  const claimAbortRef = useRef<AbortController | null>(null);

  // Manual phone-code-to-desktop state (existing flow preserved).
  const [given, setGiven] = useState<{ code: string; expiresAt: number }>();
  const [over, setOver] = useState(false);
  const { problem, attempt } = useAttempt();

  const startManualCode = useCallback(() => {
    setGiven(undefined);
    setOver(false);
    void attempt(async () => setGiven(await client.startComputerSignIn()));
  }, [attempt]);

  useEffect(() => {
    if (mode !== "code") return;
    startManualCode();
  }, [mode, startManualCode]);

  useEffect(() => {
    if (mode !== "code" || !given) return;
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
  }, [mode, given, signedIn]);

  // Countdown tick while waiting for desktop approval on a claimed QR code.
  useEffect(() => {
    if (!claimed) return;
    setNowMs(Date.now());
    const interval = setInterval(() => setNowMs(Date.now()), 1_000);
    return () => clearInterval(interval);
  }, [claimed]);

  // Wait for desktop approval once a QR code has been claimed.
  useEffect(() => {
    if (!claimed) return;
    const controller = new AbortController();
    claimAbortRef.current = controller;

    waitForPairingApproval(claimed, controller.signal, (info) => {
      if (!controller.signal.aborted) {
        setManualConfirm(info);
      }
    }).then(
      (account) => {
        if (controller.signal.aborted) return;
        setClaimed(undefined);
        setManualConfirm(undefined);
        void signedIn(account);
      },
      (cause: unknown) => {
        if (controller.signal.aborted) return;
        setClaimed(undefined);
        setManualConfirm(undefined);
        setPermissionDenied(false);
        setScanError(
          cause instanceof Error && cause.message
            ? cause.message
            : "This pairing request could not be completed. Scan a new QR code to try again.",
        );
      },
    );

    return () => {
      controller.abort();
      if (claimAbortRef.current === controller) {
        claimAbortRef.current = null;
      }
    };
  }, [claimed, signedIn]);

  const submitPairingCode = useCallback(async (raw: string) => {
    setClaiming(true);
    setScanError(undefined);
    setPermissionDenied(false);
    try {
      const next = await claimPairingCode(raw);
      setTypedCode("");
      setManualConfirm(undefined);
      setClaimed(next);
    } catch (cause: unknown) {
      setScanError(
        cause instanceof Error && cause.message
          ? cause.message
          : "That pairing code couldn't be used. Try again.",
      );
    } finally {
      setClaiming(false);
    }
  }, []);

  const handleScanQr = useCallback(async () => {
    if (scanning || claiming) return;
    setScanning(true);
    setScanError(undefined);
    setPermissionDenied(false);
    try {
      const scanned = await scanQrCode();
      if (!scanned) return;
      await submitPairingCode(scanned);
    } catch (cause: unknown) {
      if (cause instanceof QrScannerError) {
        setPermissionDenied(cause.code === "permission_denied");
        setScanError(cause.message);
      } else {
        setScanError(
          cause instanceof Error && cause.message
            ? cause.message
            : "Couldn't open the camera. Enter or paste the pairing code below.",
        );
      }
    } finally {
      setScanning(false);
    }
  }, [scanning, claiming, submitPairingCode]);

  const cancelClaimWithMessage = useCallback((message?: string) => {
    claimAbortRef.current?.abort();
    setClaimed(undefined);
    setManualConfirm(undefined);
    setPermissionDenied(false);
    setScanError(message);
  }, []);

  if (manualConfirm) {
    return (
      <StepPage
        title={`Confirm this ${phoneWord}`}
        line="Misty asks for this code on a device where you're signed in already. On a computer it's in Hub, under Devices."
        actions={
          <Button
            size="lg"
            variant="quiet"
            label="Cancel"
            onPress={() =>
              cancelClaimWithMessage(`This ${phoneWord} wasn't confirmed, so it isn't signed in.`)
            }
          />
        }
      >
        <View className="gap-6">
          <Text
            selectable
            mono
            tone="bright"
            weight="medium"
            accessibilityLabel={[...manualConfirm.code].join(" ")}
            adjustsFontSizeToFit
            numberOfLines={1}
            className="rounded-xl bg-row-hover py-6 text-center text-[34px] leading-[42px] tracking-[2px]"
          >
            {manualConfirm.code}
          </Text>
          <Waiting text="Misty opens here once you've confirmed it there." />
        </View>
      </StepPage>
    );
  }

  if (claimed) {
    const remaining = formatRemaining(claimed.expiresAt - nowMs);
    return (
      <StepPage
        onBack={() => cancelClaimWithMessage()}
        title="Check the number"
        line="Make sure your computer shows this exact number, then choose Approve there."
        actions={
          <>
            <Button
              size="lg"
              variant="danger"
              label="Numbers don't match"
              onPress={() =>
                cancelClaimWithMessage(
                  "Sign-in cancelled because the numbers didn't match. Reject the request on your computer and scan a new QR code.",
                )
              }
            />
            <Button
              size="lg"
              variant="quiet"
              label="Cancel"
              onPress={() => cancelClaimWithMessage()}
            />
          </>
        }
      >
        <View className="gap-5">
          <View className="items-center rounded-xl bg-row-hover py-7">
            <Text
              selectable
              tone="bright"
              weight="semibold"
              accessibilityLabel={`Verification number ${claimed.digits}`}
              className="text-[48px] leading-[56px] tracking-[6px]"
            >
              {claimed.digits}
            </Text>
          </View>
          <Waiting text="Waiting for approval on your computer." />
          <Text size="meta" tone="muted" className="px-1">
            Expires in {remaining}
          </Text>
        </View>
      </StepPage>
    );
  }

  const parsedManual = parsePairingCode(typedCode);

  if (mode === "code") {
    return (
      <StepPage
        onBack={navigation.goBack}
        title="Sign in with your computer"
        line="On a computer that is signed in to Misty, open Hub, then Devices, and enter this code under Pair phone."
        actions={
          over ? <Button size="lg" variant="primary" label="Get a new code" onPress={startManualCode} /> : undefined
        }
      >
        <ChoiceGroup
          label="Sign-in method"
          value={mode}
          options={modeOptions}
          onChange={(next) => {
            setScanError(undefined);
            setPermissionDenied(false);
            setMode(next);
          }}
        />
        {!given ? (
          <View className="h-40">
            <PaneLoading label="Getting a code" problem={problem} onRetry={startManualCode} />
          </View>
        ) : (
          <View className="gap-6">
            <View className={over ? "opacity-40" : undefined}>
              <Text
                selectable
                mono
                tone="bright"
                weight="medium"
                accessibilityLabel={[...given.code].join(" ")}
                adjustsFontSizeToFit
                numberOfLines={1}
                className="rounded-xl bg-row-hover py-6 text-center text-[34px] leading-[42px] tracking-[2px]"
              >
                {given.code}
              </Text>
            </View>
            {over ? (
              <Text tone="muted" className="px-1">
                This code has ended, or was refused.
              </Text>
            ) : (
              <Waiting text="You're signed in here once you allow it on your computer." />
            )}
          </View>
        )}
      </StepPage>
    );
  }

  return (
    <StepPage
      onBack={navigation.goBack}
      clear={120}
      title="Sign in with your computer"
      line="On a signed-in computer, open Hub, then Devices, and scan the QR code under Pair phone."
      actions={
        <>
          <Button
            size="lg"
            variant="primary"
            icon={QrCode}
            label="Scan QR code"
            busy={scanning}
            disabled={claiming}
            onPress={() => void handleScanQr()}
          />
          <Button
            size="lg"
            variant="secondary"
            label="Continue with code"
            busy={claiming}
            disabled={!parsedManual || scanning}
            onPress={() => void submitPairingCode(typedCode)}
          />
        </>
      }
    >
      <ChoiceGroup
        label="Sign-in method"
        value={mode}
        options={modeOptions}
        onChange={(next) => {
          setScanError(undefined);
          setPermissionDenied(false);
          setMode(next);
        }}
      />
      {scanError ? (
        <Notice
          tone="error"
          message={scanError}
          action={
            permissionDenied
              ? { label: "Open settings", onPress: () => void Linking.openSettings() }
              : undefined
          }
        />
      ) : null}
      <Field
        label="Or enter pairing code"
        placeholder="XXXX-XXXX"
        hint="Paste the pairing link or type the 8-character code shown under the QR code."
        value={typedCode}
        onChangeText={(text) => {
          setTypedCode(formatPairingCodeInput(text));
          setScanError(undefined);
          setPermissionDenied(false);
        }}
        autoCapitalize="characters"
        autoCorrect={false}
        spellCheck={false}
        autoComplete="off"
        returnKeyType="go"
        onSubmitEditing={() => {
          if (parsedManual && !claiming && !scanning) {
            void submitPairingCode(typedCode);
          }
        }}
      />
    </StepPage>
  );
}
