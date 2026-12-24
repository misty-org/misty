import {
  listReachableDevices,
  type DevicePickerRequirements,
  type ReachableDeviceOption,
} from "@misty/work/devices/device_picker";
import { trustedDevice } from "@misty/work/devices/device_rows";
import type { DeviceCapabilities } from "@misty/work/devices/device_trust_types";
import type { AccountDeviceRow } from "@/features/account/api/account_types";

export interface UnifiedDevice {
  id: string;
  name: string;
  platform: string;
  isCurrent: boolean;
  isComputer: boolean;
  online: boolean;
  hostOnline: boolean;
  remoteControl: boolean;
  isMain: boolean;
  confirmedAt: string | null;
  revokedAt: string | null;
  capabilities?: DeviceCapabilities;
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
 * Maps a server-backed `AccountDeviceRow` into the unified device model
 * (`isCurrent` matches `currentDeviceId`; `isMain` reads `device.main`).
 */
export function toUnifiedDevice(
  device: AccountDeviceRow,
  currentDeviceId: string | null,
): UnifiedDevice {
  const isCurrent = Boolean(currentDeviceId && device.id === currentDeviceId);
  const hostOnline =
    isCurrent ||
    (device.host_online !== undefined ? Boolean(device.host_online) : Boolean(device.online));
  return {
    id: device.id,
    name: device.name || device.id,
    platform: device.platform || "computer",
    isCurrent,
    isComputer: isComputerPlatform(device.platform),
    online: isCurrent || Boolean(device.online),
    hostOnline,
    remoteControl: Boolean(device.remote_control),
    isMain: Boolean(device.main),
    confirmedAt: device.confirmed_at ?? null,
    revokedAt: device.revoked_at ?? null,
    capabilities: device.capabilities && trustedDevice(device).capabilities,
    lastSeenAt: device.last_seen_at,
  };
}

/**
 * Lists all signed-in devices in their original order (never ranked or reordered).
 */
export function listUnifiedDevices(
  devices: readonly AccountDeviceRow[],
  currentDeviceId: string | null,
): UnifiedDevice[] {
  return devices.map((device) => toUnifiedDevice(device, currentDeviceId));
}

/**
 * Lists ONLY reachable runnable computers (`host_online && remote_control`, or the current computer)
 * in their original order using `@misty/work/devices/device_picker`.
 * NEVER ranks computers and NEVER auto-picks one.
 */
export function listReachableComputers(
  devices: readonly AccountDeviceRow[],
  requirements: DevicePickerRequirements = {},
): ReachableDeviceOption[] {
  const trusted = devices.map(trustedDevice);
  return listReachableDevices(trusted, requirements);
}

/**
 * Returns ONLY reachable runnable computer devices (`host_online && remote_control`, or the
 * current desktop computer) in their original order, without ranking or auto-picking.
 */
export function compatibleComputers(
  devices: readonly AccountDeviceRow[],
  currentDeviceId: string | null,
  requirements: Omit<DevicePickerRequirements, "currentDesktopDeviceId"> = {},
): UnifiedDevice[] {
  const reachable = listReachableComputers(devices, {
    ...requirements,
    currentDesktopDeviceId: currentDeviceId,
  });
  const byId = new Map(devices.map((device) => [device.id, device]));
  return reachable.flatMap((entry) => {
    const raw = byId.get(entry.device.device_id);
    return raw ? [toUnifiedDevice(raw, currentDeviceId)] : [];
  });
}

/**
 * Single authoritative compatibility rule for running a Workspace agent or Bot
 * on a signed-in device. Offline, unconfirmed, revoked, or remote-control-off devices stay
 * read-only until the user explicitly chooses another computer (no silent fallback).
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
  if (device.revokedAt) {
    return {
      runnable: false,
      reason: `"${device.name}" was removed. Swap device to continue.`,
    };
  }
  if (!device.isComputer) {
    return {
      runnable: false,
      reason: `"${device.name}" is a phone and cannot host agent runs.`,
    };
  }
  if (!device.isCurrent && !device.hostOnline) {
    return {
      runnable: false,
      reason: `"${device.name}" is offline (read-only). Swap device to continue.`,
    };
  }
  if (!device.isCurrent && !device.remoteControl) {
    return {
      runnable: false,
      reason: `Remote control is off on "${device.name}".`,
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
