import { useEffect, useMemo } from "react";
import {
  ComputerRow,
  EmptyState,
  MemberAgentRow,
  RowGroup,
  RowGroupSection,
  RowGroupStack,
} from "@misty/ui";
import {
  AgentAvatar,
  useChannelDevicesStore,
  usePersonalAgentsStore,
  type ChannelDevice,
} from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { isWaiting, type HubThreadRow } from "./hub_live";

export function HubComputers({
  spaceId,
  channels,
  threads,
}: {
  spaceId: string;
  channels: SpaceConversation[];
  threads: HubThreadRow[];
}) {
  const byChannel = useChannelDevicesStore((state) => state.byChannel);
  const agents = usePersonalAgentsStore((state) => state.agents);

  useEffect(() => {
    for (const channel of channels) {
      void useChannelDevicesStore
        .getState()
        .load(spaceId, channel.id)
        .catch(() => undefined);
    }
  }, [spaceId, channels]);

  const owners = useMemo(() => {
    const devices = new Map<string, ChannelDevice>();
    for (const channel of channels)
      for (const device of byChannel[channel.id]?.devices ?? []) devices.set(device.id, device);
    const grouped = new Map<string, { name: string; devices: ChannelDevice[] }>();
    for (const device of devices.values()) {
      const key = device.is_own ? "" : device.owner_user_id;
      const owner = grouped.get(key) ?? {
        name: device.is_own ? "Yours" : device.owner_name,
        devices: [],
      };
      owner.devices.push(device);
      grouped.set(key, owner);
    }
    return [...grouped].sort(([a], [b]) => a.localeCompare(b));
  }, [byChannel, channels]);

  if (!owners.length) return <EmptyState title="No computers yet" />;

  return (
    <RowGroupStack>
      {owners.map(([key, owner]) => (
        <RowGroupSection key={key} title={owner.name}>
          <RowGroup>
            {owner.devices.map((device) => {
              const runs = threads.filter((thread) => thread.lease_device_id === device.id);
              return (
                <ComputerRow
                  key={device.id}
                  platform={device.platform === "windows" ? "windows" : "mac"}
                  name={device.name}
                  line={
                    !device.online
                      ? "Asleep"
                      : runs.length
                        ? `${runs.length} running`
                        : device.take_runs
                          ? "Takes runs for others"
                          : undefined
                  }
                  asleep={!device.online}
                >
                  {runs.map((thread) => {
                    const agent = agents.find((item) => item.id === thread.agent_id);
                    return (
                      <MemberAgentRow
                        key={thread.id}
                        face={<AgentAvatar agent={agent} face />}
                        name={thread.title || agent?.name || "Agent"}
                        doing={isWaiting(thread) ? "Waiting for an answer" : "Working"}
                        state={isWaiting(thread) ? "waiting" : "working"}
                        onOpen={() =>
                          requestOpenRoute(
                            `/spaces/${spaceId}/channels/${thread.conversation_id}/threads/${thread.id}`,
                          )
                        }
                      />
                    );
                  })}
                </ComputerRow>
              );
            })}
          </RowGroup>
        </RowGroupSection>
      ))}
    </RowGroupStack>
  );
}
