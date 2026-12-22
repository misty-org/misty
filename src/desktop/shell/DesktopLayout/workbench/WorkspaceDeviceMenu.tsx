import { useMemo } from "react";
import { Check, Monitor } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  deviceIcons,
  notify,
  type devicePlatform,
} from "@misty/ui";
import { useHostsStore } from "@/features/account";
import { listUnifiedDevices } from "@/features/account/devices/device_compatibility";
import { useEnvironmentStore } from "@/features/environment";
import { useCurrentDeviceId } from "./bot_registry";
import {
  resolveThreadDevice,
  selectThreadDevice,
  type ThreadDeviceOption,
} from "@/features/agents/composer/thread_device_selector";

export function WorkspaceDeviceMenu({
  scope,
  sessionId,
  workspaceDefaultHostId,
  localDevice,
  iconOnly,
  disabled,
}: {
  scope: string;
  sessionId?: string;
  workspaceDefaultHostId?: string;
  localDevice: { platform: ReturnType<typeof devicePlatform>; label: string };
  iconOnly: boolean;
  disabled: boolean;
}) {
  const devices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  // Subscribe to sessionOverrides so changing this thread's device re-renders immediately
  const sessionDeviceOverride = useEnvironmentStore((state) =>
    sessionId ? state.sessionOverrides[sessionId]?.deviceId : undefined,
  );

  const options = useMemo<ThreadDeviceOption[]>(() => {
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
  }, [devices, currentDeviceId, localDevice.label]);

  const effectiveSessionId = sessionId || `draft:${scope}`;
  const resolved = useMemo(
    () => resolveThreadDevice(effectiveSessionId, workspaceDefaultHostId, options),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [effectiveSessionId, workspaceDefaultHostId, options, sessionDeviceOverride],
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
          const suffix =
            opt.kind === "local"
              ? " · This computer"
              : opt.online
                ? " · Online"
                : " · Offline";
          return (
            <div key={opt.deviceId}>
              {idx === 1 ? <MenuSeparator /> : null}
              <MenuItem
                icon={selected ? Check : opt.kind === "local" ? deviceIcons[localDevice.platform] : Monitor}
                label={`${opt.label}${suffix}`}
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
