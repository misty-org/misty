import { apiRequest, readAPIAccountId, readAPIAuthToken } from "@/api/client";

export type SpaceBundleItem = {
  source: "catalog" | "git";
  id: string;
  version: string;
  commit: string;
  contentHash: string;
  reason: string;
};

const COMMIT_RE = /^[a-f0-9]{40}$/;
const HASH_RE = /^[a-f0-9]{64}$/;

export function spaceIdFromScope(scope: string): string | null {
  if (!scope) return null;
  try {
    const parsed = JSON.parse(scope);
    if (Array.isArray(parsed) && typeof parsed[2] === "string" && parsed[2].trim()) {
      return parsed[2].trim();
    }
  } catch {
    // Ignore non-JSON scopes.
  }
  return null;
}

export function isValidSpaceBundleItem(item: unknown): item is SpaceBundleItem {
  if (!item || typeof item !== "object" || Array.isArray(item)) return false;
  const obj = item as Record<string, unknown>;
  return (
    (obj.source === "catalog" || obj.source === "git") &&
    typeof obj.id === "string" &&
    obj.id.trim().length > 0 &&
    typeof obj.version === "string" &&
    obj.version.trim().length > 0 &&
    typeof obj.commit === "string" &&
    COMMIT_RE.test(obj.commit) &&
    typeof obj.contentHash === "string" &&
    HASH_RE.test(obj.contentHash) &&
    typeof obj.reason === "string"
  );
}

export async function fetchSpaceExtensionBundle(spaceId: string): Promise<SpaceBundleItem[]> {
  if (!spaceId) return [];
  if (!readAPIAccountId() && !(await readAPIAuthToken())) return [];
  try {
    const res = await apiRequest<{ items?: unknown[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/extension-bundle`,
    );
    return Array.isArray(res?.items) ? res.items.filter(isValidSpaceBundleItem) : [];
  } catch {
    return [];
  }
}

export async function saveSpaceExtensionBundle(
  spaceId: string,
  items: readonly SpaceBundleItem[],
): Promise<SpaceBundleItem[]> {
  const res = await apiRequest<{ items?: unknown[] }>(
    `/spaces/${encodeURIComponent(spaceId)}/extension-bundle`,
    {
      method: "PUT",
      body: JSON.stringify({ items }),
    },
  );
  return Array.isArray(res?.items) ? res.items.filter(isValidSpaceBundleItem) : [];
}
