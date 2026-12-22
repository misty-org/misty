import { invoke } from "@/native/invoke";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export interface ProfileCookieImportMeta {
  sourceId: string;
  browser: string;
  imported: number;
  importedAt: number;
  domains: string[];
}

export interface NamedBrowserProfile {
  id: string;
  name: string;
  /** Exact 64 lowercase hex characters matching Rust `profile_store::data_store_identifier`. */
  dataStoreIdentifier: string;
  clonedFromId?: string;
  createdAt: number;
  updatedAt: number;
  lastCookieImport?: ProfileCookieImportMeta;
}

export interface CookieBrowserSource {
  id: string;
  browser: string;
  profileName: string;
  dbPath: string;
  kind: string;
  available: boolean;
}

export interface BrowserCookieImportRequest {
  sourceId: string;
  domains?: string[];
  profileId: string;
}

export interface CookieImportResult {
  sourceId: string;
  browser: string;
  imported: number;
  skipped: number;
  domains: string[];
}

const MAX_PROFILES = 24;
const MAX_NAME_LENGTH = 48;
const HEX_64 = /^[0-9a-f]{64}$/;
const BIDI_OR_CONTROL = /[\p{Cc}\u202a-\u202e\u2066-\u2069]/u;
const empty: NamedBrowserProfile[] = [];

export function browserProfileScope(account: string, profileId: string): string {
  return JSON.stringify([account, profileId]);
}

export function isValidDataStoreIdentifier(value: string): boolean {
  return typeof value === "string" && HEX_64.test(value);
}

export function generateDataStoreIdentifier(): string {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

export function validateBrowserProfileName(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || Array.from(trimmed).length > MAX_NAME_LENGTH) return null;
  if (BIDI_OR_CONTROL.test(trimmed)) return null;
  return trimmed;
}

function normalizeProfiles(raw: unknown): NamedBrowserProfile[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out: NamedBrowserProfile[] = [];
  const seenIds = new Set<string>();
  const seenNames = new Set<string>();
  const seenStores = new Set<string>();
  for (const item of raw) {
    if (out.length >= MAX_PROFILES) break;
    if (!item || typeof item !== "object") continue;
    const row = item as Partial<NamedBrowserProfile>;
    const name = typeof row.name === "string" ? validateBrowserProfileName(row.name) : null;
    if (
      typeof row.id !== "string" ||
      !row.id.trim() ||
      seenIds.has(row.id) ||
      !name ||
      seenNames.has(name.toLowerCase()) ||
      typeof row.dataStoreIdentifier !== "string" ||
      !isValidDataStoreIdentifier(row.dataStoreIdentifier) ||
      seenStores.has(row.dataStoreIdentifier)
    ) {
      continue;
    }
    seenIds.add(row.id);
    seenNames.add(name.toLowerCase());
    seenStores.add(row.dataStoreIdentifier);
    out.push({
      id: row.id.trim(),
      name,
      dataStoreIdentifier: row.dataStoreIdentifier,
      ...(typeof row.clonedFromId === "string" && row.clonedFromId.trim()
        ? { clonedFromId: row.clonedFromId.trim() }
        : {}),
      createdAt:
        typeof row.createdAt === "number" && Number.isFinite(row.createdAt) ? row.createdAt : 0,
      updatedAt:
        typeof row.updatedAt === "number" && Number.isFinite(row.updatedAt) ? row.updatedAt : 0,
      ...(row.lastCookieImport && typeof row.lastCookieImport === "object"
        ? { lastCookieImport: row.lastCookieImport }
        : {}),
    });
  }
  return out;
}

const storage = createDeviceSettingMap<NamedBrowserProfile[]>({
  scope: "browser.named-profiles.v1",
  normalize: normalizeProfiles,
});

export function useBrowserProfiles(scope: string | undefined): NamedBrowserProfile[] {
  return storage.useEntry(scope) ?? empty;
}

export function getBrowserProfiles(scope: string): NamedBrowserProfile[] {
  return storage.get(scope) ?? empty;
}

export const browserProfilesReady = () => storage.ready();

export function createBrowserProfile(scope: string, rawName: string): NamedBrowserProfile {
  const name = validateBrowserProfileName(rawName);
  if (!name) {
    throw new Error("Enter a valid profile name (1 to 48 characters).");
  }
  const existing = getBrowserProfiles(scope);
  if (existing.length >= MAX_PROFILES) {
    throw new Error(`You can create up to ${MAX_PROFILES} browser profiles.`);
  }
  if (existing.some((p) => p.name.toLowerCase() === name.toLowerCase())) {
    throw new Error("A browser profile with that name already exists.");
  }
  const now = Date.now();
  const created: NamedBrowserProfile = {
    id: `bp-${crypto.randomUUID()}`,
    name,
    dataStoreIdentifier: generateDataStoreIdentifier(),
    createdAt: now,
    updatedAt: now,
  };
  storage.set(scope, (prev = empty) => [...prev, created]);
  return created;
}

export function cloneBrowserProfile(
  scope: string,
  sourceId: string,
  requestedName?: string,
): NamedBrowserProfile {
  const existing = getBrowserProfiles(scope);
  const source = existing.find((p) => p.id === sourceId);
  if (!source) throw new Error("Source browser profile not found.");
  if (existing.length >= MAX_PROFILES) {
    throw new Error(`You can create up to ${MAX_PROFILES} browser profiles.`);
  }

  let candidate = requestedName ? validateBrowserProfileName(requestedName) : null;
  if (requestedName && !candidate) {
    throw new Error("Enter a valid profile name (1 to 48 characters).");
  }
  if (!candidate) {
    const base = source.name.slice(0, MAX_NAME_LENGTH - 8).trim();
    candidate = `${base} copy`;
    let suffix = 2;
    while (existing.some((p) => p.name.toLowerCase() === candidate!.toLowerCase())) {
      candidate = `${base} copy ${suffix}`;
      suffix += 1;
    }
  } else if (existing.some((p) => p.name.toLowerCase() === candidate!.toLowerCase())) {
    throw new Error("A browser profile with that name already exists.");
  }

  const now = Date.now();
  const cloned: NamedBrowserProfile = {
    id: `bp-${crypto.randomUUID()}`,
    name: candidate,
    dataStoreIdentifier: generateDataStoreIdentifier(),
    clonedFromId: source.id,
    createdAt: now,
    updatedAt: now,
    ...(source.lastCookieImport
      ? {
          lastCookieImport: {
            ...source.lastCookieImport,
            imported: 0,
            importedAt: 0,
          },
        }
      : {}),
  };
  storage.set(scope, (prev = empty) => [...prev, cloned]);
  return cloned;
}

export function renameBrowserProfile(scope: string, id: string, rawName: string): void {
  const name = validateBrowserProfileName(rawName);
  if (!name) throw new Error("Enter a valid profile name (1 to 48 characters).");
  const existing = getBrowserProfiles(scope);
  if (existing.some((p) => p.id !== id && p.name.toLowerCase() === name.toLowerCase())) {
    throw new Error("A browser profile with that name already exists.");
  }
  storage.set(scope, (prev = empty) =>
    prev.map((item) => (item.id === id ? { ...item, name, updatedAt: Date.now() } : item)),
  );
}

export function removeBrowserProfile(scope: string, id: string): void {
  storage.set(scope, (prev = empty) => prev.filter((item) => item.id !== id));
}

export function recordProfileCookieImport(
  scope: string,
  id: string,
  meta: ProfileCookieImportMeta,
): void {
  storage.set(scope, (prev = empty) =>
    prev.map((item) =>
      item.id === id ? { ...item, lastCookieImport: meta, updatedAt: Date.now() } : item,
    ),
  );
}

export function listCookieBrowserSources(): Promise<CookieBrowserSource[]> {
  return invoke<CookieBrowserSource[]>("browser_cookies_sources");
}

export function importBrowserCookies(
  request: BrowserCookieImportRequest,
): Promise<CookieImportResult> {
  return invoke<CookieImportResult>("browser_cookies_import", { request });
}
