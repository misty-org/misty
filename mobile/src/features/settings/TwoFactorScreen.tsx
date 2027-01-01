import {
  Button,
  ButtonPair,
  CodeField,
  ConfirmSheet,
  Field,
  GroupRow,
  Icon,
  Notice,
  Press,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import * as Haptics from "expo-haptics";
import { Check, Copy, KeyRound, Share as ShareIcon, ShieldOff } from "lucide-react-native";
import { useEffect, useState } from "react";
import { Linking, Share, View } from "react-native";
import { ProofField, ProofSheet } from "@/features/account/Proof";
import { useAttempt } from "@/features/account/useAttempt";
import { client, useAccount, useMe } from "@/state/accountStore";
import type { Proof } from "@/state/accountTypes";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** Whether signing in also asks for a code, and the backup codes for when the phone is lost. */
export function TwoFactorScreen({ navigation }: NativeStackScreenProps<Pages, "TwoFactor">) {
  const me = useMe();
  const setAccount = useAccount((state) => state.setAccount);
  const [adding, setAdding] = useState(false);
  const [codes, setCodes] = useState<string[]>();
  const [signedOut, setSignedOut] = useState(0);
  const [offCode, setOffCode] = useState("");
  const [sheet, setSheet] = useState<"codes" | "off">();
  const close = () => setSheet(undefined);
  // A swipe back would lose the codes, or the key halfway through adding it.
  const held = adding || Boolean(codes);
  useEffect(() => navigation.setOptions({ gestureEnabled: !held }), [held, navigation]);

  if (codes)
    return (
      <BackupCodes
        codes={codes}
        signedOut={signedOut}
        onDone={() => {
          setCodes(undefined);
          setSignedOut(0);
        }}
      />
    );
  if (adding)
    return (
      <AddAuthenticator
        onBack={() => setAdding(false)}
        onAdded={(made) => {
          setAdding(false);
          setCodes(made.codes);
          setSignedOut(made.signedOut);
          setAccount({ ...me, twoFactor: true });
        }}
      />
    );
  if (!me.twoFactor)
    return (
      <SettingsPage
        title="Two-factor"
        onBack={navigation.goBack}
        foot={
          <Button
            size="lg"
            variant="primary"
            label="Turn on two-factor"
            onPress={() => setAdding(true)}
          />
        }
      >
        <View className="gap-3 px-4">
          <Text>
            Signing in will ask for a code from your authenticator app as well as your password.
          </Text>
          <Text tone="muted">
            You need an authenticator app, such as Apple Passwords or 1Password. You also get backup
            codes, for when you don't have it.
          </Text>
        </View>
      </SettingsPage>
    );
  return (
    <SettingsPage title="Two-factor" onBack={navigation.goBack}>
      <RowGroup note="Signing in asks for a code from your authenticator app.">
        <GroupRow
          label="Make new backup codes"
          icon={KeyRound}
          acts
          onPress={() => setSheet("codes")}
        />
        <GroupRow
          label="Turn off two-factor"
          icon={ShieldOff}
          danger
          acts
          onPress={() => setSheet("off")}
        />
      </RowGroup>
      <CodeSheet
        open={sheet === "codes"}
        onClose={close}
        title="Make new backup codes?"
        body="The ones you saved before stop working."
        confirm="Make codes"
        onCode={async (code) => {
          const made = await client.newBackupCodes(code);
          setTimeout(() => setCodes(made), 250);
        }}
      />
      <ProofSheet
        danger
        open={sheet === "off"}
        onClose={() => {
          setOffCode("");
          close();
        }}
        title="Turn off two-factor?"
        body={`Signing in will only ask for your ${me.provider === "google" ? "Google account" : "password"}. Your backup codes stop working.`}
        confirm="Turn off"
        ready={offCode.trim().length >= 6}
        onProven={async (proof) => {
          await client.stopTwoFactor(offCode.trim(), proof);
          setOffCode("");
          setAccount({ ...me, twoFactor: false });
        }}
      >
        <AuthenticatorField value={offCode} onChange={setOffCode} />
      </ProofSheet>
    </SettingsPage>
  );
}

function CodeSheet({
  onCode,
  onClose,
  ...sheet
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  body: string;
  confirm: string;
  danger?: boolean;
  onCode: (code: string) => Promise<void>;
}) {
  const [code, setCode] = useState("");
  const close = () => {
    setCode("");
    onClose();
  };
  return (
    <ConfirmSheet
      {...sheet}
      onClose={close}
      disabled={code.trim().length < 6}
      onConfirm={() => onCode(code.trim())}
    >
      <AuthenticatorField autoFocus value={code} onChange={setCode} />
    </ConfirmSheet>
  );
}

function AuthenticatorField({
  value,
  onChange,
  autoFocus,
}: {
  value: string;
  onChange: (code: string) => void;
  autoFocus?: boolean;
}) {
  return (
    <Field
      autoFocus={autoFocus}
      label="Code"
      hint="From your authenticator app, or a backup code"
      value={value}
      onChangeText={onChange}
      autoCapitalize="characters"
      autoCorrect={false}
      spellCheck={false}
      textContentType="oneTimeCode"
      autoComplete="one-time-code"
    />
  );
}

function AddAuthenticator({
  onBack,
  onAdded,
}: {
  onBack: () => void;
  onAdded: (made: { codes: string[]; signedOut: number }) => void;
}) {
  const [secret, setSecret] = useState<{ secret: string; url: string }>();
  const [proof, setProof] = useState<Proof>();
  const [proving, setProving] = useState(false);
  const [code, setCode] = useState("");
  const { busy, problem: refused, attempt, clear } = useAttempt();
  const [missing, setMissing] = useState(false);
  const { provider } = useMe();
  const start = () =>
    void attempt(async () => {
      if (!proof) return;
      setSecret(
        await client.startTwoFactor(proof).catch((reason: unknown) => {
          // Google's proof works once.
          if ("googleToken" in proof) setProof(undefined);
          throw reason;
        }),
      );
      setProof(undefined);
    });
  return (
    <SettingsPage
      title="Turn on two-factor"
      onBack={onBack}
      foot={
        secret ? undefined : (
          <Button
            size="lg"
            variant="primary"
            label="Continue"
            busy={busy}
            disabled={!proof || proving}
            onPress={start}
          />
        )
      }
    >
      {!secret ? (
        <View className="gap-5 px-3">
          <Text className="px-1">
            {provider === "google"
              ? "Show that it’s you before setting up two-factor authentication."
              : "Re-enter your current password before setting up two-factor authentication."}
          </Text>
          <ProofField
            proof={proof}
            onProof={(next) => {
              setProof(next);
              clear();
            }}
            error={refused}
            disabled={busy}
            onBusy={setProving}
            onSubmit={start}
          />
        </View>
      ) : (
        <View className="gap-7 px-3 pt-1">
          <View className="gap-3">
            <Text weight="medium" tone="bright" className="px-1">
              Add Misty to your authenticator app
            </Text>
            <Button
              size="lg"
              variant="primary"
              label="Open in authenticator app"
              onPress={() => void Linking.openURL(secret.url).catch(() => setMissing(true))}
            />
            {missing ? (
              <Text size="meta" tone="danger" className="px-1">
                No authenticator app opened. Copy the key into yours instead.
              </Text>
            ) : null}
            <CopyRow
              label="Copy the key"
              text={secret.secret.replace(/(.{4})(?=.)/g, "$1 ")}
              copied={secret.secret}
            />
          </View>
          <View className="gap-3">
            <Text weight="medium" tone="bright" className="px-1">
              Enter the code it shows
            </Text>
            <CodeField
              label="Code from your authenticator app"
              value={code}
              disabled={busy}
              error={refused}
              onChangeText={(text) => {
                setCode(text);
                clear();
              }}
              onFull={(full) =>
                void attempt(async () => onAdded(await client.confirmTwoFactor(full))).then(
                  (worked) => !worked && setCode(""),
                )
              }
            />
          </View>
        </View>
      )}
    </SettingsPage>
  );
}

/** A value to copy. Its glyph turns into a tick once it has been. */
function CopyRow({ label, text, copied }: { label: string; text: string; copied: string }) {
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const timer = setTimeout(() => setDone(false), 2000);
    return () => clearTimeout(timer);
  }, [done]);
  return (
    <Press
      accessibilityLabel={label}
      wash="rounded-lg bg-row-active"
      className="min-h-11 flex-row items-center gap-3 rounded-lg bg-row-hover px-3 py-2"
      onPress={() => {
        void Clipboard.setStringAsync(copied);
        void Haptics.selectionAsync();
        setDone(true);
      }}
    >
      <Text mono className="min-w-0 flex-1">
        {text}
      </Text>
      <Icon icon={done ? Check : Copy} color={done ? "state-done" : "cream-muted"} />
    </Press>
  );
}

function BackupCodes({
  codes,
  signedOut,
  onDone,
}: {
  codes: string[];
  /** How many other sessions ended, as they never gave a code. */ signedOut: number;
  onDone: () => void;
}) {
  const [saved, setSaved] = useState(false);
  const text = codes.join("\n");
  return (
    <SettingsPage
      title="Backup codes"
      onBack={saved ? onDone : undefined}
      foot={<Button size="lg" variant="primary" label="Done" disabled={!saved} onPress={onDone} />}
    >
      {signedOut ? (
        <Notice
          className="mx-3"
          message={
            signedOut === 1
              ? "1 other session was signed out. It needs your code to sign in again."
              : `${signedOut} other sessions were signed out. They need your code to sign in again.`
          }
        />
      ) : null}
      <Text className="px-4">
        Each code signs you in once if you don't have your authenticator app. They show only once.
      </Text>
      <View
        accessible
        accessibilityLabel={codes.join(", ")}
        className="mx-3 rounded-xl bg-row-hover px-2 py-3"
      >
        {codes.map((code) => (
          <Text key={code} mono size="body" tone="bright" className="py-1 text-center">
            {code}
          </Text>
        ))}
      </View>
      <ButtonPair className="px-3">
        <Button
          size="lg"
          label="Copy"
          icon={Copy}
          onPress={() => void Clipboard.setStringAsync(text).then(() => Haptics.selectionAsync())}
        />
        <Button
          size="lg"
          label="Save or send"
          icon={ShareIcon}
          onPress={() => void Share.share({ message: text })}
        />
      </ButtonPair>
      <RowGroup>
        <SwitchRow label="I saved these codes somewhere safe" on={saved} onChange={setSaved} />
      </RowGroup>
    </SettingsPage>
  );
}
