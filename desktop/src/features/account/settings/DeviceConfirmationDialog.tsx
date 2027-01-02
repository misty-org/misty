import { useEffect, useState } from "react";
import { confirmProblems } from "@misty/core/devices/confirmProblems";
import type { DeviceConfirmationRequest } from "@misty/core/devices/deviceTrustTypes";
import { DOMAIN_DEVICE_CONFIRM, deviceConfirmSignPayload } from "@misty/core/devices/signedRecords";
import {
  Badge,
  Button,
  CopyButton,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  PaneLoading,
  Surface,
  Text,
  ToolSuspense,
  lazyTool,
  notify,
} from "@misty-ui/desktop";
import {
  checkBiometricAvailability,
  signDeviceRecordWithBiometrics,
  type BiometricAvailability,
} from "@api/native/agentControl";
import { APIRequestError } from "@api/client/errors";
import { deviceTrustAPI } from "@features/account/api/deviceTrust";
import { useThisDevice } from "@features/account/devices/confirmThisDevice";
import { errorText } from "@shared/lib/format";

const AccountRecoverySection = lazyTool(() =>
  import("./AccountRecoverySection").then((module) => ({
    default: module.AccountRecoverySection,
  })),
);

function formatShortCode(raw: string): string {
  const clean = raw.replace(/[^A-Za-z0-9]/g, "").toUpperCase();
  if (clean.length === 8) return `${clean.slice(0, 4)}-${clean.slice(4)}`;
  return clean;
}

function ConfirmationCode({ code }: { code: string }) {
  const shown = formatShortCode(code);
  return (
    <Surface tone="well" radius="lg" className="flex items-center justify-between gap-3 p-3">
      <div className="grid gap-0.5">
        <Text size="caption" tone="muted">
          Confirmation code
        </Text>
        <Text size="title" weight="semibold" tone="bright" className="tracking-wider">
          {shown}
        </Text>
      </div>
      <CopyButton value={shown} label="Copy confirmation code" />
    </Surface>
  );
}

/** Covers a sign-in for as long as another device of the account has yet to confirm this computer. */
export function ConfirmThisDevice() {
  const waiting = useThisDevice((state) => state.waiting);
  const [lost, setLost] = useState(false);
  if (!waiting) return null;
  return (
    <Dialog open onOpenChange={(open) => !open && waiting.cancel()}>
      <DialogContent size="sm" hideClose>
        <DialogHeader>
          <DialogTitle>Confirm this computer</DialogTitle>
          <DialogDescription>
            Misty now asks for this code on a device where you&apos;re signed in already. On a
            computer it&apos;s in Hub, under Devices. On a phone it&apos;s in Settings, under
            Security.
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <ConfirmationCode code={waiting.code} />
          <PaneLoading inline label="Waiting for your other device" />
          {lost ? (
            <ToolSuspense inline label="Loading account recovery" what="account recovery">
              <AccountRecoverySection signingIn={waiting.accountId} />
            </ToolSuspense>
          ) : null}
        </DialogBody>
        <DialogFooter
          start={
            lost ? null : (
              <Button variant="quiet" onClick={() => setLost(true)}>
                I don&apos;t have my other devices
              </Button>
            )
          }
        >
          <Button variant="quiet" onClick={waiting.cancel}>
            Cancel
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function UnconfirmedDeviceBanner(props: {
  shortCode?: string;
  deviceName?: string;
  onRefresh: () => void;
  onSignOut: () => void;
  refreshing?: boolean;
}) {
  return (
    <Surface
      tone="card"
      edge="hairline"
      state="waiting"
      radius="xl"
      role="region"
      aria-label="Device confirmation required"
      className="grid gap-3 p-4"
    >
      <div className="flex items-center justify-between gap-2">
        <Text size="control" weight="semibold" tone="bright">
          Confirm this device
        </Text>
        <Badge tone="amber">Waiting</Badge>
      </div>
      <Text as="p" size="meta" tone="muted" wrap className="m-0">
        {props.deviceName
          ? `"${props.deviceName}" needs approval from an already trusted device before it can reach your computers, agents or Bots.`
          : "This device needs approval from an already trusted device before it can reach your computers, agents or Bots."}
      </Text>
      {props.shortCode ? <ConfirmationCode code={props.shortCode} /> : null}
      <div className="flex items-center justify-between gap-2">
        <Button variant="quiet" onClick={props.onSignOut}>
          Sign out
        </Button>
        <Button variant="primary" disabled={props.refreshing} onClick={props.onRefresh}>
          Check status
        </Button>
      </div>
    </Surface>
  );
}

export function DeviceConfirmationDialog(props: {
  confirmation: DeviceConfirmationRequest | null;
  accountId: string;
  /** The code, if the person typed it before this opened. */
  typedCode?: string;
  onClose: () => void;
  onResolved: (updated: DeviceConfirmationRequest) => void;
}) {
  const { confirmation, accountId, typedCode = "", onClose, onResolved } = props;
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [biometrics, setBiometrics] = useState<BiometricAvailability | null>(null);

  useEffect(() => {
    if (!confirmation) return;
    setCode(typedCode);
    setError("");
    let active = true;
    void checkBiometricAvailability()
      .then((info) => {
        if (active) setBiometrics(info);
      })
      .catch(() => {
        if (active) setBiometrics(null);
      });
    return () => {
      active = false;
    };
  }, [confirmation, typedCode]);

  const normalized = code.replace(/[^A-Za-z0-9]/g, "").toUpperCase();

  const approve = async () => {
    if (!confirmation || normalized.length !== 8) return;
    setBusy(true);
    setError("");
    try {
      const payloadJson = deviceConfirmSignPayload({
        confirmationId: confirmation.id,
        targetDeviceId: confirmation.target_device_id,
        userPresentJkt: confirmation.user_present_jkt ?? "",
        backgroundJkt: confirmation.background_jkt ?? "",
      });
      const signed = await signDeviceRecordWithBiometrics({
        accountId,
        domain: DOMAIN_DEVICE_CONFIRM,
        payloadJson,
        version: 1,
        reason: `Confirm ${confirmation.target_name || confirmation.target_device_id}`,
        requireBiometric: true,
      });
      const updated = await deviceTrustAPI.confirmDevice(confirmation.id, {
        short_code: normalized,
        signed_note: signed.signature,
      });
      notify({
        message: `${confirmation.target_name || "Device"} is now trusted.`,
      });
      onResolved(updated);
      onClose();
    } catch (reason) {
      const known = reason instanceof APIRequestError && reason.code;
      setError((known && confirmProblems[known]) || errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const refuse = async () => {
    if (!confirmation) return;
    setBusy(true);
    setError("");
    try {
      const updated = await deviceTrustAPI.refuseDevice(confirmation.id);
      notify({
        message: `Refused ${confirmation.target_name || "device"} confirmation.`,
      });
      onResolved(updated);
      onClose();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={Boolean(confirmation)} onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Confirm new device</DialogTitle>
        </DialogHeader>
        {confirmation ? (
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Compare the 8-character code shown on{" "}
              {confirmation.target_name || confirmation.target_device_id} (
              {confirmation.target_platform}) and enter it below to trust this device.
            </Text>
            {biometrics && !biometrics.available && biometrics.reason ? (
              <Text as="p" size="caption" tone="muted" wrap className="m-0">
                {biometrics.reason}
              </Text>
            ) : null}
            <Field label="8-character confirmation code">
              <Input
                value={code}
                placeholder="ABCD-1234"
                autoComplete="off"
                spellCheck={false}
                disabled={busy}
                onChange={(event) => {
                  setCode(event.target.value);
                  setError("");
                }}
              />
            </Field>
            <FieldError message={error} />
          </DialogBody>
        ) : null}
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="danger" disabled={busy} onClick={() => void refuse()}>
            Refuse
          </Button>
          <Button
            variant="primary"
            disabled={busy || normalized.length !== 8}
            onClick={() => void approve()}
          >
            Confirm
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
