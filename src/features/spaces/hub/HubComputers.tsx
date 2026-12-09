import { Laptop, Plus, Smartphone, Terminal as TerminalIcon } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button, EmptyState, StateMark, Text } from "@misty/ui";
import {
  AgentAvatar,
  useChannelDevicesStore,
  usePersonalAgentsStore,
  type ChannelDevice,
} from "@/features/agents";
import { useRemoteDevicesStore } from "@/features/account/devices/remote_control";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import {
  terminalAPI,
  type KeptTerminal,
} from "@/features/agents/context-panel/terminal/terminal_api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { isWaiting, type HubThreadRow } from "./hub_live";

interface HubDeviceEntry {
  id: string;
  name: string;
  platform: string;
  online: boolean;
  isOwn: boolean;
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
  const [localTerminals, setLocalTerminals] = useState<KeptTerminal[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");

  useEffect(() => {
    void useRemoteDevicesStore
      .getState()
      .load()
      .catch(() => undefined);
    void thisComputerDeviceId()
      .then((id) => setCurrentDeviceId(id ?? ""))
      .catch(() => undefined);
    void terminalAPI
      .list()
      .then(setLocalTerminals)
      .catch(() => setLocalTerminals([]));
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
        isOwn: true,
        isCurrent,
        ownerName: "Yours",
        takeRuns: false,
      });
    }

    const hasCurrent = [...map.values()].some((d) => d.isCurrent);
    if (!hasCurrent) {
      const fallbackOwn = [...map.values()].find(
        (d) => d.isOwn && d.platform.toLowerCase() === localPlatform,
      );
      if (fallbackOwn) {
        fallbackOwn.isCurrent = true;
        fallbackOwn.online = true;
      } else if (currentDeviceId) {
        map.set(currentNorm, {
          id: currentDeviceId,
          name: localPlatform === "macos" ? "Mac" : "Windows PC",
          platform: localPlatform,
          online: true,
          isOwn: true,
          isCurrent: true,
          ownerName: "Yours",
          takeRuns: false,
        });
      }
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
          isOwn: device.is_own,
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

  const active =
    deviceList.find((d) => d.id === selectedId) ?? deviceList[0] ?? null;

  if (!active) return <EmptyState title="No devices yet" />;

  const activeRuns = threads.filter((thread) => normId(thread.lease_device_id) === normId(active.id));
  const terminals = active.isCurrent ? localTerminals : [];
  const isPhone = active.platform === "ios" || active.platform === "android";

  return (
    <div className="flex flex-col">
      <div className="flex items-center gap-1 pb-2.5">
        {deviceList.map((device) => {
          const picked = device.id === active.id;
          const mobile = device.platform === "ios" || device.platform === "android";
          const Icon = mobile ? Smartphone : Laptop;
          return (
            <button
              key={device.id}
              type="button"
              onClick={(event) => {
                event.stopPropagation();
                setSelectedId(device.id);
              }}
              className={`flex items-center gap-2 rounded-lg px-3 py-1.5 text-sm transition-colors ${
                picked
                  ? "bg-row-active text-ink-bright font-medium"
                  : "text-ink-muted hover:bg-row-hover hover:text-ink"
              }`}
            >
              <Icon className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>{device.name}</span>
              {device.online ? <StateMark kind="online" label="Online" /> : null}
            </button>
          );
        })}
      </div>

      <div className="grid grid-cols-1 gap-2 md:grid-cols-[220px_1fr]">
        <div className="flex flex-col gap-2.5 rounded-lg border border-charcoal-border bg-charcoal-bg p-3">
          <div className="flex flex-col gap-1">
            <Text as="span" bare size="meta" tone="muted" className="px-2 pb-0.5">
              Agents
            </Text>
            {activeRuns.length === 0 ? (
              <Text as="p" bare size="meta" tone="muted" className="px-2 py-1">
                No active runs on {active.name}
              </Text>
            ) : (
              activeRuns.map((thread) => {
                const agent = agents.find((item) => item.id === thread.agent_id);
                const waiting = isWaiting(thread);
                return (
                  <button
                    key={thread.id}
                    type="button"
                    onClick={(event) => {
                      event.stopPropagation();
                      requestOpenRoute(
                        `/spaces/${spaceId}/channels/${thread.conversation_id}/threads/${thread.id}`,
                      );
                    }}
                    className="flex items-center gap-2.5 rounded-lg px-2 py-1.5 text-left hover:bg-row-hover"
                  >
                    <AgentAvatar agent={agent} face />
                    <div className="min-w-0 flex-1">
                      <Text as="p" bare size="control" className="truncate">
                        {thread.title || agent?.name || "Agent"}
                      </Text>
                      <Text as="p" bare size="meta" tone="muted" className="truncate">
                        {waiting ? "Waiting for you" : "Working"}
                      </Text>
                    </div>
                    <StateMark
                      kind={waiting ? "waiting" : "working"}
                      label={waiting ? "Waiting for you" : "Working"}
                    />
                  </button>
                );
              })
            )}
          </div>

          {!isPhone ? (
            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between px-2 pb-0.5">
                <Text as="span" bare size="meta" tone="muted">
                  Terminals
                </Text>
                <Text as="span" bare size="meta" tone="muted">
                  {terminals.length}
                </Text>
              </div>
              {terminals.length === 0 ? (
                <Text as="p" bare size="meta" tone="muted" className="px-2 py-1">
                  No open terminals
                </Text>
              ) : (
                terminals.map((term) => (
                  <div
                    key={term.id}
                    className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-left"
                  >
                    <TerminalIcon className="h-3.5 w-3.5 shrink-0 text-ink-muted" />
                    <Text as="span" bare size="control" className="min-w-0 flex-1 truncate">
                      {term.title || term.folder.split("/").pop() || "Shell"}
                    </Text>
                    <StateMark
                      kind={term.running ? "working" : "done"}
                      label={term.running ? "Running" : "Idle"}
                    />
                  </div>
                ))
              )}
            </div>
          ) : null}
        </div>

        <div className="flex min-h-[160px] flex-col justify-between rounded-lg border border-charcoal-border bg-charcoal-bg p-3.5">
          {terminals.length > 0 ? (
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {terminals.slice(0, 4).map((term) => (
                <div
                  key={term.id}
                  className="flex flex-col gap-1 rounded-lg border border-charcoal-border bg-charcoal-card p-2.5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <Text as="span" bare size="meta" tone="bright" className="truncate">
                      {term.title || term.folder.split("/").pop() || "Shell"}
                    </Text>
                    <StateMark
                      kind={term.running ? "working" : "done"}
                      label={term.running ? "Running" : "Idle"}
                    />
                  </div>
                  <div className="truncate font-mono text-xs text-ink-muted">{term.folder}</div>
                </div>
              ))}
            </div>
          ) : (
            <div className="flex flex-1 flex-col items-center justify-center gap-2 py-6 text-center">
              <TerminalIcon className="h-5 w-5 text-ink-muted" aria-hidden="true" />
              <Text as="p" bare size="meta" tone="muted">
                {active.isCurrent
                  ? "Ready on this device. Open a terminal from any agent channel or start a run."
                  : active.online
                    ? `${active.name} is online and ready.`
                    : `${active.name} is asleep.`}
              </Text>
              {channels[0] ? (
                <Button
                  size="sm"
                  variant="quiet"
                  onClick={(event) => {
                    event.stopPropagation();
                    requestOpenRoute(`/spaces/${spaceId}/channels/${channels[0]!.id}`);
                  }}
                >
                  <Plus className="h-3.5 w-3.5" />
                  Open {channels[0]!.title || "agent channel"}
                </Button>
              ) : null}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
