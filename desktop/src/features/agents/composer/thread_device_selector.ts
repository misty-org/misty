import type { ReachableDeviceOption } from "@misty/work/devices/device_picker";
import { sessionDevices, type DeviceKind } from "@/features/environment";
import { useSessionRegistry } from "@/features/sessions";

export type ThreadDeviceKind = DeviceKind;

export interface ThreadDeviceOption {
  deviceId: string;
  label: string;
  kind: ThreadDeviceKind;
  online: boolean;
  remoteControl?: boolean;
}

export interface ThreadDeviceResolution {
  deviceId: string;
  device: ThreadDeviceOption | null;
  source: "session" | "workspace_default" | "local";
  executable: boolean;
  blockedReason?: string;
}

export interface ReachableThreadDeviceResolution {
  selectedDeviceId: string | null;
  option: ReachableDeviceOption | null;
  label: string;
  canSend: boolean;
  reason?: string;
}

function normalizeDeviceId(
  raw: string | null | undefined,
  currentDesktopId: string | null,
): string | null {
  const trimmed = raw?.trim();
  if (!trimmed) return null;
  if (trimmed === "local") return currentDesktopId ?? "local";
  if (trimmed.startsWith("device:")) return trimmed.slice(7).trim() || null;
  return trimmed;
}

/**
 * Resolves the active execution device strictly from `listReachableDevices` output.
 * NEVER ranks computers and NEVER auto-switches to another computer when the chosen device
 * becomes unreachable: shows `"Choose a device"`, keeps draft text, and disables Send.
 */
export function resolveReachableThreadDevice(params: {
  sessionId?: string;
  defaultDeviceId?: string | null;
  currentDesktopDeviceId?: string | null;
  reachable: readonly ReachableDeviceOption[];
}): ReachableThreadDeviceResolution {
  const { sessionId, defaultDeviceId, currentDesktopDeviceId = null, reachable } = params;
  const sessionOverride = sessionId ? sessionDevices.get(sessionId) : undefined;
  const registryDevice = sessionId
    ? useSessionRegistry.getState().sessionsById[sessionId]?.activeDeviceId
    : undefined;

  const chosenId = normalizeDeviceId(
    sessionOverride || registryDevice || defaultDeviceId,
    currentDesktopDeviceId,
  );

  if (!chosenId) {
    return {
      selectedDeviceId: null,
      option: null,
      label: "Choose a device",
      canSend: false,
      reason: "Choose a device",
    };
  }

  const match = reachable.find((item) => item.device.device_id === chosenId) ?? null;
  if (!match) {
    return {
      selectedDeviceId: null,
      option: null,
      label: "Choose a device",
      canSend: false,
      reason: "Chosen device is unreachable. Choose a device.",
    };
  }

  if (!match.eligible) {
    return {
      selectedDeviceId: match.device.device_id,
      option: match,
      label: match.device.name || match.device.device_id,
      canSend: false,
      reason: match.unmetReasons[0] ?? "Prerequisites are not met on this device.",
    };
  }

  return {
    selectedDeviceId: match.device.device_id,
    option: match,
    label: match.device.name || match.device.device_id,
    canSend: true,
  };
}

/**
 * Resolves the active execution device for a single branch/worktree thread.
 *
 * Invariants:
 * - A workspace does NOT belong to one device; `workspaceDefaultHostId` is only a
 *   suggestion for new threads.
 * - NEVER silently falls back to another device if the selected device is offline,
 *   missing, or unauthorized.
 */
export function resolveThreadDevice(
  sessionId: string | undefined,
  workspaceDefaultHostId: string | undefined,
  availableDevices: readonly ThreadDeviceOption[],
): ThreadDeviceResolution {
  const sessionOverride = sessionId ? sessionDevices.get(sessionId) : undefined;
  const registryDevice = sessionId
    ? useSessionRegistry.getState().sessionsById[sessionId]?.activeDeviceId
    : undefined;

  const explicitSessionDevice = sessionOverride || registryDevice;
  const targetId = explicitSessionDevice || workspaceDefaultHostId || "local";
  const source: ThreadDeviceResolution["source"] = explicitSessionDevice
    ? "session"
    : workspaceDefaultHostId && workspaceDefaultHostId !== "local"
      ? "workspace_default"
      : "local";

  const device = availableDevices.find((d) => d.deviceId === targetId) ?? null;

  if (!device) {
    return {
      deviceId: targetId,
      device: null,
      source,
      executable: false,
      blockedReason: `Selected device "${targetId}" is not available. Choose another device explicitly.`,
    };
  }

  if (!device.online) {
    return {
      deviceId: targetId,
      device,
      source,
      executable: false,
      blockedReason: `Device "${device.label}" is offline. Misty will not silently fall back to another device.`,
    };
  }

  if (device.kind === "remote" && device.remoteControl === false) {
    return {
      deviceId: targetId,
      device,
      source,
      executable: false,
      blockedReason: `Remote control is disabled on "${device.label}".`,
    };
  }

  return {
    deviceId: targetId,
    device,
    source,
    executable: true,
  };
}

/**
 * Switches the execution device for one thread (`sessionId`) without affecting
 * any sibling threads in the same workspace.
 */
export function selectThreadDevice(
  sessionId: string,
  targetDeviceId: string,
  targetDeviceName?: string,
): void {
  sessionDevices.set(sessionId, targetDeviceId);
  useSessionRegistry.getState().switchSessionDevice(sessionId, targetDeviceId, targetDeviceName);
}
