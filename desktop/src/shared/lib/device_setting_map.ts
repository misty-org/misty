import { useCallback, useSyncExternalStore } from "react";
import type { StoreApi, UseBoundStore } from "zustand";
import { createDeviceSetting, type DeviceSetting } from "./device_setting";

type Entries<T> = Record<string, T>;

const own = <T>(entries: Entries<T>, key: string): T | undefined =>
  Object.prototype.hasOwnProperty.call(entries, key) ? entries[key] : undefined;

/**
 * Normalizes a `[account, profile, windowId, "global"]` scope key to
 * `[account, profile, "global"]` so durable Work state stays consistent across
 * window restarts and never orphans entries under old window IDs.
 */
export function accountGlobalKey(key: string): string {
  try {
    const parsed = JSON.parse(key);
    if (
      Array.isArray(parsed) &&
      parsed.length === 4 &&
      typeof parsed[0] === "string" &&
      typeof parsed[1] === "string" &&
      typeof parsed[2] === "string" &&
      parsed[3] === "global"
    ) {
      return JSON.stringify([parsed[0], parsed[1], "global"]);
    }
  } catch {
    // Non-JSON keys pass through untouched.
  }
  return key;
}

export function createDeviceSettingMap<T>(options: {
  scope: string;
  normalize: (stored: unknown) => T | undefined;
  limit?: number;
  /** Optional key mapper (e.g. `accountGlobalKey`) applied on reads and writes. */
  keyOf?: (key: string) => string;
}) {
  const limit = options.limit ?? 200;
  const resolveKey = (key: string) => (options.keyOf ? options.keyOf(key) : key);
  let store: UseBoundStore<StoreApi<DeviceSetting<Entries<T>>>> | undefined;
  const setting = () =>
    (store ??= createDeviceSetting<Entries<T>>({
      scope: options.scope,
      defaults: {},
      normalize: (stored) => {
        const entries: Entries<T> = {};
        if (!stored || typeof stored !== "object" || Array.isArray(stored)) return entries;
        for (const [key, value] of Object.entries(stored)) {
          const entry = options.normalize(value);
          if (entry !== undefined) entries[key] = entry;
        }
        return entries;
      },
    }));

  const get = (key: string): T | undefined => {
    const entries = setting().getState().value;
    const resolved = resolveKey(key);
    const direct = own(entries, resolved);
    if (direct !== undefined) return direct;
    if (options.keyOf) {
      for (const [name, value] of Object.entries(entries)) {
        if (options.keyOf(name) === resolved && value !== undefined) return value;
      }
    }
    return undefined;
  };

  const set = (key: string, next: T | undefined | ((current: T | undefined) => T | undefined)) =>
    setting()
      .getState()
      .set((entries) => {
        const resolved = resolveKey(key);
        const current = own(entries, resolved);
        const value =
          typeof next === "function"
            ? (next as (current: T | undefined) => T | undefined)(current)
            : next;
        // Nothing changed, so the whole document needn't be compared and saved.
        if (Object.is(value, current)) return entries;
        const rest = Object.entries(entries).filter(([name]) => name !== resolved);
        if (value !== undefined) rest.push([resolved, value]);
        return Object.fromEntries(rest.slice(-limit));
      });

  function useEntry(key: string | undefined): T | undefined {
    const subscribe = useCallback(
      (listener: () => void) => (key === undefined ? () => {} : setting().subscribe(listener)),
      [key],
    );
    return useSyncExternalStore(subscribe, () => (key === undefined ? undefined : get(key)));
  }

  const subscribe = (listener: () => void) => setting().subscribe(listener);

  // Read the persisted map before creating missing entries from defaults.
  const ready = () =>
    new Promise<void>((resolve) => {
      const store = setting();
      if (store.getState().loaded) return resolve();
      const stop = store.subscribe(({ loaded }) => {
        if (!loaded) return;
        stop();
        resolve();
      });
    });

  return { get, set, useEntry, subscribe, ready };
}
