import { useEffect, useMemo, useState } from "react";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  deviceIcons,
  devicePlatform,
  EmptyState,
  StateMark,
  Text,
  ThreadRow,
  Button,
} from "@misty/ui";
import {
  AgentAvatar,
  agentThreadPath,
  thisComputerDeviceId,
  useChannelDevicesStore,
  usePersonalAgentsStore,
  type ChannelDevice,
} from "@/features/agents";
import { useRemoteDevicesStore } from "@/features/account";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { isRunning, isWaiting, type HubThreadRow } from "./hub_live";

interface HubDeviceEntry {
  id: string;
  name: string;
  platform: string;
  online: boolean;
  isCurrent: boolean;
  ownerName: string;
  takeRuns: boolean;
}

function normId(id: string | null | undefined): string {
  return (id ?? "").trim().toLowerCase();
}

export function HubComputers({
  spaceId,
  channels,
  threads,
}: {
  spaceId: string;
  channels: SpaceConversation[];
  threads: HubThreadRow[];
}) {
  const ownDevices = useRemoteDevicesStore((state) => state.devices);
  const byChannel = useChannelDevicesStore((state) => state.byChannel);
  const agents = usePersonalAgentsStore((state) => state.agents);
  const [currentDeviceId, setCurrentDeviceId] = useState<string>("");
  const [selectedId, setSelectedId] = useState("");
  useEffect(() => {
    void useRemoteDevicesStore
      .getState()
      .load()
      .catch(() => undefined);
    void thisComputerDeviceId()
      .then((id) => setCurrentDeviceId(id ?? ""))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    for (const channel of channels) {
      void useChannelDevicesStore
        .getState()
        .load(spaceId, channel.id)
        .catch(() => undefined);
    }
  }, [spaceId, channels]);

  const deviceList = useMemo(() => {
    const map = new Map<string, HubDeviceEntry>();
    const currentNorm = normId(currentDeviceId);
    const localPlatform = navigator.userAgent.toLowerCase().includes("win") ? "windows" : "macos";

    for (const own of ownDevices) {
      const key = normId(own.id);
      const isCurrent = Boolean(currentNorm && key === currentNorm);
      map.set(key, {
        id: own.id,
        name: own.name || (own.platform === "macos" ? "Mac" : "Device"),
        platform: own.platform,
        online: isCurrent ? true : own.online,
        isCurrent,
        ownerName: "Yours",
        takeRuns: false,
      });
    }

    if (currentDeviceId && !map.has(currentNorm)) {
      map.set(currentNorm, {
        id: currentDeviceId,
        name: localPlatform === "macos" ? "Mac" : "Windows PC",
        platform: localPlatform,
        online: true,
        isCurrent: true,
        ownerName: "Yours",
        takeRuns: false,
      });
    }

    for (const channel of channels) {
      for (const device of (byChannel[channel.id]?.devices ?? []) as ChannelDevice[]) {
        const key = normId(device.id);
        const existing = map.get(key);
        if (existing) {
          existing.takeRuns = existing.takeRuns || device.take_runs;
          existing.online = existing.online || device.online;
          continue;
        }
        map.set(key, {
          id: device.id,
          name: device.name,
          platform: device.platform,
          online: device.online,
          isCurrent: Boolean(currentNorm && key === currentNorm),
          ownerName: device.is_own ? "Yours" : device.owner_name,
          takeRuns: device.take_runs,
        });
      }
    }

    return [...map.values()].sort(
      (a, b) => Number(b.isCurrent) - Number(a.isCurrent) || Number(b.online) - Number(a.online),
    );
  }, [ownDevices, byChannel, channels, currentDeviceId]);

  const active = deviceList.find((d) => d.id === selectedId) ?? deviceList[0] ?? null;

  if (!active) return <EmptyState title="No devices yet" />;
  const activeRuns = threads.filter(
    (t) => isRunning(t) && normId(t.lease_device_id) === normId(active.id),
  );
  return (
    <section aria-label="Devices" className="flex flex-col gap-4">
      <div className="flex flex-wrap gap-1">
        {deviceList.map((device) => (
          <Button
            key={device.id}
            icon={deviceIcons[devicePlatform(device.platform)]}
            variant={device.id === active.id ? "secondary" : "quiet"}
            aria-pressed={device.id === active.id}
            onClick={() => setSelectedId(device.id)}
          >
            {device.name}
          </Button>
        ))}
      </div>
      <div className="flex items-center gap-2">
        {active.online && <StateMark kind="online" />}
        <Text>{active.isCurrent ? "This device" : active.ownerName}</Text>
        <Text tone="muted" size="meta">
          {active.online ? "Online" : "Offline"}
          {active.takeRuns ? " · Accepting runs" : ""}
        </Text>
      </div>
      {!activeRuns.length ? (
        <EmptyState title={`No active runs on ${active.name}`} />
      ) : (
        activeRuns.map((row) => (
          <ThreadRow
            key={row.id}
            face={<AgentAvatar agent={agents.find((a) => a.id === row.agent_id)} face />}
            title={row.title || "Untitled thread"}
            state={isWaiting(row) ? "waiting" : "working"}
            onOpen={() =>
              requestOpenRoute(agentThreadPath(spaceId, row.conversation_id, row.id), true)
            }
          />
        ))
      )}
    </section>
  );
}
export const HubDevices = HubComputers;
