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
const inflightBytes = new Map<string, Promise<Uint8Array>>();
const pendingArtifacts = new Map<string, PendingArtifact>();

const cacheKey = (spaceId: string, artifactId: string) => `${spaceId}:${artifactId}`;

function storeBytes(key: string, bytes: Uint8Array) {
  bytesCache.delete(key);
  bytesCache.set(key, { bytes, at: Date.now() });
  while (bytesCache.size > MAX_CACHED_BYTES_ENTRIES) {
    const oldest = bytesCache.keys().next().value;
    if (oldest === undefined) break;
    bytesCache.delete(oldest);
  }
}

export function seedArtifact(artifact: Artifact, bytes?: Uint8Array) {
  const key = cacheKey(artifact.space_id, artifact.id);
  artifactCache.set(key, { artifact, at: Date.now() });
  if (bytes) {
    storeBytes(key, bytes);
  }
}

export function seedArtifacts(artifacts: readonly Artifact[]) {
  const now = Date.now();
  for (const artifact of artifacts) {
    artifactCache.set(cacheKey(artifact.space_id, artifact.id), { artifact, at: now });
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

export function takeArtifactBytes(spaceId: string, artifactId: string): Uint8Array | null {
  const key = cacheKey(spaceId, artifactId);
  const hit = bytesCache.get(key);
  if (!hit) return null;
  bytesCache.delete(key);
  if (Date.now() - hit.at > BYTES_TTL_MS) return null;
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
  if (existing) return existing;
  const promise = load()
    .then(
      (bytes) => {
        storeBytes(key, bytes);
        return bytes;
      },
      (error) => {
        throw error;
      },
    )
    .finally(() => {
      if (inflightBytes.get(key) === promise) inflightBytes.delete(key);
    });
  inflightBytes.set(key, promise);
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

export function clearPendingArtifact(pendingId: string) {
  pendingArtifacts.delete(pendingId);
}
