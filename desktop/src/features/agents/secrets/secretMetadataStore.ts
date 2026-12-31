/**
 * Single local-only metadata store for sealed secrets on this computer (never synced, never stores values):
 * tracks version numbers, rotation timestamps, allowed egress domains (mirrored to workflows.db for enforcement),
 * and environment scopes. Shared by SecretsPage and AgentProposalAndSecretCards.
 */

export type SecretEnvironment = "default" | "development" | "staging" | "production";

export interface SecretVersionRecord {
  version: number;
  updatedAt: number;
  note?: string;
}

export interface LocalSecretMetadata {
  name: string;
  environment: SecretEnvironment;
  allowedDomains: string[];
  currentVersion: number;
  versions: SecretVersionRecord[];
}

const META_KEY = "misty.localSecrets.meta.v1";

function normalizeDomains(domains?: readonly string[]): string[] {
  if (!domains) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of domains) {
    const clean = raw
      .trim()
      .replace(/^https?:\/\//i, "")
      .split("/")[0]
      ?.trim()
      .toLowerCase();
    if (clean && !seen.has(clean)) {
      seen.add(clean);
      out.push(clean);
    }
  }
  return out;
}

export function readSecretMetadataMap(): Record<string, LocalSecretMetadata> {
  try {
    const raw = window.localStorage.getItem(META_KEY);
    return raw && typeof JSON.parse(raw) === "object"
      ? (JSON.parse(raw) as Record<string, LocalSecretMetadata>)
      : {};
  } catch {
    return {};
  }
}

function writeSecretMetadataMap(map: Record<string, LocalSecretMetadata>) {
  try {
    window.localStorage.setItem(META_KEY, JSON.stringify(map));
  } catch {}
}

export function upsertSecretMetadata(
  name: string,
  options: {
    environment?: SecretEnvironment;
    allowedDomains?: string[];
    bumpVersion?: boolean;
    note?: string;
  },
): LocalSecretMetadata {
  const map = readSecretMetadataMap();
  const prev = map[name];
  const nextVersion = options.bumpVersion
    ? (prev?.currentVersion ?? 0) + 1
    : (prev?.currentVersion ?? 1);
  const versions = [...(prev?.versions ?? [])];
  if (options.bumpVersion || versions.length === 0) {
    versions.unshift({
      version: nextVersion,
      updatedAt: Date.now(),
      note: options.note,
    });
  }
  const next: LocalSecretMetadata = {
    name,
    environment: options.environment ?? prev?.environment ?? "default",
    allowedDomains:
      options.allowedDomains !== undefined
        ? normalizeDomains(options.allowedDomains)
        : (prev?.allowedDomains ?? []),
    currentVersion: nextVersion,
    versions: versions.slice(0, 25),
  };
  map[name] = next;
  writeSecretMetadataMap(map);
  return next;
}

export function removeSecretMetadata(name: string) {
  const map = readSecretMetadataMap();
  delete map[name];
  writeSecretMetadataMap(map);
}
