import { normalizeDeviceKind, type DeviceKind } from "@/features/environment";
import { useEnvironmentStore } from "@/features/environment";
import { useSessionRegistry } from "@/features/sessions";

export type ThreadDeviceKind = DeviceKind;

export interface ThreadDeviceOption {
  deviceId: string;
  label: string;
  kind: ThreadDeviceKind;
  online: boolean;
  remoteControl?: boolean;
  cloudVmKeyExpired?: boolean;
}

export interface ThreadDeviceResolution {
  deviceId: string;
  device: ThreadDeviceOption | null;
  source: "session" | "workspace_default" | "local";
  executable: boolean;
  blockedReason?: string;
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
  const sessionOverride = sessionId
    ? useEnvironmentStore.getState().sessionOverrides[sessionId]?.deviceId
    : undefined;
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

  if (normalizeDeviceKind(device.kind) === "remote" && device.remoteControl === false) {
    return {
      deviceId: targetId,
      device,
      source,
      executable: false,
      blockedReason: `Remote control is disabled on "${device.label}".`,
    };
  }

  if (normalizeDeviceKind(device.kind) === "remote" && device.cloudVmKeyExpired) {
    return {
      deviceId: targetId,
      device,
      source,
      executable: false,
      blockedReason: `Remote host "${device.label}" key expired. Reconnect the device or pick another one.`,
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
  useEnvironmentStore.getState().setSessionDevice(sessionId, targetDeviceId);
  useSessionRegistry.getState().switchSessionDevice(sessionId, targetDeviceId, targetDeviceName);
}
