import { useEffect } from "react";
import { Check, Laptop } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  MenuItem,
  OverflowFadeText,
} from "@misty/ui";
import {
  deviceDisplayLabel,
  resolveChannelDevice,
  useChannelDevicesStore,
} from "./channel_hosting";

export function ChannelDevicePicker({
  spaceId,
  channelId,
  ownDeviceId,
}: {
  spaceId: string;
  channelId: string;
  ownDeviceId?: string | null;
}) {
  const result = useChannelDevicesStore((state) => state.byChannel[channelId]);
  const picked = useChannelDevicesStore((state) => state.pickedByChannel[channelId]);
  const load = useChannelDevicesStore((state) => state.load);
  const setPicked = useChannelDevicesStore((state) => state.setPicked);

  useEffect(() => {
    void load(spaceId, channelId).catch(() => undefined);
  }, [spaceId, channelId, load]);

  if (!result) return null;

  const decision = resolveChannelDevice(result, picked, ownDeviceId);
  const selected = decision.status === "selected" ? decision.device : null;
  const label = selected
    ? `Runs on ${deviceDisplayLabel(selected)}`
    : decision.status === "needs_device"
      ? "Choose device"
      : "No device ready";

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="quiet" size="sm" icon={Laptop}>
          {label}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        {result.devices.length === 0 ? (
          <MenuItem disabled label="No computers available" />
        ) : (
          result.devices.map((device) => {
            const isSelected = selected?.id === device.id;
            const title = `${deviceDisplayLabel(device)}${device.is_default ? " (default)" : ""}${
              !device.ready && device.reason ? ` — ${reasonLabel(device.reason)}` : ""
            }`;
            return (
              <MenuItem
                key={device.id}
                disabled={!device.ready}
                onSelect={() => setPicked(channelId, device.id)}
                icon={isSelected ? <Check aria-hidden /> : undefined}
                label={<OverflowFadeText>{title}</OverflowFadeText>}
              />
            );
          })
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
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
