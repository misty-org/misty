import { useEffect, useMemo } from "react";
import { computersForBots } from "@misty/agent-kit/bots/botSetup";
import { trustedDevice } from "@misty/core/devices/deviceRows";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import { hasChat, OFFERED_ENGINES } from "@misty/agent-kit/engines/engineNames";
import {
  computerDevicesOf,
  useHostsStore,
  useCurrentDeviceId,
} from "@features/account/remoteDevices";

/** Computer choices for a Bot's settings, keeping its assigned computer even while away. */
export function computerPickerOptions(
  computers: Computers,
  assignedId: string | null,
): { value: string; label: string }[] {
  const options = computersForBots(computers.computers, computers.currentId).map((item) => ({
    value: item.device_id,
    label: item.name,
  }));
  if (assignedId && !options.some((item) => item.value === assignedId)) {
    const computer = computers.computers.find((item) => item.device_id === assignedId);
    const note = !computer
      ? "offline"
      : !computer.confirmed_at
        ? "unconfirmed"
        : !computer.host_online
          ? "offline"
          : "unavailable";
    options.unshift({
      value: assignedId,
      label: `${computer?.name || "Current computer"} (${note})`,
    });
  }
  return options;
}

/** Chat-capable agents installed and signed in on a computer. */
export function installedAgentsOn(
  computer: Pick<TrustedDeviceRecord, "capabilities"> | undefined,
): string[] {
  if (!computer) return [];
  const providers = computer.capabilities?.providers ?? {};
  return OFFERED_ENGINES.filter((engine) => {
    if (!hasChat(engine)) return false;
    const state = providers[engine];
    return Boolean(state?.installed && state.signed_in);
  });
}

/** The owner's computers, kept current by the live connection. This one is always on. */
export function useComputers() {
  const rows = useHostsStore((state) => state.devices);
  const loaded = useHostsStore((state) => state.loaded);
  const load = useHostsStore((state) => state.load);
  const currentId = useCurrentDeviceId();
  useEffect(() => void load(), [load]);
  const computers = useMemo<TrustedDeviceRecord[]>(
    () => computerDevicesOf(rows).map(trustedDevice),
    [rows],
  );
  return { computers, loaded, currentId };
}

export type Computers = ReturnType<typeof useComputers>;

/** A Bot's computer: its name, its installed agents, and whether it answers right now. */
export function computerOf({ computers, currentId }: Computers, deviceId: string | null) {
  const computer = computers.find((item) => item.device_id === deviceId);
  const here = Boolean(deviceId) && deviceId === currentId;
  return {
    id: deviceId ?? "",
    name: computer?.name ?? "",
    here,
    online:
      here ||
      Boolean(computer && !computer.revoked_at && computer.host_online && computer.remote_control),
    engines: installedAgentsOn(computer),
  };
}

export type BotComputer = ReturnType<typeof computerOf>;
