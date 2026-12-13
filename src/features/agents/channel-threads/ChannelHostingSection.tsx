import { useEffect, useState } from "react";
import { Field, OptionSelect, Switch, Text, notify } from "@misty/ui";
import { isMobileApp } from "@/shared/platform/mobile";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import {
  channelHostingAPI,
  deviceDisplayLabel,
  useChannelDevicesStore,
  type HostingMode,
} from "./channel_hosting";
import { stopHostedRunsForChannel } from "./thread_runner";

export function ChannelHostingSection({
  spaceId,
  channelId,
  canManage,
}: {
  spaceId: string;
  channelId: string;
  canManage: boolean;
}) {
  const result = useChannelDevicesStore((state) => state.byChannel[channelId]);
  const load = useChannelDevicesStore((state) => state.load);
  const setResult = useChannelDevicesStore((state) => state.setResult);
  const [ownDeviceId, setOwnDeviceId] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    void load(spaceId, channelId).catch(() => undefined);
    if (!isMobileApp()) {
      void thisComputerDeviceId()
        .then(setOwnDeviceId)
        .catch(() => setOwnDeviceId(null));
    }
  }, [spaceId, channelId, load]);

  if (!result) return null;

  const ownDevice = ownDeviceId
    ? result.devices.find((d) => d.id === ownDeviceId && d.is_own)
    : result.devices.find((d) => d.is_own);
  const takeRuns = ownDevice?.take_runs ?? false;
  const hostingMode: HostingMode = ownDevice?.hosting_mode ?? "supervised";
  const hostableDevices = result.devices.filter((d) => d.take_runs);

  const updateHosting = async (nextTakeRuns: boolean, nextMode: HostingMode) => {
    setSaving(true);
    try {
      if (!nextTakeRuns) stopHostedRunsForChannel(channelId);
      const updated = await channelHostingAPI.setHosting(spaceId, channelId, {
        ...(ownDeviceId ? { device_id: ownDeviceId } : {}),
        take_runs: nextTakeRuns,
        hosting_mode: nextMode,
      });
      setResult(channelId, updated);
    } catch {
      notify({ message: "Couldn't update hosting for this channel.", tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const updateDefaultDevice = async (deviceId: string) => {
    setSaving(true);
    try {
      const updated = await channelHostingAPI.setDefaultDevice(spaceId, channelId, deviceId);
      setResult(channelId, updated);
    } catch {
      notify({ message: "Couldn't update the default device.", tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="flex flex-col gap-3 border-t border-border/60 pt-3">
      {!isMobileApp() ? (
        <>
          <div className="flex items-center justify-between gap-3">
            <div className="min-w-0 flex flex-col">
              <Text size="control" weight="medium">
                Take runs
              </Text>
              <Text size="meta" tone="muted" wrap>
                Allow other members to run this channel on this computer
              </Text>
            </div>
            <Switch
              checked={takeRuns}
              disabled={saving}
              onCheckedChange={(checked) => void updateHosting(checked, hostingMode)}
            />
          </div>
          {takeRuns ? (
            <Field label="Hosting mode">
              <OptionSelect
                value={hostingMode}
                disabled={saving}
                onValueChange={(value) =>
                  void updateHosting(takeRuns, value as HostingMode)
                }
                options={[
                  { value: "supervised", label: "Supervised" },
                  { value: "accept_edits", label: "Accept edits" },
                ]}
              />
            </Field>
          ) : null}
        </>
      ) : null}
      {canManage ? (
        <Field label="Default device">
          <OptionSelect
            value={result.default_device_id ?? ""}
            disabled={saving}
            onValueChange={(value) => void updateDefaultDevice(value)}
            options={[
              { value: "", label: "No default device" },
              ...hostableDevices.map((device) => ({
                value: device.id,
                label: deviceDisplayLabel(device),
              })),
            ]}
          />
        </Field>
      ) : null}
    </div>
  );
}
