import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useSyncExternalStore,
} from "react";
import { readAPIAccountId } from "@/api/client/session";
import { readAPICache, writeAPICache } from "./api_cache";

export type CachePersistence = "device" | "account" | false;

const DEVICE_SCOPE = "device";

interface Entry {
  value?: unknown;
  hasValue: boolean;
  fetchedAt?: number;
  loadedAt?: number;
  error?: unknown;
  running?: Promise<unknown>;
  restored: boolean;
  generation: number;
}

const entries = new Map<string, Entry>();
const listeners = new Map<string, Set<() => void>>();
const watchedLoaders = new Map<
  string,
  { loader: () => Promise<unknown>; persist: CachePersistence; watchers: number }
>();

export function refreshWatchedCachedResources(prefix: string): Promise<void> {
  const reads: Promise<unknown>[] = [];
  for (const [key, watched] of watchedLoaders) {
    if (!key.startsWith(prefix)) continue;
    reads.push(load(key, watched.loader, watched.persist, false).catch(() => undefined));
  }
  return Promise.all(reads).then(() => undefined);
}

function entry(key: string): Entry {
  let found = entries.get(key);
  if (!found) {
    found = { hasValue: false, restored: false, generation: 0 };
    entries.set(key, found);
  }
  return found;
}

function changed(key: string) {
  const current = entries.get(key);
  if (current) entries.set(key, { ...current });
  for (const listener of listeners.get(key) ?? []) listener();
}

function scopeOf(persist: CachePersistence): string | null {
  if (persist === "device") return DEVICE_SCOPE;
  if (persist === "account") return readAPIAccountId() || null;
  return null;
}

const savedKey = (key: string) => `resource:${key}`;

async function restore(key: string, persist: CachePersistence) {
  const current = entry(key);
  if (current.restored) return;
  current.restored = true;
  const scope = scopeOf(persist);
  if (!scope) return;
  const hit = await readAPICache(scope, savedKey(key));
  if (!hit || entry(key).hasValue) return;
  try {
    Object.assign(entry(key), {
      value: JSON.parse(hit.body),
      hasValue: true,
      fetchedAt: hit.fetchedAt,
    });
    changed(key);
  } catch {}
}

const freshForMs = 30_000;

function fresh(key: string): boolean {
  const current = entries.get(key);
  return Boolean(
    current?.hasValue &&
    !current.running &&
    current.loadedAt &&
    Date.now() - current.loadedAt < freshForMs,
  );
}

function sameValue(previous: unknown, next: unknown): boolean {
  if (previous === next) return true;
  if (!previous || !next || typeof previous !== "object" || typeof next !== "object") return false;
  try {
    return JSON.stringify(previous) === JSON.stringify(next);
  } catch {
    return false;
  }
}

function load<T>(
  key: string,
  loader: () => Promise<T>,
  persist: CachePersistence,
  join: boolean,
): Promise<T> {
  const current = entry(key);
  if (current.running && join) return current.running as Promise<T>;
  const generation = current.generation + 1;
  const newest = () => entry(key).generation === generation;
  const scope = scopeOf(persist);
  const running = loader().then(
    (value) => {
      if (!newest()) return value;
      const before = entry(key);
      const kept = before.hasValue && sameValue(before.value, value) ? (before.value as T) : value;
      Object.assign(before, {
        value: kept,
        hasValue: true,
        fetchedAt: Date.now(),
        loadedAt: Date.now(),
        error: undefined,
        running: undefined,
      });
      changed(key);
      if (scope && kept === value)
        void writeAPICache(scope, savedKey(key), JSON.stringify(value ?? null));
      return kept;
    },
    (error: unknown) => {
      if (newest()) {
        Object.assign(entry(key), { error, running: undefined });
        changed(key);
      }
      throw error;
    },
  );
  Object.assign(current, { running, generation });
  changed(key);
  return running;
}

export function setCachedResource<T>(
  key: string,
  next: T | ((previous: T | undefined) => T),
  persist: CachePersistence = false,
) {
  const current = entry(key);
  const value =
    typeof next === "function"
      ? (next as (previous: T | undefined) => T)(current.value as T | undefined)
      : next;
  Object.assign(current, {
    value,
    hasValue: true,
    fetchedAt: Date.now(),
    error: undefined,
    running: undefined,
    generation: current.generation + 1,
  });
  changed(key);
  const scope = scopeOf(persist);
  if (scope) void writeAPICache(scope, savedKey(key), JSON.stringify(value ?? null));
}

export function peekCachedResource<T>(key: string): T | undefined {
  return entries.get(key)?.value as T | undefined;
}

export function refreshCachedResource<T>(
  key: string,
  loader: () => Promise<T>,
  persist: CachePersistence = false,
  options: { join?: boolean } = {},
): Promise<T> {
  return load(key, loader, persist, options.join ?? false);
}

export interface CachedResource<T> {
  data: T | undefined;
  fetchedAt: number | undefined;
  error: unknown;
  loading: boolean;
  refreshing: boolean;
  reload: (options?: { force?: boolean }) => Promise<T | undefined>;
  set: (next: T | ((previous: T | undefined) => T)) => void;
}

function subscribe(key: string, listener: () => void) {
  let set = listeners.get(key);
  if (!set) listeners.set(key, (set = new Set()));
  set.add(listener);
  return () => {
    set.delete(listener);
  };
}

/** Restores and reads a resource, and keeps it among those read again, until it is let go. */
function watch(key: string, run: () => Promise<unknown>, persist: CachePersistence) {
  void restore(key, persist);
  if (!fresh(key)) load(key, run, persist, true).catch(() => {});
  const watched = watchedLoaders.get(key);
  watchedLoaders.set(key, { loader: run, persist, watchers: (watched?.watchers ?? 0) + 1 });
  return () => {
    const current = watchedLoaders.get(key);
    if (!current) return;
    if (current.watchers <= 1) watchedLoaders.delete(key);
    else watchedLoaders.set(key, { ...current, watchers: current.watchers - 1 });
  };
}

export function useCachedResource<T>(
  key: string | null,
  loader: () => Promise<T>,
  options: { persist?: CachePersistence } = {},
): CachedResource<T> {
  const persist = options.persist ?? false;
  const snapshot = useSyncExternalStore(
    useCallback((listener: () => void) => (key ? subscribe(key, listener) : () => {}), [key]),
    () => (key ? entries.get(key) : undefined),
  );

  const latestLoader = useLatest(loader);
  useEffect(() => {
    if (!key) return;
    return watch(key, () => latestLoader.current(), persist);
  }, [key, persist, latestLoader]);

  const reload = useCallback(
    async (_options: { force?: boolean } = {}) => {
      if (!key) return undefined;
      try {
        return await load(key, () => latestLoader.current(), persist, false);
      } catch {
        return entries.get(key)?.value as T | undefined;
      }
    },
    [key, persist, latestLoader],
  );

  const set = useCallback(
    (next: T | ((previous: T | undefined) => T)) => {
      if (key) setCachedResource(key, next, persist);
    },
    [key, persist],
  );

  const hasValue = snapshot?.hasValue ?? false;
  const running = Boolean(snapshot?.running);
  return {
    data: snapshot?.value as T | undefined,
    fetchedAt: snapshot?.fetchedAt,
    error: snapshot?.error,
    loading: Boolean(key) && !hasValue && (running || !snapshot?.error),
    refreshing: running && hasValue,
    reload,
    set,
  };
}

export interface CachedResources<T> {
  /** What is known of each, in the order they were asked for. */
  entries: readonly { data: T | undefined; error: unknown }[];
  reload: () => void;
}

/** Several resources of one kind at once, each kept under its own key. */
export function useCachedResources<T>(
  keys: readonly string[],
  loaderAt: (index: number) => Promise<T>,
  options: { persist?: CachePersistence } = {},
): CachedResources<T> {
  const persist = options.persist ?? false;
  const joined = keys.join("\n");
  const list = useMemo(() => (joined ? joined.split("\n") : []), [joined]);
  const seen = useRef<(Entry | undefined)[]>([]);
  const snapshot = useSyncExternalStore(
    useCallback(
      (listener: () => void) => {
        const stops = list.map((key) => subscribe(key, listener));
        return () => stops.forEach((stop) => stop());
      },
      [list],
    ),
    () => {
      const next = list.map((key) => entries.get(key));
      if (next.length !== seen.current.length || next.some((item, at) => item !== seen.current[at]))
        seen.current = next;
      return seen.current;
    },
  );
  const latestLoader = useLatest(loaderAt);
  useEffect(() => {
    const stops = list.map((key, at) => watch(key, () => latestLoader.current(at), persist));
    return () => stops.forEach((stop) => stop());
  }, [list, persist, latestLoader]);
  const reload = useCallback(() => {
    list.forEach((key, at) => {
      load(key, () => latestLoader.current(at), persist, false).catch(() => {});
    });
  }, [list, persist, latestLoader]);
  return {
    entries: useMemo(
      () => snapshot.map((item) => ({ data: item?.value as T | undefined, error: item?.error })),
      [snapshot],
    ),
    reload,
  };
}

function useLatest<T>(value: T) {
  const ref = useRef(value);
  useLayoutEffect(() => {
    ref.current = value;
  });
  return ref;
}

export function clearCachedResources() {
  entries.clear();
  for (const set of listeners.values()) for (const listener of set) listener();
}
