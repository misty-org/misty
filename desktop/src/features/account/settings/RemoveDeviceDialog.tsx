import { useEffect, useState } from "react";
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
  ListRow,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import {
  DOMAIN_BOT_CARD,
  DOMAIN_DEVICE_REVOKE,
  botCardSignPayload,
  deviceRevokeSignPayload,
} from "@misty/work/devices/signed_records";
import {
  recordLocalDeviceRevocation,
  signDeviceRecordWithBiometrics,
} from "@/shared/lib/agent_control_port";
import { deviceTrustAPI, type OwnerBotTrustSummary } from "@/features/account/api/device_trust";
import { errorText } from "@/shared/lib/format";

export interface RemovableDeviceTarget {
  id: string;
  name: string;
  platform: string;
  isCurrent?: boolean;
}

export function RemoveDeviceDialog(props: {
  device: RemovableDeviceTarget | null;
  accountId: string;
  onClose: () => void;
  onRemoved: (deviceId: string) => void;
}) {
  const { device, accountId, onClose, onRemoved } = props;
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [affectedBots, setAffectedBots] = useState<OwnerBotTrustSummary[]>([]);
  const [resignedIds, setResignedIds] = useState<string[]>([]);
  const [step, setStep] = useState<"confirm" | "resign">("confirm");

  useEffect(() => {
    if (!device) return;
    setPassword("");
    setError("");
    setAffectedBots([]);
    setResignedIds([]);
    setStep("confirm");
  }, [device]);

  const removeDevice = async () => {
    if (!device || !password.trim()) return;
    setBusy(true);
    setError("");
    try {
      let signedNote: string | undefined;
      try {
        const signed = await signDeviceRecordWithBiometrics({
          accountId,
          domain: DOMAIN_DEVICE_REVOKE,
          payloadJson: deviceRevokeSignPayload(device.id),
          version: 1,
          reason: `Remove ${device.name || device.id}`,
          requireBiometric: true,
        });
        signedNote = signed.signature;
      } catch {
        signedNote = undefined;
      }

      const result = await deviceTrustAPI.removeDeviceWithResult(device.id, {
        password,
        ...(signedNote ? { signed_note: signedNote } : {}),
      });

      if (accountId) {
        await recordLocalDeviceRevocation({ accountId, deviceId: device.id }).catch(
          () => undefined,
        );
      }

      onRemoved(device.id);

      const affectedIds = result.affected_bot_ids ?? [];
      if (affectedIds.length > 0 && !result.signed_out) {
        const allBots = await deviceTrustAPI.listOwnerBots().catch(() => []);
        const matched = affectedIds.map((botId) => {
          const found = allBots.find((bot) => bot.id === botId);
          return (
            found ?? {
              id: botId,
              name: botId,
              default_device_id: "",
              card_version: 1,
              revision: 1,
            }
          );
        });
        setAffectedBots(matched);
        setStep("resign");
        notify({
          message: `${device.name || "Device"} removed. Re-sign affected Bots to keep them active.`,
        });
      } else {
        notify({ message: `${device.name || "Device"} was removed.` });
        onClose();
      }
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const resignAffectedBots = async () => {
    const remaining = affectedBots.filter((bot) => !resignedIds.includes(bot.id));
    if (remaining.length === 0) {
      onClose();
      return;
    }
    setBusy(true);
    setError("");
    try {
      const completed: string[] = [...resignedIds];
      for (const bot of remaining) {
        const nextVersion = Math.max(1, (bot.card_version || 0) + 1);
        const cardJson = bot.card_json ?? {
          id: bot.id,
          name: bot.name,
          permission_mode: bot.permission_mode ?? "ask",
        };
        const signed = await signDeviceRecordWithBiometrics({
          accountId,
          domain: DOMAIN_BOT_CARD,
          payloadJson: botCardSignPayload(bot.id, nextVersion, cardJson),
          version: nextVersion,
          reason: `Re-sign ${bot.name}`,
          requireBiometric: true,
        });
        await deviceTrustAPI.resignOwnerBot({
          id: bot.id,
          name: bot.name,
          default_device_id: bot.default_device_id,
          card_version: nextVersion,
          card_json: cardJson,
          card_signature: signed.signature,
          signed_by_device_id: signed.signer_device_id,
          requires_reconfirm: false,
          expected_revision: bot.revision,
        });
        completed.push(bot.id);
        setResignedIds([...completed]);
      }
      notify({ message: "Affected Bots were re-signed on this device." });
      onClose();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const pendingBots = affectedBots.filter((bot) => !resignedIds.includes(bot.id));

  return (
    <Dialog open={Boolean(device)} onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>
            {step === "confirm"
              ? `Remove ${device?.name || "this device"}?`
              : "Re-sign affected Bots"}
          </DialogTitle>
        </DialogHeader>
        {step === "confirm" ? (
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Removing this device signs it out, revokes its trust keys, and pauses Bots signed by
              it until you re-sign them on a trusted device.
            </Text>
            <Field label="Current password">
              <Input
                type="password"
                autoComplete="current-password"
                value={password}
                disabled={busy}
                onChange={(event) => {
                  setPassword(event.target.value);
                  setError("");
                }}
              />
            </Field>
            <FieldError message={error} />
          </DialogBody>
        ) : (
          <DialogBody className="grid gap-3">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              These Bots were signed by the removed device and stay paused until you re-sign them
              with this device.
            </Text>
            <Surface tone="well" radius="lg" className="grid gap-1 p-2">
              {affectedBots.map((bot) => {
                const isDone = resignedIds.includes(bot.id);
                return (
                  <ListRow
                    key={bot.id}
                    label={bot.name}
                    trailing={
                      <Badge tone={isDone ? "green" : "amber"}>
                        {isDone ? "Signed" : "Needs signature"}
                      </Badge>
                    }
                  />
                );
              })}
            </Surface>
            <FieldError message={error} />
          </DialogBody>
        )}
        <DialogFooter>
          {step === "confirm" ? (
            <>
              <Button variant="quiet" disabled={busy} onClick={onClose}>
                Cancel
              </Button>
              <Button
                variant="danger"
                disabled={busy || !password.trim()}
                onClick={() => void removeDevice()}
              >
                Remove device
              </Button>
            </>
          ) : (
            <>
              <Button variant="quiet" disabled={busy} onClick={onClose}>
                Close
              </Button>
              <Button
                variant="primary"
                disabled={busy || pendingBots.length === 0}
                onClick={() => void resignAffectedBots()}
              >
                Re-sign Bots
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
