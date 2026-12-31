import { ConfirmSheet, Icon, PasswordField, Text } from "@misty-ui/mobile";
import { Check } from "lucide-react-native";
import { useState, type ReactNode } from "react";
import { View } from "react-native";
import { client, useMe } from "@/model/accountStore";
import type { Proof } from "@/model/accountTypes";
import { GoogleButton } from "./GoogleButton";

type ProofFieldProps = {
  proof?: Proof;
  onProof: (proof?: Proof) => void;
  error?: string;
  disabled?: boolean;
  onBusy?: (busy: boolean) => void;
  onSubmit?: () => void;
};

/** Asks whoever holds the phone to show that the account is theirs: with its password, or with Google when it has none. */
export function ProofField({ proof, onProof, error, disabled, onBusy, onSubmit }: ProofFieldProps) {
  const { provider } = useMe();
  if (provider !== "google")
    return (
      <PasswordField
        label="Password"
        value={proof && "password" in proof ? proof.password : ""}
        onChangeText={(password) => onProof(password ? { password } : undefined)}
        editable={!disabled}
        maxLength={1024}
        error={error}
        returnKeyType="done"
        onSubmitEditing={onSubmit}
      />
    );
  return (
    <View className="gap-2">
      {proof ? (
        <View accessible className="min-h-11 flex-row items-center gap-2 px-1">
          <Icon icon={Check} color="state-done" />
          <Text className="min-w-0 flex-1">Google confirmed it’s you</Text>
        </View>
      ) : (
        <GoogleButton
          disabled={disabled}
          onBusy={onBusy}
          act={async (turn) => onProof(await client.proveWithGoogle(turn))}
        />
      )}
      {error ? (
        <Text accessibilityRole="alert" size="meta" tone="danger" className="px-1">
          {error}
        </Text>
      ) : null}
    </View>
  );
}

/** Asks before something that only the account's owner may do. */
export function ProofSheet({
  open,
  onClose,
  title,
  body,
  confirm,
  danger,
  ready = true,
  children,
  onProven,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  body?: string;
  confirm: string;
  danger?: boolean;
  /** Whether what `children` ask for is filled in. */
  ready?: boolean;
  children?: ReactNode;
  onProven: (proof: Proof) => unknown;
}) {
  const [proof, setProof] = useState<Proof>();
  const [busy, setBusy] = useState(false);
  const { provider } = useMe();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    // What was typed isn't kept, whether it was used or not.
    setProof(undefined);
  }
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={title}
      body={body}
      confirm={confirm}
      danger={danger}
      disabled={!proof || !ready || busy}
      onConfirm={async () => {
        if (!proof) return;
        try {
          await onProven(proof);
        } catch (reason) {
          // Google's proof works once.
          if (provider === "google") setProof(undefined);
          throw reason;
        }
      }}
    >
      {(submit) => (
        <>
          {children}
          {open ? (
            <ProofField proof={proof} onProof={setProof} onBusy={setBusy} onSubmit={submit} />
          ) : null}
        </>
      )}
    </ConfirmSheet>
  );
}
