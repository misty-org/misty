import { computerDevicesOf, useHostsStore } from "@/features/account/remote_devices";
import {
  useSessionRegistry,
  type AgentSession,
  type UnifiedSessionStatus,
} from "@/features/sessions";
import { useBotControllerStore } from "./bot_controller";

export interface SyncedWorkspaceRef {
  workspaceId: string;
  name: string;
  deviceId: string;
  deviceName?: string;
  folder?: string;
}

export interface BotCatalogWorkspace {
  workspaceId: string;
  name: string;
  deviceId: string;
  deviceName: string;
  folder?: string;
  label: string;
}

export interface BotCatalogDevice {
  deviceId: string;
  name: string;
  online: boolean;
  remoteControl: boolean;
  shellOnly: boolean;
}

export interface BotCatalogSession {
  sessionId: string;
  workspaceId: string;
  workspaceName: string;
  deviceId: string;
  deviceName: string;
  agentName: string;
  provider: string;
  status: UnifiedSessionStatus;
  shellOnly: boolean;
}

export interface BotAuthorizedCatalog {
  workspaces: BotCatalogWorkspace[];
  devices: BotCatalogDevice[];
  sessions: BotCatalogSession[];
  memorySummary: {
    turnCount: number;
    delegationCount: number;
    activeScheduleCount: number;
  };
}

/**
 * Account-wide authorized catalog discovery for a Bot.
 * - Preserves distinct IDs for same-named workspaces across different devices
 *   (e.g. `"Orbit"` on Device A vs `"Orbit"` on Device B).
 * - Resolves online remote computers (`computerDevicesOf(hosts)`).
 * - Resolves active agent sessions (`useSessionRegistry`).
 * - Labels shell-only targets separately so Bots never confuse raw SSH/PTY shells
 *   with structured agent workspaces.
 */
export function discoverBotCatalog(input: {
  account: string;
  botId?: string;
  hosts?: ReturnType<typeof useHostsStore.getState>["devices"];
  sessions?: AgentSession[];
  syncedWorkspaces?: readonly SyncedWorkspaceRef[];
}): BotAuthorizedCatalog {
  const hosts = input.hosts ?? useHostsStore.getState().devices;
  const computers = computerDevicesOf(hosts);
  const deviceNameById = new Map<string, string>();
  const devices: BotCatalogDevice[] = computers.map((host) => {
    const name = host.name?.trim() || host.id;
    deviceNameById.set(host.id, name);
    return {
      deviceId: host.id,
      name,
      online: Boolean(host.online),
      remoteControl: Boolean(host.remote_control),
      shellOnly: false,
    };
  });

  const rawSessions =
    input.sessions ??
    Object.values(useSessionRegistry.getState().sessionsById).filter(
      (s) => !s.archived && (!input.account || s.account === input.account),
    );

  const sessions: BotCatalogSession[] = rawSessions
    .filter((s) => !s.archived)
    .map((s) => {
      const isShellOnly =
        s.bindings.length > 0 && s.bindings.every((b) => b.kind === "terminal_pty") && !s.provider;
      return {
        sessionId: s.sessionId,
        workspaceId: s.workspaceId,
        workspaceName: s.workspaceName,
        deviceId: s.activeDeviceId,
        deviceName: s.activeDeviceName || deviceNameById.get(s.activeDeviceId) || s.activeDeviceId,
        agentName: s.agentName,
        provider: s.provider,
        status: s.status,
        shellOnly: isShellOnly,
      };
    });

  // Preserve distinct `(workspaceId, deviceId)` entries; never collapse same-named workspaces!
  const workspaceMap = new Map<string, BotCatalogWorkspace>();
  for (const ws of input.syncedWorkspaces ?? []) {
    const key = `${ws.deviceId}::${ws.workspaceId}`;
    const deviceName = ws.deviceName?.trim() || deviceNameById.get(ws.deviceId) || ws.deviceId;
    workspaceMap.set(key, {
      workspaceId: ws.workspaceId,
      name: ws.name,
      deviceId: ws.deviceId,
      deviceName,
      folder: ws.folder,
      label: `${ws.name} (${deviceName})`,
    });
  }
  for (const sess of sessions) {
    if (sess.workspaceId.startsWith("bot:")) continue;
    const key = `${sess.deviceId}::${sess.workspaceId}`;
    if (!workspaceMap.has(key)) {
      workspaceMap.set(key, {
        workspaceId: sess.workspaceId,
        name: sess.workspaceName,
        deviceId: sess.deviceId,
        deviceName: sess.deviceName,
        label: `${sess.workspaceName} (${sess.deviceName})`,
      });
    }
  }

  const controllerState = useBotControllerStore.getState();
  const turnCount = input.botId
    ? (controllerState.threadsByBotId[input.botId]?.runs.length ?? 0)
    : 0;
  const delegationCount = input.botId
    ? Object.values(controllerState.delegationsById).filter((d) => d.botId === input.botId).length
    : Object.keys(controllerState.delegationsById).length;
  const activeScheduleCount = input.botId
    ? Object.values(controllerState.schedulesById).filter(
        (s) => s.botId === input.botId && s.enabled,
      ).length
    : Object.values(controllerState.schedulesById).filter((s) => s.enabled).length;

  return {
    workspaces: [...workspaceMap.values()],
    devices,
    sessions,
    memorySummary: {
      turnCount,
      delegationCount,
      activeScheduleCount,
    },
  };
}
