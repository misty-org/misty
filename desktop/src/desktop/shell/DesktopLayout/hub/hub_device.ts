import { useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { useCachedResource } from "@/api/cache/cached_resource";
import { listUnifiedDevices, useHostsStore, type UnifiedDevice } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remote_devices";
import { errorText } from "@/shared/lib/format";

export const reportError = (cause: unknown) =>
  void notify({ message: errorText(cause), tone: "error" });

export interface HubDevices {
  /** Every confirmed computer of the account, this one with them. */
  computers: readonly UnifiedDevice[];
  /** The other computer that is shown. Nothing is this computer. */
  picked?: UnifiedDevice;
  pick(id: string): void;
}

/** Whose extensions and agents the Hub shows. It goes back to this computer when the other one is removed. */
export function useHubDevices(): HubDevices {
  const rows = useHostsStore((state) => state.devices);
  const loaded = useHostsStore((state) => state.loaded);
  const load = useHostsStore((state) => state.load);
  const here = useCurrentDeviceId();
  const [id, pick] = useState("");
  useEffect(() => {
    if (!loaded) void load();
  }, [loaded, load]);
  const computers = useMemo(
    () =>
      listUnifiedDevices(rows, here).filter(
        (device) =>
          device.isComputer && !device.revokedAt && (device.isCurrent || device.confirmedAt),
      ),
    [rows, here],
  );
  const picked = computers.find((device) => device.id === id && !device.isCurrent);
  return { computers, picked, pick };
}

/** Why another computer can't be asked now, in words to show. */
export function whyAway(device: UnifiedDevice): string | undefined {
  if (!device.hostOnline)
    return `${device.name} is offline. This is what it had when it was last online.`;
  if (!device.remoteControl)
    return `${device.name} doesn’t allow control from your other devices. Turn it on there, in Hub, under Devices.`;
  return undefined;
}

/**
 * What another computer answered. It is kept, so it can still be read while that computer is away,
 * and it is asked again when the computer is back.
 */
export function useDeviceAnswer<T>(device: UnifiedDevice, name: string, ask: () => Promise<T>) {
  const away = whyAway(device);
  const { data, error, loading, refreshing, reload, set } = useCachedResource<T>(
    `hub/${name}:${device.id}`,
    () => (away ? Promise.reject(new Error(away)) : ask()),
    { persist: "account" },
  );
  const was = useRef(away);
  useEffect(() => {
    if (was.current && !away) void reload();
    was.current = away;
  }, [away, reload]);
  const line = away ?? (error ? errorText(error) : undefined);
  return { data, loading, refreshing, reload, set, line, readOnly: Boolean(line) };
}
