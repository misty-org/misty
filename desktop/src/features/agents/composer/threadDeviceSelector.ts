import type { ReachableDeviceOption } from "@misty/core/devices/devicePicker";
import { sessionDevices } from "@features/settings/environment";
import { useSessionRegistry } from "@features/agents/sessions";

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
