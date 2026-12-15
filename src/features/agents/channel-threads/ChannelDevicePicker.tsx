import { useCallback, useEffect, useState } from "react";
import { onRealtimeConnection, onRealtimeMessage } from "@/api/realtime/realtime_extras";
import { Laptop } from "lucide-react";
import { deviceIcons, devicePlatform, MenuItem, MenuRadioGroup, MenuRadioItem } from "@misty/ui";
import { composerPicker } from "@/features/agents/conversations/composer/controls/ComposerControls";
import {
  deviceDisplayLabel,
  resolveChannelDevice,
  useChannelDevicesStore,
} from "./channel_hosting";

export function useChannelDevicePicker({
  spaceId,
  channelId,
}: {
  spaceId: string;
  channelId: string;
}) {
  const ownDeviceId = useChannelDevicesStore((state) => state.localDeviceId);
  const result = useChannelDevicesStore((state) => state.byChannel[channelId]);
  const picked = useChannelDevicesStore((state) => state.pickedByChannel[channelId]);
  const load = useChannelDevicesStore((state) => state.load);
  const setPicked = useChannelDevicesStore((state) => state.setPicked);

  const [failed, setFailed] = useState(false);
  const refresh = useCallback(() => {
    void load(spaceId, channelId).then(
      () => setFailed(false),
      () => setFailed(true),
    );
  }, [spaceId, channelId, load]);

  useEffect(() => {
    refresh();
    const disconnect = onRealtimeConnection((id) => {
      if (id) refresh();
    });
    const unsubscribe = onRealtimeMessage("device.presence", refresh);
    return () => {
      disconnect();
      unsubscribe();
    };
  }, [refresh]);

  // The host reports engine readiness after connecting, without a channel event.
  const waiting =
    !result?.devices.length ||
    (ownDeviceId
      ? !result.devices.some((device) => device.id === ownDeviceId && device.ready)
      : !result.devices.some((device) => device.ready));
  useEffect(() => {
    if (!waiting) return;
    const timers = [1500, 5000, 15000].map((delay) => window.setTimeout(refresh, delay));
    return () => timers.forEach((timer) => window.clearTimeout(timer));
  }, [waiting, refresh]);

  if (!result)
    return failed
      ? composerPicker({
          id: "device",
          icon: Laptop,
          name: "Device",
          value: "Devices unavailable",
          priority: 4,
          rows: <MenuItem label="Try again" onSelect={refresh} />,
        })
      : null;

  const decision = resolveChannelDevice(result, picked, ownDeviceId);
  const selected = decision.status === "selected" ? decision.device : null;
  const label = selected
    ? deviceDisplayLabel(selected)
    : decision.status === "needs_device"
      ? "Choose device"
      : "No device ready";

  return composerPicker({
    id: "device",
    icon: selected ? deviceIcons[devicePlatform(selected.platform)] : Laptop,
    name: "Device",
    value: label,
    onOpen: refresh,
    priority: 4,
    rows:
      result.devices.length === 0 ? (
        <MenuItem disabled label="No devices available" />
      ) : (
        <MenuRadioGroup
          showIcons
          value={selected?.id ?? ""}
          onValueChange={(id) => setPicked(channelId, id)}
        >
          {result.devices.map((device) => {
            const title = `${deviceDisplayLabel(device)}${device.is_default ? " (default)" : ""}${
              !device.ready && device.reason ? ` — ${reasonLabel(device.reason)}` : ""
            }`;
            return (
              <MenuRadioItem
                key={device.id}
                icon={deviceIcons[devicePlatform(device.platform)]}
                disabled={!device.ready}
                value={device.id}
                label={title}
              />
            );
          })}
        </MenuRadioGroup>
      ),
  });
}

function reasonLabel(reason: string): string {
  switch (reason) {
    case "offline":
      return "offline";
    case "not_project_member":
      return "not in project";
    case "engine_not_ready":
      return "engine not ready";
    case "hosting_off":
      return "hosting off";
    default:
      return reason;
  }
}
