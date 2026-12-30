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
