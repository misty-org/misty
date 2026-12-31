import { useMemo } from "react";
import { RefreshCw, WifiOff } from "lucide-react";
import { Button, Surface, Text } from "@misty-ui/desktop";
import { useHostsStore, useRemoteDevicesStore } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import {
  resolveBuildThreadHostState,
  type BuildThread,
  type BuildThreadHostState,
} from "./buildThreads";

/**
 * Reactively checks whether a Build thread's owning computer is currently offline.
 * Never triggers silent fallback to another computer: when offline, the thread opens
 * read-only from its last server-synced turns and waits for that computer to come back.
 */
export function useBuildThreadOfflineState(thread: BuildThread): BuildThreadHostState {
  const currentDeviceId = useCurrentDeviceId();
  const hostDevices = useHostsStore((state) => state.devices);
  const remoteDevices = useRemoteDevicesStore((state) => state.devices);

  return useMemo(() => {
    const merged = new Map<
      string,
      {
        id: string;
        name?: string;
        online?: boolean;
        host_online?: boolean;
        remote_control?: boolean;
        revoked_at?: string | null;
      }
    >();
    for (const dev of hostDevices) merged.set(dev.id, dev);
    for (const dev of remoteDevices) {
      merged.set(dev.id, { ...merged.get(dev.id), ...dev });
    }
    return resolveBuildThreadHostState(thread, currentDeviceId, [...merged.values()]);
  }, [currentDeviceId, hostDevices, remoteDevices, thread]);
}

/**
 * Read-only notice rendered above the Build thread composer while the thread's
 * computer is offline. Sending stays disabled until that computer comes back online.
 */
export function OfflineThreadBanner({
  state,
  onRefresh,
}: {
  state: BuildThreadHostState;
  onRefresh?: () => void;
}) {
  if (!state.offline) return null;
  const computerName = state.hostDeviceName || "This computer";

  return (
    <div className="px-4 py-1.5" data-slot="offline-thread-banner">
      <Surface
        tone="card"
        edge="hairline"
        state="waiting"
        radius="lg"
        role="status"
        data-testid="offline-thread-readonly-banner"
        className="flex items-center justify-between gap-3 px-3 py-2"
      >
        <div className="flex min-w-0 flex-1 items-start gap-2.5">
          <span className="mt-0.5 flex shrink-0 items-center text-tone-amber" aria-hidden="true">
            <WifiOff />
          </span>
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <Text size="meta" tone="waiting" wrap>
              {`${computerName} is offline — reading last synced copy`}
            </Text>
            <Text size="caption" tone="muted" wrap>
              {`This computer is offline — reading last synced copy. Sending resumes once ${computerName} comes back online.`}
            </Text>
          </div>
        </div>
        {onRefresh ? (
          <Button size="sm" variant="secondary" icon={RefreshCw} onClick={onRefresh}>
            Refresh
          </Button>
        ) : null}
      </Surface>
    </div>
  );
}
