import { useEffect, useState } from "react";
import { readAPISessionGeneration } from "@/api/client/session";
import { spacesAPI } from "@/features/spaces/api/api";

interface CachedBlob {
  url: string;
  blob: Blob;
  generation: number;
}

const MAX_CACHE_ENTRIES = 80;
const cache = new Map<string, CachedBlob>();
const inflight = new Map<string, Promise<CachedBlob>>();

function cacheKey(generation: number, spaceId: string, attachmentId: string): string {
  return `${generation}:${spaceId}:${attachmentId}`;
}

function pruneStaleGenerations(currentGeneration: number) {
  for (const [key, entry] of cache.entries()) {
    if (entry.generation !== currentGeneration) {
      URL.revokeObjectURL(entry.url);
      cache.delete(key);
    }
  }
}

function putCached(key: string, entry: CachedBlob) {
  if (cache.has(key)) {
    const old = cache.get(key)!;
    if (old.url !== entry.url) URL.revokeObjectURL(old.url);
    cache.delete(key);
  }
  cache.set(key, entry);
  while (cache.size > MAX_CACHE_ENTRIES) {
    const oldestKey = cache.keys().next().value;
    if (!oldestKey) break;
    const evicted = cache.get(oldestKey);
    if (evicted) URL.revokeObjectURL(evicted.url);
    cache.delete(oldestKey);
  }
}

export async function loadAttachmentBlob(
  spaceId: string,
  attachmentId: string,
): Promise<CachedBlob> {
  const generation = readAPISessionGeneration();
  pruneStaleGenerations(generation);
  const key = cacheKey(generation, spaceId, attachmentId);
  const existing = cache.get(key);
  if (existing) {
    // Refresh LRU order
    cache.delete(key);
    cache.set(key, existing);
    return existing;
  }
  const pending = inflight.get(key);
  if (pending) return pending;

  const task = (async () => {
    if (typeof spacesAPI.attachmentContent !== "function") {
      throw new Error("Attachment preview is unavailable.");
    }
    const blob = await spacesAPI.attachmentContent(spaceId, attachmentId);
    const url = URL.createObjectURL(blob);
    const entry: CachedBlob = { url, blob, generation };
    if (readAPISessionGeneration() !== generation) {
      URL.revokeObjectURL(url);
      throw new Error("Account changed while loading attachment.");
    }
    putCached(key, entry);
    return entry;
  })();
  inflight.set(key, task);
  try {
    return await task;
  } finally {
    inflight.delete(key);
  }
}

export function useAttachmentBlob(spaceId: string, attachmentId: string, enabled: boolean) {
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<{
    url?: string;
    blob?: Blob;
    loading: boolean;
    error?: string;
  }>(() => {
    if (!enabled) return { loading: false };
    const existing = cache.get(cacheKey(readAPISessionGeneration(), spaceId, attachmentId));
    return existing
      ? { url: existing.url, blob: existing.blob, loading: false }
      : { loading: true };
  });

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    const existing = cache.get(cacheKey(readAPISessionGeneration(), spaceId, attachmentId));
    if (existing) {
      setState({ url: existing.url, blob: existing.blob, loading: false });
      return;
    }
    setState({ loading: true });
    void loadAttachmentBlob(spaceId, attachmentId)
      .then((entry) => {
        if (active) setState({ url: entry.url, blob: entry.blob, loading: false });
      })
      .catch((err) => {
        if (active) {
          setState({
            loading: false,
            error: err instanceof Error ? err.message : "Could not load attachment.",
          });
        }
      });
    return () => {
      active = false;
    };
  }, [spaceId, attachmentId, enabled, attempt]);

  return {
    ...state,
    retry: () => setAttempt((count) => count + 1),
  };
}
