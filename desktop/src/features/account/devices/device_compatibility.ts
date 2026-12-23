import type { AccountDeviceRow } from "@/features/account/api/account_types";

export interface UnifiedDevice {
  id: string;
  name: string;
  platform: string;
  isCurrent: boolean;
  isComputer: boolean;
  online: boolean;
  isMain: boolean;
  lastSeenAt?: string;
}

export interface DeviceCompatibility {
  runnable: boolean;
  reason?: string;
}

const PHONE_PLATFORMS = new Set(["ios", "android", "iphone", "ipad", "mobile", "phone"]);

/**
 * True when the device is a desktop/computer capable of running `misty-agents`
 * and coding agent CLIs (Claude, Codex, Gemini, OpenCode, Grok).
 * Phones are viewer/controller only.
 */
export function isComputerPlatform(platform: string | undefined): boolean {
  if (!platform) return true;
  return !PHONE_PLATFORMS.has(platform.trim().toLowerCase());
}

/**
 * Maps a server-backed `AccountDeviceRow` into the unified ephemeral device model
 * (no `local` vs `remote` split — `"This device"` simply matches `currentDeviceId`).
 */
export function toUnifiedDevice(
  device: AccountDeviceRow,
  currentDeviceId: string | null,
): UnifiedDevice {
  const isCurrent = Boolean(currentDeviceId && device.id === currentDeviceId);
  return {
    id: device.id,
    name: device.name || device.id,
    platform: device.platform || "computer",
    isCurrent,
    isComputer: isComputerPlatform(device.platform),
    online: isCurrent || Boolean(device.online),
    isMain: Boolean(device.is_main),
    lastSeenAt: device.last_seen_at,
  };
}

/**
 * Lists all signed-in devices uniformly, sorting current first, then main,
 * then computers before phones, then online before offline, then name.
 */
export function listUnifiedDevices(
  devices: readonly AccountDeviceRow[],
  currentDeviceId: string | null,
): UnifiedDevice[] {
  return devices
    .map((device) => toUnifiedDevice(device, currentDeviceId))
    .sort(
      (a, b) =>
        Number(b.isCurrent) - Number(a.isCurrent) ||
        Number(b.isMain) - Number(a.isMain) ||
        Number(b.isComputer) - Number(a.isComputer) ||
        Number(b.online) - Number(a.online) ||
        a.name.localeCompare(b.name),
    );
}

/**
 * Returns online computer devices eligible to run Workspaces or Bots.
 */
export function compatibleComputers(
  devices: readonly AccountDeviceRow[],
  currentDeviceId: string | null,
): UnifiedDevice[] {
  return listUnifiedDevices(devices, currentDeviceId).filter((d) => d.isComputer && d.online);
}

/**
 * Single authoritative compatibility rule for running a Workspace agent or Bot
 * on a signed-in device. Offline or revoked devices stay read-only until the
 * user swaps to another compatible computer (no silent fallback).
 */
export function checkDeviceRunnable(
  device: UnifiedDevice | undefined,
  options?: {
    engine?: string;
    installedEngines?: readonly string[];
  },
): DeviceCompatibility {
  if (!device) {
    return {
      runnable: false,
      reason: "Device is offline or removed. Swap device to continue.",
    };
  }
  if (!device.isComputer) {
    return {
      runnable: false,
      reason: `"${device.name}" is a phone and cannot host agent runs.`,
    };
  }
  if (!device.online) {
    return {
      runnable: false,
      reason: `"${device.name}" is offline (read-only). Swap device to continue.`,
    };
  }
  if (
    options?.engine &&
    options.installedEngines &&
    options.installedEngines.length > 0 &&
    !options.installedEngines.some((id) => id.toLowerCase() === options.engine!.toLowerCase())
  ) {
    return {
      runnable: false,
      reason: `"${options.engine}" is not installed on "${device.name}".`,
    };
  }
  return { runnable: true };
}
