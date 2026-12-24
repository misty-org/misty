import { useCallback, useEffect, useState } from "react";
import type {
  AccountRecoveryRequest,
  DevicePlatform,
} from "@misty/work/devices/device_trust_types";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  PaneLoading,
  Surface,
  Text,
  notify,
  useNow,
} from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { deviceTrustAPI, signingInTrustAPI } from "@/features/account/api/device_trust";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { readLocalDeviceKeys } from "@/shared/lib/agent_control_port";
import { desktopOs } from "@/shared/platform/desktop_os";
import { errorText } from "@/shared/lib/format";

function recoveryPlatform(): DevicePlatform {
  const os = desktopOs().toLowerCase();
  if (os === "macos" || os === "windows" || os === "linux" || os === "ios" || os === "android") {
    return os;
  }
  return "macos";
}

function formatRemainingTime(readyAtIso: string, nowMs: number): string {
  const target = Date.parse(readyAtIso);
  if (Number.isNaN(target)) return "24 hours";
  const remainingMs = Math.max(0, target - nowMs);
  if (remainingMs === 0) return "Ready to complete";
  const totalMinutes = Math.ceil(remainingMs / 60_000);
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours === 0) return `${minutes} minute${minutes === 1 ? "" : "s"} left`;
  if (minutes === 0) return `${hours} hour${hours === 1 ? "" : "s"} left`;
  return `${hours}h ${minutes}m left`;
}

export function AccountRecoverySection({
  signingIn,
}: {
  /** The account this computer is being signed in to, before it can use anything else of it. */
  signingIn?: string;
} = {}) {
  const current = useUserStore((state) => state.me?.id || state.accountId || "");
  const accountId = signingIn ?? current;
  const api = signingIn ? signingInTrustAPI : deviceTrustAPI;
  const now = useNow();

  const [requests, setRequests] = useState<AccountRecoveryRequest[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [startOpen, setStartOpen] = useState(false);
  const [backupCode, setBackupCode] = useState("");
  const [deviceName, setDeviceName] = useState("This computer");
  const [dialogError, setDialogError] = useState("");
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const list = await api.listRecoveryRequests();
      setRequests(list);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, [api]);

  useEffect(() => {
    void load();
  }, [load]);

  const waitingRequest = requests.find((item) => item.state === "waiting") ?? null;
  const readyToComplete = waitingRequest ? now >= Date.parse(waitingRequest.ready_at) : false;

  const startRecovery = async () => {
    if (!backupCode.trim()) {
      setDialogError("Enter one of your backup codes.");
      return;
    }
    setBusy(true);
    setDialogError("");
    try {
      const keys = await readLocalDeviceKeys(accountId);
      const created = await api.startRecovery({
        backup_code: backupCode.trim(),
        device_id: keys.device_id,
        name: deviceName.trim() || "This computer",
        platform: recoveryPlatform(),
        user_present_jkt: keys.user_present_jkt,
        user_present_jwk: keys.user_present_jwk,
        background_jkt: keys.background_jkt,
        background_jwk: keys.background_jwk,
      });
      setRequests((prev) => [created, ...prev.filter((item) => item.id !== created.id)]);
      setBackupCode("");
      setStartOpen(false);
      notify({
        message: "24-hour device recovery started. All Bots stay off until re-confirmed.",
      });
    } catch (reason) {
      setDialogError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const cancelRecovery = async (recoveryId: string) => {
    setBusy(true);
    setError("");
    try {
      const updated = await api.cancelRecovery(recoveryId);
      setRequests((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      notify({ message: "Device recovery was canceled." });
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const completeRecovery = async (recoveryId: string) => {
    setBusy(true);
    setError("");
    try {
      const updated = await api.completeRecovery(recoveryId);
      setRequests((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      notify({
        message: "Recovery completed. All Bots remain off until you re-confirm them.",
      });
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  if (loading && requests.length === 0) {
    return <PaneLoading label="Account recovery" inline />;
  }

  return (
    <>
      {waitingRequest ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="xl"
          role="region"
          aria-label="Account recovery countdown"
          className="grid gap-3 p-4"
        >
          <div className="flex items-center justify-between gap-2">
            <Text size="control" weight="semibold" tone="bright">
              24-hour device recovery in progress
            </Text>
            <Badge tone={readyToComplete ? "green" : "amber"}>
              {formatRemainingTime(waitingRequest.ready_at, now)}
            </Badge>
          </div>
          <Text as="p" size="meta" tone="muted" wrap className="m-0">
            Recovering trust onto {waitingRequest.new_device_name || waitingRequest.new_device_id}.
            All Bots stay off until you re-confirm them after recovery completes.
          </Text>
          {error ? <FieldError message={error} /> : null}
          <div className="flex items-center justify-between gap-2">
            <Button
              variant="danger"
              disabled={busy}
              onClick={() => void cancelRecovery(waitingRequest.id)}
            >
              Cancel recovery
            </Button>
            <Button
              variant="primary"
              disabled={busy || !readyToComplete}
              onClick={() => void completeRecovery(waitingRequest.id)}
            >
              Complete recovery
            </Button>
          </div>
        </Surface>
      ) : (
        <Row
          label="Lost last trusted device"
          description="Use a backup code to start a 24-hour recovery wait. All Bots stay off until re-confirmed."
        >
          {error ? <FieldError message={error} /> : null}
          <Button variant="secondary" onClick={() => setStartOpen(true)}>
            Start recovery…
          </Button>
        </Row>
      )}

      <Dialog open={startOpen} onOpenChange={(open) => !busy && setStartOpen(open)}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Start 24-hour device recovery</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Enter a backup code to trust this device after a 24-hour waiting period. Every
              signed-in device will show a countdown banner and can cancel it. All Bots stay off
              until re-confirmed.
            </Text>
            <Field label="Device name">
              <Input
                value={deviceName}
                disabled={busy}
                onChange={(event) => setDeviceName(event.target.value)}
              />
            </Field>
            <Field label="Backup code">
              <Input
                value={backupCode}
                placeholder="AAAA-BBBB-CCCC-DDDD"
                autoComplete="one-time-code"
                disabled={busy}
                onChange={(event) => {
                  setBackupCode(event.target.value);
                  setDialogError("");
                }}
              />
            </Field>
            <FieldError message={dialogError} />
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={busy} onClick={() => setStartOpen(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={busy || !backupCode.trim()}
              onClick={() => void startRecovery()}
            >
              Start 24-hour wait
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
