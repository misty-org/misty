import { create, type StoreApi, type UseBoundStore } from "zustand";
import { invoke } from "@shared/platform/nativeInvoke";

export interface DeviceSetting<T> {
  value: T;
  loaded: boolean;
  load(): Promise<void>;
  set(next: T | ((current: T) => T)): void;
}

interface Stored {
  revision: number;
  state: unknown;
}

interface Wrapped {
  deviceSetting: 1;
  value: unknown;
}
const wrap = (value: unknown): Wrapped => ({ deviceSetting: 1, value });
const unwrap = (state: unknown): unknown =>
  state && typeof state === "object" && (state as Partial<Wrapped>).deviceSetting === 1
    ? (state as Wrapped).value
    : state;

/** Reads a setting that belongs to another feature, as it was saved. Undefined outside the app. */
export const readDeviceSetting = (scope: string): Promise<unknown> =>
  invoke<Stored>("settings_session_state", { scope }).then(
    (stored) => unwrap(stored?.state),
    () => undefined,
  );

const channelName = "misty:device-setting";
const listeners = new Map<string, () => void>();
let channel: BroadcastChannel | null = null;

function ensureChannel(): BroadcastChannel | null {
  if (typeof BroadcastChannel === "undefined") return null;
  if (!channel) {
    channel = new BroadcastChannel(channelName);
    channel.onmessage = (event: MessageEvent<{ scope?: string }>) => {
      if (event.data?.scope) listeners.get(event.data.scope)?.();
    };
  }
  return channel;
}

export function announceDeviceSetting(scope: string) {
  ensureChannel()?.postMessage({ scope });
}

export function onDeviceSettingChange(scope: string, reload: () => void) {
  listeners.set(scope, reload);
  ensureChannel();
}

const announce = announceDeviceSetting;
const listen = onDeviceSettingChange;

function readWebStorage(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeWebStorage(key: string, value: string | null) {
  try {
    if (value === null) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, value);
  } catch {}
}

function parse(raw: string | null): unknown {
  if (raw === null) return undefined;
  try {
    return JSON.parse(raw);
  } catch {
    return raw;
  }
}

export function createDeviceSetting<T>(options: {
  scope: string;
  defaults: T;
  normalize?: (stored: unknown) => T;
  seed?: () => unknown;
}): UseBoundStore<StoreApi<DeviceSetting<T>>> {
  const { scope, defaults } = options;
  const normalize = (stored: unknown): T => {
    if (stored === undefined || stored === null) return defaults;
    try {
      return options.normalize ? options.normalize(stored) : (stored as T);
    } catch {
      return defaults;
    }
  };
  const cacheKey = `misty.device:${scope}`;
  const seedValue = () => options.seed?.();
  const cached = parse(readWebStorage(cacheKey));
  let changes = 0;
  let saving = 0;
  let reloadAfterSave = false;
  let lastCommit: Promise<unknown> = Promise.resolve();
  // A document can be large, so the one on screen is written out as text only once.
  let written: { value: T; json: string } | undefined;
  const jsonOf = (value: T) => {
    if (!written || !Object.is(written.value, value))
      written = { value, json: JSON.stringify(value) };
    return written.json;
  };

  const store = create<DeviceSetting<T>>((set, get) => ({
    value: normalize(cached !== undefined ? cached : seedValue()),
    loaded: false,
    async load() {
      const changesBefore = changes;
      try {
        const stored = await invoke<Stored>("settings_session_state", { scope });
        let value = unwrap(stored.state);
        const moved = stored.state === null ? seedValue() : undefined;
        if (moved !== undefined) {
          value = normalize(moved);
          await invoke("settings_session_commit", {
            scope,
            revision: stored.revision,
            document: wrap(value),
          });
        }
        if (changes !== changesBefore || saving > 0) {
          if (saving > 0) reloadAfterSave = true;
          set({ loaded: true });
          return;
        }
        const next = normalize(value);
        const nextJson = JSON.stringify(next);
        if (nextJson === JSON.stringify(get().value)) {
          if (!get().loaded) set({ loaded: true });
          return;
        }
        writeWebStorage(cacheKey, nextJson);
        set({ value: next, loaded: true });
      } catch {
        set({ loaded: true });
      }
    },
    set(next) {
      const change = (current: T) =>
        typeof next === "function" ? (next as (current: T) => T)(current) : next;
      const before = get().value;
      const shown = change(before);
      if (Object.is(shown, before)) return;
      const beforeJson = jsonOf(before);
      const shownJson = JSON.stringify(shown);
      if (shownJson === beforeJson) return;
      written = { value: shown, json: shownJson };
      const mine = ++changes;
      saving += 1;
      writeWebStorage(cacheKey, shownJson);
      set({ value: shown });
      // One at a time, in the order they were made: a later change may build on an earlier one.
      const committed = lastCommit.then(() => commit(change));
      lastCommit = committed.catch(() => undefined);
      void committed
        .then((saved) => {
          announce(scope);
          if (mine !== changes) return;
          const savedJson = JSON.stringify(saved);
          if (savedJson === shownJson) return;
          writeWebStorage(cacheKey, savedJson);
          set({ value: saved });
        })
        .catch(() => {
          if (mine === changes) queueMicrotask(() => void get().load());
        })
        .finally(() => {
          saving -= 1;
          if (saving === 0 && reloadAfterSave) {
            reloadAfterSave = false;
            void get().load();
          }
        });
    },
  }));

  async function commit(change: (current: T) => T): Promise<T> {
    for (let attempt = 0; attempt < 20; attempt++) {
      const stored = await invoke<Stored>("settings_session_state", { scope });
      const next = change(normalize(unwrap(stored.state)));
      try {
        await invoke("settings_session_commit", {
          scope,
          revision: stored.revision,
          document: wrap(next),
        });
        return next;
      } catch (error) {
        if (!String(error).includes("SETTINGS_REVISION_CONFLICT")) throw error;
      }
    }
    throw new Error("This changed in another window. Try again.");
  }

  listen(scope, () => void store.getState().load());
  queueMicrotask(() => void store.getState().load());
  return store;
}
