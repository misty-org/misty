import type { Artifact } from "./artifact_types";

const ARTIFACT_TTL_MS = 120_000;
const BYTES_TTL_MS = 60_000;
const MAX_CACHED_BYTES_ENTRIES = 8;

interface CachedArtifact {
  artifact: Artifact;
  at: number;
}

interface CachedBytes {
  bytes: Uint8Array;
  /** The version they are, where that is known. */
  version?: number;
  at: number;
}

export interface PendingArtifact {
  placeholder: Artifact;
  promise: Promise<Artifact>;
  resolved: Artifact | null;
  error: string | null;
  initialBytes?: Uint8Array;
}

const artifactCache = new Map<string, CachedArtifact>();
const bytesCache = new Map<string, CachedBytes>();
const inflightBytes = new Map<string, { promise: Promise<Uint8Array>; version?: number }>();
const pendingArtifacts = new Map<string, PendingArtifact>();

const cacheKey = (spaceId: string, artifactId: string) => `${spaceId}:${artifactId}`;

// Expiration on read alone retains files that are never reopened. Keep one
// timer per cache and visit only the expired prefix in insertion order.
function expiringCache<T extends { at: number }>(cache: Map<string, T>, ttl: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  function expire() {
    timer = undefined;
    const now = Date.now();
    for (const [key, entry] of cache) {
      const remaining = entry.at + ttl + 1 - now;
      if (remaining > 0) {
        timer = setTimeout(expire, remaining);
        break;
      }
      cache.delete(key);
    }
  }
  return (key: string, entry: T) => {
    cache.delete(key);
    cache.set(key, entry);
    timer ??= setTimeout(expire, ttl + 1);
  };
}

const cacheArtifact = expiringCache(artifactCache, ARTIFACT_TTL_MS);
const cacheBytes = expiringCache(bytesCache, BYTES_TTL_MS);

function storeBytes(key: string, bytes: Uint8Array, version?: number) {
  cacheBytes(key, { bytes, version, at: Date.now() });
  while (bytesCache.size > MAX_CACHED_BYTES_ENTRIES) {
    const oldest = bytesCache.keys().next().value;
    if (oldest === undefined) break;
    bytesCache.delete(oldest);
  }
}

export function seedArtifact(artifact: Artifact, bytes?: Uint8Array) {
  const key = cacheKey(artifact.space_id, artifact.id);
  cacheArtifact(key, { artifact, at: Date.now() });
  if (bytes) storeBytes(key, bytes, artifact.current_version);
  else dropOlderBytes(artifact);
}

function dropOlderBytes(artifact: Artifact) {
  const key = cacheKey(artifact.space_id, artifact.id);
  for (const kept of [bytesCache, inflightBytes])
    if ((kept.get(key)?.version ?? 0) < artifact.current_version) kept.delete(key);
}

/** A file somebody saved since must not open as it was before, or the next edit would save over theirs. */
export function refreshHandoff(artifact: Artifact) {
  const key = cacheKey(artifact.space_id, artifact.id);
  const kept = artifactCache.get(key);
  if (kept && kept.artifact.current_version <= artifact.current_version)
    cacheArtifact(key, { artifact, at: Date.now() });
  dropOlderBytes(artifact);
}

export function seedArtifacts(artifacts: readonly Artifact[]) {
  const now = Date.now();
  for (const artifact of artifacts) {
    cacheArtifact(cacheKey(artifact.space_id, artifact.id), { artifact, at: now });
    dropOlderBytes(artifact);
  }
}

export function peekArtifact(spaceId: string, artifactId: string): Artifact | null {
  const key = cacheKey(spaceId, artifactId);
  const hit = artifactCache.get(key);
  if (!hit) return null;
  if (Date.now() - hit.at > ARTIFACT_TTL_MS) {
    artifactCache.delete(key);
    return null;
  }
  return hit.artifact;
}

export function peekArtifactBytes(spaceId: string, artifactId: string): Uint8Array | null {
  const key = cacheKey(spaceId, artifactId);
  const hit = bytesCache.get(key);
  if (!hit) return null;
  if (Date.now() - hit.at > BYTES_TTL_MS) {
    bytesCache.delete(key);
    return null;
  }
  return hit.bytes;
}

/** Deduplicated bytes prefetch/read: returns cached bytes, joins an in-flight prefetch, or runs `load`. */
export function fetchArtifactBytesCached(
  spaceId: string,
  artifactId: string,
  load: () => Promise<Uint8Array>,
): Promise<Uint8Array> {
  const cached = peekArtifactBytes(spaceId, artifactId);
  if (cached) return Promise.resolve(cached);
  const key = cacheKey(spaceId, artifactId);
  const existing = inflightBytes.get(key);
  if (existing) return existing.promise;
  const version = artifactCache.get(key)?.artifact.current_version;
  const promise = load()
    .then((bytes) => {
      // Dropped meanwhile: somebody saved a newer version.
      if (inflightBytes.get(key)?.promise === promise) storeBytes(key, bytes, version);
      return bytes;
    })
    .finally(() => {
      if (inflightBytes.get(key)?.promise === promise) inflightBytes.delete(key);
    });
  inflightBytes.set(key, { promise, version });
  return promise;
}

export function isPendingArtifactId(artifactId: string): boolean {
  return artifactId.startsWith("pending_");
}

export function registerPendingArtifact(
  pendingId: string,
  placeholder: Artifact,
  promise: Promise<Artifact>,
  initialBytes?: Uint8Array,
): PendingArtifact {
  const entry: PendingArtifact = {
    placeholder,
    promise,
    resolved: null,
    error: null,
    initialBytes,
  };
  pendingArtifacts.set(pendingId, entry);
  void promise.then(
    (real) => {
      entry.resolved = real;
      seedArtifact(real, initialBytes);
    },
    (cause: unknown) => {
      entry.error =
        cause instanceof Error && cause.message
          ? cause.message
          : typeof cause === "string" && cause
            ? cause
            : "The file couldn't be created.";
    },
  );
  return entry;
}

export function getPendingArtifact(pendingId: string): PendingArtifact | null {
  return pendingArtifacts.get(pendingId) ?? null;
}
