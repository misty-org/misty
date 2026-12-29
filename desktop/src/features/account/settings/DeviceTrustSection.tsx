import { useCallback, useEffect, useState } from "react";
import { deviceCheckCode } from "@misty/work/devices/check_code";
import type {
  AccountBotControls,
  DeviceConfirmationRequest,
} from "@misty/work/devices/device_trust_types";
import { Badge, Button, FieldError, PaneLoading, Text, notify } from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import {
  deviceTrustAPI,
  isDeviceConfirmationRequiredError,
  type CurrentDeviceConfirmationResponse,
} from "@/features/account/api/device_trust";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import { readTrustedDevices } from "@/features/account/devices/host_remote_control";
import { useHostsStore } from "@/features/account/devices/remote_control";
import { useAuth } from "@/features/account/sessions/auth_state";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { readLocalDeviceKeys, stopAllBotsLocal } from "@/shared/lib/agent_control_port";
import { errorText } from "@/shared/lib/format";
import { DeviceConfirmationDialog, UnconfirmedDeviceBanner } from "./DeviceConfirmationDialog";
import { TrustDeviceDialog } from "./TrustDeviceDialog";
import { RemoveDeviceDialog, type RemovableDeviceTarget } from "./RemoveDeviceDialog";

export function DeviceTrustSection() {
  const { logout } = useAuth();
  const accountId = useUserStore((state) => state.me?.id || state.accountId || "");
  const loadHosts = useHostsStore((state) => state.load);
  const devices = useHostsStore((state) => state.devices);

  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [unconfirmed, setUnconfirmed] = useState<CurrentDeviceConfirmationResponse | null>(null);
  const [confirmations, setConfirmations] = useState<DeviceConfirmationRequest[]>([]);
  const [botControls, setBotControls] = useState<AccountBotControls | null>(null);
  const [reviewing, setReviewing] = useState<DeviceConfirmationRequest | null>(null);
  const [removing, setRemoving] = useState<RemovableDeviceTarget | null>(null);
  const [allowing, setAllowing] = useState<AccountDeviceRow | null>(null);
  const [own, setOwn] = useState<{ id: string; check: string } | null>(null);
  /** Unset where nothing can say whom this computer trusts, such as while its host is off. */
  const [trusted, setTrusted] = useState<Record<string, string>>();
  const [stoppingBots, setStoppingBots] = useState(false);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const current = await deviceTrustAPI.getCurrentConfirmation().catch((reason: unknown) => {
        if (isDeviceConfirmationRequiredError(reason)) {
          return { confirmed: false } as CurrentDeviceConfirmationResponse;
        }
        return { confirmed: true } as CurrentDeviceConfirmationResponse;
      });
      if (!current.confirmed) {
        setUnconfirmed(current);
        setConfirmations([]);
        setBotControls(null);
        return;
      }
      setUnconfirmed(null);
      const [pending, controls] = await Promise.all([
        deviceTrustAPI.listConfirmations().catch((reason: unknown) => {
          if (isDeviceConfirmationRequiredError(reason)) {
            setUnconfirmed({ confirmed: false });
            return [] as DeviceConfirmationRequest[];
          }
          throw reason;
        }),
        deviceTrustAPI.getBotControls().catch(() => null),
      ]);
      setConfirmations(pending.filter((item) => item.state === "pending"));
      setBotControls(controls);
    } catch (reason) {
      if (isDeviceConfirmationRequiredError(reason)) {
        setUnconfirmed({ confirmed: false });
      } else {
        setError(errorText(reason));
      }
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const readTrusted = useCallback(
    () => readTrustedDevices().then(setTrusted, () => setTrusted(undefined)),
    [],
  );
  useEffect(() => {
    void readTrusted();
    if (!accountId) return;
    void readLocalDeviceKeys(accountId).then(
      (keys) =>
        setOwn({
          id: keys.deviceId,
          check: deviceCheckCode(keys.userPresentJkt, keys.backgroundJkt),
        }),
      () => setOwn(null),
    );
  }, [accountId, readTrusted]);
  const unknown = (device: AccountDeviceRow) =>
    Boolean(
      trusted &&
      own &&
      device.id !== own.id &&
      device.confirmed_at &&
      !device.revoked_at &&
      device.user_present_jkt &&
      trusted[device.id] !== device.user_present_jkt,
    );

  const handleStopAllBots = async () => {
    setStoppingBots(true);
    setError("");
    try {
      const [localResult, serverResult] = await Promise.all([
        accountId
          ? stopAllBotsLocal(accountId).catch((reason: unknown) => {
              throw new Error(`Local stop failed: ${errorText(reason)}`);
            })
          : Promise.resolve({ stoppedRuns: 0 }),
        deviceTrustAPI.stopAllBots(),
      ]);
      setBotControls(serverResult);
      notify({
        message:
          localResult.stoppedRuns > 0
            ? `Stopped ${localResult.stoppedRuns} Bot job${localResult.stoppedRuns === 1 ? "" : "s"} on this computer. Every Bot waits until you confirm it again.`
            : "All Bots are stopped. Each waits until you confirm it again.",
      });
    } catch (reason) {
      const message = errorText(reason);
      setError(message);
      notify({ message, tone: "error" });
    } finally {
      setStoppingBots(false);
    }
  };

  if (loading && !unconfirmed && confirmations.length === 0 && !botControls) {
    return <PaneLoading label="Device trust" inline />;
  }

  return (
    <>
      {unconfirmed ? (
        <UnconfirmedDeviceBanner
          shortCode={unconfirmed.short_code ?? unconfirmed.confirmation?.short_code}
          deviceName={unconfirmed.confirmation?.target_name}
          refreshing={loading}
          onRefresh={() => void refresh()}
          onSignOut={() => void logout()}
        />
      ) : null}

      {error ? (
        <Row label="Device trust unavailable">
          <FieldError message={error} />
          <Button variant="secondary" onClick={() => void refresh()}>
            Retry
          </Button>
        </Row>
      ) : null}

      {confirmations.map((request) => (
        <Row
          key={request.id}
          label={request.target_name || request.target_device_id}
          description={`Waiting for confirmation on ${request.target_platform}`}
        >
          <Badge tone="amber">Pending</Badge>
          <Button variant="primary" onClick={() => setReviewing(request)}>
            Review
          </Button>
        </Row>
      ))}

      {devices.map((device) => (
        <Row
          key={`trust-${device.id}`}
          label={device.name || device.id}
          description={[
            device.platform,
            device.revoked_at
              ? "Removed"
              : device.confirmed_at === null
                ? "Unconfirmed"
                : unknown(device)
                  ? "Can't control this computer yet"
                  : "Trusted",
          ].join(", ")}
        >
          {unknown(device) ? (
            <Button variant="secondary" onClick={() => setAllowing(device)}>
              Allow…
            </Button>
          ) : null}
          {device.revoked_at ? (
            <Badge tone="red">Removed</Badge>
          ) : (
            <Button
              variant="secondary"
              onClick={() =>
                setRemoving({
                  id: device.id,
                  name: device.name || device.id,
                  platform: device.platform,
                })
              }
            >
              Remove this device
            </Button>
          )}
        </Row>
      ))}

      {own ? (
        <Row
          label="This computer's check code"
          description="Another computer shows the same code when it asks whether this one may control it."
        >
          <Text size="control" tone="bright" className="tracking-wide">
            {own.check}
          </Text>
        </Row>
      ) : null}

      <Row
        label="Stop all Bots"
        description={
          botControls?.bots_require_reconfirm
            ? "All Bots are paused until you re-confirm them."
            : "Stops every Bot on all your computers at once. Each waits until you confirm it again."
        }
      >
        {botControls?.stop_all_bots_at ? (
          <Text size="caption" tone="muted">
            {`Last stopped ${new Date(botControls.stop_all_bots_at).toLocaleString()}`}
          </Text>
        ) : null}
        <Button variant="danger" disabled={stoppingBots} onClick={() => void handleStopAllBots()}>
          Stop all Bots
        </Button>
      </Row>

      <DeviceConfirmationDialog
        confirmation={reviewing}
        accountId={accountId}
        onClose={() => setReviewing(null)}
        onResolved={() => {
          void refresh();
          void loadHosts();
        }}
      />

      <TrustDeviceDialog
        device={allowing}
        onClose={() => setAllowing(null)}
        onTrusted={() => void readTrusted()}
      />

      <RemoveDeviceDialog
        device={removing}
        accountId={accountId}
        onClose={() => setRemoving(null)}
        onRemoved={() => {
          void refresh();
          void loadHosts();
        }}
      />
    </>
  );
}
