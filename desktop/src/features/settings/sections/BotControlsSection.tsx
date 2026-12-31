import { useCallback, useEffect, useState } from "react";
import { createDeviceTrustApi } from "@misty/work/devices/deviceTrustApi";
import type { AccountBotControls } from "@misty/work/devices/deviceTrustTypes";
import { Button, FieldError, PaneLoading, Stepper, Switch, Text, notify } from "@misty-ui/desktop";
import { readDeviceHeaders } from "@/api/client/deviceHeaders";
import { apiRequest } from "@/api/client/request";
import { readAPIAccountId } from "@/api/client/session";
import { DesktopSettingsRow as Row } from "@/features/settings/components/DesktopSettingsUI";
import { stopAllBotsLocal } from "@/shared/lib/agentControlPort";
import { errorText } from "@/shared/lib/format";

async function settingsDeviceRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  const deviceHeaders = await readDeviceHeaders();
  for (const [key, value] of Object.entries(deviceHeaders)) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

const botControlsAPI = createDeviceTrustApi(settingsDeviceRequest);

export function BotControlsSection() {
  const [controls, setControls] = useState<AccountBotControls | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const next = await botControlsAPI.getBotControls();
      setControls(next);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const update = async (patch: {
    bot_to_bot_enabled?: boolean;
    global_daily_minutes_limit?: number;
  }) => {
    setSaving(true);
    setError("");
    try {
      const next = await botControlsAPI.updateBotControls(patch);
      setControls(next);
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ message: msg, tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const stopAll = async () => {
    setStopping(true);
    setError("");
    try {
      const accountId = readAPIAccountId();
      const [localResult, serverResult] = await Promise.all([
        accountId ? stopAllBotsLocal(accountId) : Promise.resolve({ stoppedRuns: 0 }),
        botControlsAPI.stopAllBots(),
      ]);
      setControls(serverResult);
      notify({
        message:
          localResult.stoppedRuns > 0
            ? `Stopped ${localResult.stoppedRuns} Bot job${localResult.stoppedRuns === 1 ? "" : "s"} on this computer. Every Bot waits until you confirm it again.`
            : "All Bots are stopped. Each waits until you confirm it again.",
      });
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ message: msg, tone: "error" });
    } finally {
      setStopping(false);
    }
  };

  if (loading && !controls) {
    return <PaneLoading label="Bot controls" inline />;
  }

  return (
    <>
      {error ? (
        <Row label="Bot controls unavailable">
          <FieldError message={error} />
          <Button variant="secondary" onClick={() => void load()}>
            Retry
          </Button>
        </Row>
      ) : null}

      <Row
        label="Bot-to-Bot collaboration"
        description="Allow your Bots to exchange structured questions when their cards explicitly permit it."
      >
        <Switch
          aria-label="Bot-to-Bot collaboration"
          checked={Boolean(controls?.bot_to_bot_enabled)}
          disabled={saving || !controls}
          onCheckedChange={(checked) => void update({ bot_to_bot_enabled: checked })}
        />
      </Row>

      <Row
        label="Global daily Bot limit"
        description="Total minutes per day your Bots may run across all devices (0 means unlimited)."
      >
        <Stepper
          label="Global daily Bot limit"
          value={controls?.global_daily_minutes_limit ?? 0}
          min={0}
          max={1440}
          step={15}
          formatValue={(value) => (value === 0 ? "Unlimited" : `${value} min`)}
          disabled={saving || !controls}
          onChange={(value) => void update({ global_daily_minutes_limit: value })}
        />
      </Row>

      <Row
        label="Stop all Bots"
        description={
          controls?.bots_require_reconfirm
            ? "All Bots are paused until you re-confirm them."
            : "Stops every Bot on all your computers at once. Each waits until you confirm it again."
        }
      >
        {controls?.bots_require_reconfirm ? (
          <Text size="caption" tone="muted">
            Re-confirmation required
          </Text>
        ) : null}
        <Button variant="danger" disabled={stopping} onClick={() => void stopAll()}>
          Stop all Bots
        </Button>
      </Row>
    </>
  );
}

export default BotControlsSection;
