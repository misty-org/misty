import { invoke } from "@tauri-apps/api/core";
import { hasTauriInternals } from "@/shared/platform/tauri";

interface APICacheHit {
  body: string;
  fetchedAt: number;
}

const memory = new Map<string, APICacheHit>();
const memoryLimit = 400;
const slot = (account: string, key: string) => `${account}\n${key}`;

function remember(account: string, key: string, hit: APICacheHit) {
  const id = slot(account, key);
  memory.delete(id);
  memory.set(id, hit);
  if (memory.size > memoryLimit) memory.delete(memory.keys().next().value as string);
}

export async function readAPICache(account: string, key: string): Promise<APICacheHit | undefined> {
  const warm = memory.get(slot(account, key));
  if (warm) return warm;
  if (!hasTauriInternals()) return undefined;
  try {
    const hit = await invoke<APICacheHit | null>("api_cache_get", { account, key });
    if (hit) remember(account, key, hit);
    return hit ?? undefined;
  } catch {
    return undefined;
  }
}

export async function writeAPICache(account: string, key: string, body: string): Promise<void> {
  remember(account, key, { body, fetchedAt: Date.now() });
  if (!hasTauriInternals()) return;
  try {
    await invoke("api_cache_put", { account, key, body });
  } catch {}
}

export async function deleteAPICachePrefix(account: string, prefix: string): Promise<void> {
  for (const id of [...memory.keys()]) {
    if (id.startsWith(`${account}\n${prefix}`)) memory.delete(id);
  }
  if (!hasTauriInternals()) return;
  try {
    await invoke("api_cache_delete_prefix", { account, prefix });
  } catch {}
}

export async function clearAPICache(account: string): Promise<void> {
  for (const id of [...memory.keys()]) {
    if (id.startsWith(`${account}\n`)) memory.delete(id);
  }
  if (!hasTauriInternals()) return;
  try {
    await invoke("api_cache_clear", { account });
  } catch {}
}

export function mutationScope(path: string): string {
  const [pathname = ""] = path.split("?");
  const segments = pathname.split("/").filter(Boolean);
  return `/${segments.slice(0, 2).join("/")}`;
}

const EPHEMERAL_MUTATION_TAILS = new Set(["read", "typing", "lease", "release", "control"]);

export function mutationCachePrefix(path: string): string | null {
  const [pathname = ""] = path.split("?");
  const segments = pathname.split("/").filter(Boolean);
  if (!segments.length) return null;
  const tail = segments[segments.length - 1];
  if (EPHEMERAL_MUTATION_TAILS.has(tail)) return null;
  // Scope agent-thread message/turn/queue/pin mutations to that thread so other threads stay warm.
  if (
    segments[0] === "spaces" &&
    segments[2] === "conversations" &&
    segments[4] === "agent-threads" &&
    segments.length >= 7
  ) {
    return `/${segments.slice(0, 6).join("/")}`;
  }
  // Scope conversation message mutations to that conversation so other channels stay warm.
  if (segments[0] === "spaces" && segments[2] === "conversations" && segments.length >= 5) {
    return `/${segments.slice(0, 4).join("/")}`;
  }
  return mutationScope(path);
}
