import { apiRequest } from "@/api/client";
import { readAPIAccountId, readAPISessionGeneration } from "@/api/client/session";
import { readAPICache, writeAPICache } from "./api_cache";

interface CachedRequestOptions<T> {
  onCached?: (value: T, fetchedAt: number) => void;
  init?: RequestInit;
}

export async function cachedRequest<T>(
  path: string,
  options: CachedRequestOptions<T> = {},
): Promise<T> {
  const account = readAPIAccountId();
  const generation = readAPISessionGeneration();
  const request = apiRequest<T>(path, { ...options.init, cache: "no-store" });
  request.catch(() => {});
  if (account && options.onCached) {
    const hit = await readAPICache(account, path);
    if (hit && generation === readAPISessionGeneration()) {
      try {
        options.onCached(JSON.parse(hit.body) as T, hit.fetchedAt);
      } catch {}
    }
  }
  const fresh = await request;
  if (account && generation === readAPISessionGeneration() && readAPIAccountId() === account)
    void writeAPICache(account, path, JSON.stringify(fresh ?? null));
  return fresh;
}
