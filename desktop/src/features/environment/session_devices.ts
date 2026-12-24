import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

/** The computer a person picked for one chat, or for a chat they haven't started yet. */
export const sessionDevices = createDeviceSettingMap<string>({
  scope: "misty.session-devices",
  normalize: (saved) => (typeof saved === "string" && saved.trim() ? saved.trim() : undefined),
});

/** The owner's persisted default computer per account, surviving desktop restarts. */
export const defaultAccountDevices = createDeviceSettingMap<string>({
  scope: "misty.default-account-devices",
  normalize: (saved) => (typeof saved === "string" && saved.trim() ? saved.trim() : undefined),
});

const DEFAULT_SCOPE_FALLBACK = "default";

function scopeForAccount(accountId: string | null | undefined): string {
  const trimmed = accountId?.trim();
  return trimmed || DEFAULT_SCOPE_FALLBACK;
}

export function readPersistedDefaultDevice(accountId?: string | null): string | undefined {
  if (typeof defaultAccountDevices?.get !== "function") return undefined;
  return defaultAccountDevices.get(scopeForAccount(accountId));
}

export function persistDefaultDevice(deviceId: string | null, accountId?: string | null): void {
  if (typeof defaultAccountDevices?.set !== "function") return;
  const trimmed = deviceId?.trim() || undefined;
  defaultAccountDevices.set(scopeForAccount(accountId), trimmed);
}
