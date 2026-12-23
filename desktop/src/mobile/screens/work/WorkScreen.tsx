import { useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import { Bot, Laptop } from "lucide-react";
import {
  Badge,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  MenuItem,
  MenuTrigger,
  NavRow,
  NavRowLabel,
  PaneLoading,
  StackPage,
  Text,
  useStack,
  type ResourceSession,
  type WorkbenchRow,
} from "@misty/ui";
import { onRealtimeConnection, realtimeConnectionId } from "@/api/realtime/realtime_extras";
import { useAuth } from "@/features/account";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useHostsStore,
  LiveHostPanel,
  useLiveHost,
} from "@/features/account/remote_devices";
import { useBotsStore, type BotRecord } from "@/features/sessions/bots_store";
import { useSessionRegistry } from "@/features/sessions/session_registry";
import {
  fetchWorkMetadata,
  mergeWorkspaces,
  type LocalWorkspaceEntry,
} from "@/features/work/catalog";
import { WorkSidebarList } from "@/features/work/WorkSidebarList";
import { WorkspaceDot } from "@/features/work/WorkspaceDot";
import {
  AgentRowButton,
  groupWorkspaceAgents,
  WorkspaceAgentGroups,
} from "@/features/work/WorkspaceAgentGroups";
import { classifySessionStatus } from "@/features/sessions/types";
import { errorText } from "@/shared/lib/format";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";
import { useMobileNavigation } from "@/mobile/shell/mobile_navigation";
import { RemoteFolderScreen } from "@/mobile/screens/computers/RemoteFolderScreen";
import { MobileBotThreadScreen } from "./MobileBotThreadScreen";
import { hydrateMobileBots } from "./mobile_bot_thread";

function sessionsForHost(hostId: string, live: ReturnType<typeof useLiveHost>): ResourceSession[] {
  const bound = new Set(live.engines.map((engine) => engine.run_id));
  const sessions: ResourceSession[] = live.engines.map((engine) => ({
    id: engine.session,
    workspace: hostId,
    folder: engine.folder ?? "",
    agent: engine.engine,
    label: engine.engine,
    binding: "bound",
    state: engine.waiting.length ? "blocked" : engine.open_turn ? "working" : "idle",
  }));
  for (const run of live.runs) {
    if (bound.has(run.run_id) || run.thread) continue;
    const status = classifySessionStatus(run.state);
    sessions.push({
      id: run.run_id,
      workspace: hostId,
      folder: "",
      agent: run.agent || run.engine || null,
      label: run.agent || run.engine || "Agent run",
      binding: "bound",
      state:
        run.state === "waiting" || status === "needs_you"
          ? "blocked"
          : status === "working"
            ? "working"
            : "idle",
    });
  }
  return sessions;
}

export function MobileWorkspaceTargetScreen({
  workspaceId,
  hostId,
}: {
  workspaceId: string;
  hostId?: string;
}) {
  const devices = useHostsStore((s) => s.devices);
  const computers = computerDevicesOf(devices);
  const targetHost = hostId
    ? computers.find((device) => device.id === hostId)
    : computers.find((device) => device.is_main);
  const reachable = Boolean(targetHost?.online && targetHost?.remote_control);

  return (
    <StackPage className="flex min-h-0 flex-col">
      <MobilePageWrapper title="Workspace">
        <EmptyState
          title={
            !targetHost
              ? "Workspace unavailable"
              : !reachable
                ? "Computer offline"
                : "Workspace unavailable"
          }
          line={
            !targetHost
              ? `Workspace "${workspaceId}" is not available on any enrolled computer for this account.`
              : !reachable
                ? `"${targetHost.name || targetHost.id}" is offline or remote control is disabled.`
                : `Workspace "${workspaceId}" could not be found on "${targetHost.name || targetHost.id}".`
          }
        />
      </MobilePageWrapper>
    </StackPage>
  );
}

/** A connection may never come up, so a long wait says so instead of spinning on. */
const connecting = (
  <PaneLoading
    label="Connecting to the computer"
    what="the connection"
    inline
    stallAfterMs={20_000}
  />
);

function WorkContent({
  hostId,
  name,
  entries,
  bots,
  computers,
  selectedHostId,
  onSelectHost,
  workspacesNote,
  activityNote,
}: {
  hostId: string | null;
  name: string;
  entries: LocalWorkspaceEntry[];
  bots: BotRecord[];
  computers: ReturnType<typeof computerDevicesOf>;
  selectedHostId: string;
  onSelectHost: (id: string) => void;
  workspacesNote: ReactNode;
  activityNote: ReactNode;
}) {
  const stack = useStack();
  const live = useLiveHost(hostId);
  const sessionsById = useSessionRegistry((s) => s.sessionsById);
  const [inspect, setInspect] = useState(false);
  const items = hostId ? [{ id: hostId, name }] : [];
  const { groups, count } = groupWorkspaceAgents(
    { items },
    new Map(hostId ? [[hostId, { sessions: sessionsForHost(hostId, live) }]] : []),
  );

  // Catalog records carry no paths. Only a host-supplied root may open the folder browser.
  const rows: WorkbenchRow[] = (live.status?.folders ?? []).map((path) => {
    const title = path.split(/[\\/]/).filter(Boolean).pop() || path;
    return {
      id: JSON.stringify([hostId, path]),
      title,
      detail: name,
      icon: <WorkspaceDot seed={title} />,
      onOpen: () =>
        hostId &&
        stack?.push({
          key: JSON.stringify(["folder", hostId, path]),
          title,
          render: () => <RemoteFolderScreen hostId={hostId} path={path} />,
        }),
    };
  });
  for (const entry of entries) {
    if (entry.archived) continue;
    rows.push({
      id: entry.id,
      title: entry.name,
      icon: null,
      onOpen: () => {},
      content: (
        <NavRow still className="gap-2 px-1.5">
          <WorkspaceDot seed={entry.name} />
          <NavRowLabel>{entry.name}</NavRowLabel>
        </NavRow>
      ),
    });
  }

  const botRows: WorkbenchRow[] = bots.map((bot) => {
    const botHost = computers.find((device) => device.id === bot.deviceId);
    const hostLabel = botHost?.name || bot.deviceName || bot.deviceId;
    const online = Boolean(botHost?.online && botHost?.remote_control);
    const statusLabel = online ? "Online" : "Offline";
    const sessionStatus = sessionsById[bot.sessionId]?.status;
    const statusDot: WorkbenchRow["statusDot"] =
      sessionStatus === "working"
        ? "running"
        : sessionStatus === "needs_you"
          ? "waiting"
          : undefined;
    return {
      id: bot.botId,
      title: bot.name,
      detail: `${hostLabel}, ${statusLabel}`,
      icon: (
        <Text bare tone="muted" className="flex">
          <Bot aria-hidden />
        </Text>
      ),
      statusDot,
      trailingBadge: (
        <span className="flex shrink-0 items-center gap-1.5 pr-1">
          <Text size="caption" tone="muted" className="max-w-28">
            {hostLabel}
          </Text>
          <Badge tone={online ? "green" : "amber"}>{statusLabel}</Badge>
        </span>
      ),
      onOpen: () =>
        stack?.push({
          key: `bot:${bot.botId}`,
          title: bot.name,
          render: () => <MobileBotThreadScreen botId={bot.botId} />,
        }),
    };
  });

  return (
    <StackPage className="flex min-h-0 flex-col pt-(--inset-top)">
      {computers.length > 1 ? (
        <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border/60 px-3 py-1.5">
          <div className="flex min-w-0 items-center gap-1.5">
            <Text bare tone="muted" className="flex shrink-0">
              <Laptop aria-hidden />
            </Text>
            <Text size="caption" tone="muted">
              Computer
            </Text>
          </div>
          <DropdownMenu>
            <MenuTrigger label={name} />
            <DropdownMenuContent align="end" data-misty-layer-portal>
              {computers.map((computer) => {
                const status = !computer.remote_control
                  ? "Remote control off"
                  : computer.online
                    ? "Online"
                    : "Offline";
                const label = `${computer.name || computer.id} (${status})`;
                return (
                  <MenuItem
                    key={computer.id}
                    label={label}
                    data-selected={computer.id === selectedHostId ? "true" : undefined}
                    onSelect={() => onSelectHost(computer.id)}
                  />
                );
              })}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      ) : null}
      <WorkSidebarList
        workspaces={{
          id: "workspaces",
          title: "Workspaces",
          rows,
          empty: workspacesNote || "No workspaces yet.",
        }}
        activityCount={count}
        activity={{
          id: "activity",
          title: "Activity",
          rows: [],
          notice: (
            <WorkspaceAgentGroups
              groups={groups}
              renderRow={(row) => <AgentRowButton row={row} onOpen={() => setInspect(true)} />}
            />
          ),
          empty:
            count === 0
              ? activityNote ||
                live.error ||
                (live.streaming
                  ? "No active sessions or bots."
                  : hostId
                    ? live.status
                      ? "Live activity unavailable."
                      : connecting
                    : undefined)
              : undefined,
        }}
        bots={{
          id: "bots",
          title: "Bots",
          rows: botRows,
          empty: "No remote Bots yet.",
        }}
      />
      {inspect && hostId && live.streaming && (
        <LiveHostPanel live={live} name={name} hostId={hostId} onClose={() => setInspect(false)} />
      )}
    </StackPage>
  );
}

export function WorkScreen() {
  const { user } = useAuth();
  const selected = useMobileNavigation((s) => s.tab === "work" && !s.searchOpen);
  const devices = useHostsStore((s) => s.devices);
  const activeHostId = useHostsStore((s) => s.activeHostId);
  const setActiveHost = useHostsStore((s) => s.setActiveHost);
  const load = useHostsStore((s) => s.load);
  const loaded = useHostsStore((s) => s.loaded);
  const deviceError = useHostsStore((s) => s.error);
  const botsById = useBotsStore((s) => s.botsById);
  const [entries, setEntries] = useState<LocalWorkspaceEntry[]>([]);
  const [failure, setFailure] = useState("");
  const [loadingWorkspaces, setLoadingWorkspaces] = useState(true);
  const [visible, setVisible] = useState(!document.hidden);
  const connection = useSyncExternalStore(onRealtimeConnection, realtimeConnectionId);

  useEffect(() => {
    const change = () => setVisible(!document.hidden);
    document.addEventListener("visibilitychange", change);
    return () => document.removeEventListener("visibilitychange", change);
  }, []);

  const active = selected && visible;
  const accountId = user?.id ?? "";

  useEffect(() => {
    if (!active) return;
    let current = true;
    installRemoteControlRealtime();
    void load();
    void fetchWorkMetadata<{ workspaces: LocalWorkspaceEntry[] }>()
      .then((snapshot) => {
        if (!current) return;
        setEntries(
          mergeWorkspaces([], Array.isArray(snapshot?.workspaces) ? snapshot.workspaces : []),
        );
        setFailure("");
        setLoadingWorkspaces(false);
        void hydrateMobileBots(accountId);
      })
      .catch((reason) => {
        if (current) {
          setEntries([]);
          setFailure(errorText(reason));
          setLoadingWorkspaces(false);
        }
        void hydrateMobileBots(accountId);
      });
    return () => {
      current = false;
    };
  }, [active, load, connection, accountId]);

  const computers = computerDevicesOf(devices);
  const host = activeHostId
    ? computers.find((device) => device.id === activeHostId)
    : computers.find((device) => device.is_main);
  const hostId =
    active && connection && !deviceError && host?.online && host.remote_control ? host.id : null;
  const activityNote =
    deviceError ||
    (!loaded ? (
      <PaneLoading label="Loading devices" inline />
    ) : !host ? (
      "No device selected."
    ) : !host.online ? (
      "Device offline"
    ) : !host.remote_control ? (
      "Remote control off"
    ) : !connection ? (
      connecting
    ) : (
      ""
    ));

  const ownerBots = useMemo(
    () =>
      Object.values(botsById)
        .filter(
          (bot) =>
            !bot.archived &&
            (!accountId || !bot.account || bot.account === "local" || bot.account === accountId),
        )
        .sort((a, b) => b.updatedAt - a.updatedAt),
    [botsById, accountId],
  );

  return (
    <WorkContent
      key={JSON.stringify([hostId, connection])}
      hostId={hostId}
      name={host?.name || "Device"}
      entries={entries}
      bots={ownerBots}
      computers={computers}
      selectedHostId={host?.id ?? ""}
      onSelectHost={(id) => setActiveHost(id)}
      workspacesNote={
        loadingWorkspaces ? <PaneLoading label="Loading workspaces" inline /> : failure
      }
      activityNote={activityNote}
    />
  );
}
