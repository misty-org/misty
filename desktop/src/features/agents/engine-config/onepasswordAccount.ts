import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";

export interface OnePasswordAccountSelection {
  account: string;
  updatedAt: number;
}

const VALID_ACCOUNT_RE = /^[A-Za-z0-9][A-Za-z0-9._@-]{0,127}$/;

function normalizeSelection(raw: unknown): OnePasswordAccountSelection | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const item = raw as Partial<OnePasswordAccountSelection>;
  if (typeof item.account !== "string" || !VALID_ACCOUNT_RE.test(item.account.trim())) {
    return undefined;
  }
  return {
    account: item.account.trim(),
    updatedAt:
      typeof item.updatedAt === "number" && Number.isFinite(item.updatedAt) ? item.updatedAt : 0,
  };
}

/** One account for every agent, kept under the key this setting has always had. */
const key = "default";

const storage = createDeviceSettingMap<OnePasswordAccountSelection | null>({
  scope: "shell.onepassword-account.v1",
  normalize: (raw) => (raw === null ? null : normalizeSelection(raw)),
});

export function useOnePasswordAccount(): string | null {
  return storage.useEntry(key)?.account ?? null;
}

export function setOnePasswordAccount(account: string | null): boolean {
  if (account === null) {
    storage.set(key, null);
    return true;
  }
  const trimmed = account.trim();
  if (!VALID_ACCOUNT_RE.test(trimmed)) return false;
  storage.set(key, { account: trimmed, updatedAt: Date.now() });
  return true;
}
