import { useMemo } from "react";
import { Check, Monitor } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  Text,
  deviceIcons,
  notify,
  type devicePlatform,
} from "@misty/ui";
import { useHostsStore } from "@/features/account";
import { listUnifiedDevices } from "@/features/account/remote_devices";
import { sessionDevices } from "@/features/environment";
import { useCurrentDeviceId } from "./bot_registry";
import {
  resolveThreadDevice,
  selectThreadDevice,
  type ThreadDeviceOption,
} from "@/features/agents/composer_controls";

export function WorkspaceDeviceMenu({
  scope,
  sessionId,
  workspaceDefaultHostId,
  folderHost,
  localDevice,
  iconOnly,
  disabled,
}: {
  scope: string;
  sessionId?: string;
  workspaceDefaultHostId?: string;
  /** The other computer the folder is on. Its agents can only work there. */
  folderHost?: { id: string; label: string; online: boolean };
  localDevice: { platform: ReturnType<typeof devicePlatform>; label: string };
  iconOnly: boolean;
  disabled: boolean;
}) {
  const devices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();

  const options = useMemo<ThreadDeviceOption[]>(() => {
    if (folderHost)
      return [
        {
          deviceId: folderHost.id,
          label: folderHost.label,
          kind: "remote",
          online: folderHost.online,
        },
      ];
    const unified = listUnifiedDevices(devices, currentDeviceId).filter((d) => d.isComputer);
    if (unified.length > 0) {
      return unified.map((dev) => ({
        deviceId: dev.isCurrent ? "local" : `device:${dev.id}`,
        label: dev.isCurrent ? `${dev.name} (This device)` : dev.name,
        kind: dev.isCurrent ? "local" : "remote",
        online: dev.online,
      }));
    }
    return [
      {
        deviceId: "local",
        label: localDevice.label,
        kind: "local",
        online: true,
      },
    ];
  }, [devices, currentDeviceId, folderHost, localDevice.label]);

  const effectiveSessionId = sessionId || `draft:${scope}`;
  // Re-renders this menu when the choice changes.
  const chosen = sessionDevices.useEntry(effectiveSessionId);
  const resolved = useMemo(
    () =>
      folderHost
        ? { deviceId: folderHost.id, device: options[0] }
        : resolveThreadDevice(effectiveSessionId, workspaceDefaultHostId, options),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [effectiveSessionId, folderHost, workspaceDefaultHostId, options, chosen],
  );

  const DeviceIcon =
    resolved.device?.kind === "local" ? deviceIcons[localDevice.platform] : Monitor;
  const triggerLabel =
    resolved.device?.label ??
    (resolved.deviceId.startsWith("dev_") || resolved.deviceId.startsWith("device:")
      ? localDevice.label
      : resolved.deviceId);

  return (
    <DropdownMenu>
      <MenuTrigger
        label="Thread execution device"
        chevron
        icon={DeviceIcon}
        value={iconOnly ? undefined : triggerLabel}
        iconOnly={iconOnly}
        disabled={disabled}
        className="[&_[data-platform-mark=apple]]:-translate-y-px"
      />
      <DropdownMenuContent align="start">
        {options.map((opt, idx) => {
          const selected = opt.deviceId === resolved.deviceId;
          const state = opt.kind === "local" ? "This computer" : opt.online ? "Online" : "Offline";
          return (
            <div key={opt.deviceId}>
              {idx === 1 ? <MenuSeparator /> : null}
              <MenuItem
                icon={
                  selected
                    ? Check
                    : opt.kind === "local"
                      ? deviceIcons[localDevice.platform]
                      : Monitor
                }
                label={opt.label}
                count={
                  <Text bare size="meta" tone="muted">
                    {state}
                  </Text>
                }
                onSelect={() => {
                  selectThreadDevice(effectiveSessionId, opt.deviceId, opt.label);
                  if (!opt.online) {
                    notify({
                      tone: "error",
                      message: `${opt.label} is offline. Misty will not silently fall back to another device.`,
                    });
                  }
                }}
              />
            </div>
          );
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
