import { useMemo, useSyncExternalStore } from "react";
import {
  pluginSettingValueIssue,
  type PluginSettingContribution,
} from "@plugin-protocol/plugins/contributions/plugin-settings-contribution";
import { invoke } from "@/shared/platform/native_invoke";
import { inspect, type Release, type Source, type CatalogPin } from "./manifest";
import type { ThemeFiles, ThemeKind } from "./themes";

export type PluginSettingValue = string | number | boolean;
type Selected = Partial<Record<ThemeKind, string>>;
export type Installation = {
  release: Release;
  enabled: boolean;
  previous?: Release;
  selected?: Selected;
  settings?: Record<string, PluginSettingValue>;
};
type Snapshot = { revision: number; state: unknown };
type Library = { revision: number; installed: Installation[]; error?: string };
type RecordData = {
  source: Source;
  text: string;
  enabled: boolean;
  previous?: string;
  assets?: ThemeFiles;
  previousAssets?: ThemeFiles;
  pin?: CatalogPin;
  previousPin?: CatalogPin;
  selected?: Selected;
  settings?: Record<string, PluginSettingValue>;
};
type Edit =
  | { install: Release }
  | { remove: string }
  | { toggle: string }
  | { rollback: string }
  | { choose: string; kind: ThemeKind; id: string }
  | { setSetting: string; key: string; value: PluginSettingValue };

function sanitizeSettings(
  schema: readonly PluginSettingContribution[],
  raw: Record<string, PluginSettingValue> | undefined,
): Record<string, PluginSettingValue> | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw) || !schema.length) return undefined;
  const out: Record<string, PluginSettingValue> = {};
  for (const field of schema) {
    if (!Object.hasOwn(raw, field.key)) continue;
    const value = raw[field.key];
    if (!pluginSettingValueIssue(field, value)) out[field.key] = value;
  }
  return Object.keys(out).length ? out : undefined;
}
const empty: Library = { revision: -1, installed: [] };
const maxEntries = 64;
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
export function restore({ revision, state }: Snapshot): Library {
  if (state === null) return { revision, installed: [] };
  const rows = (state as { plugins?: unknown })?.plugins;
  if (!Array.isArray(rows) || rows.length > maxEntries) throw new Error("Invalid plugin library.");
  const keys = new Set<string>();
  const installed = rows.map(
    ({
      source,
      text,
      enabled,
      previous,
      assets,
      previousAssets,
      selected,
      settings,
      pin,
      previousPin,
    }: RecordData) => {
      if (
        (source !== "bundled" && source !== "file" && source !== "catalog") ||
        typeof text !== "string" ||
        typeof enabled !== "boolean"
      )
        throw new Error("Invalid plugin record.");
      const release = inspect(text, source, assets, pin);
      const prior =
        typeof previous === "string"
          ? inspect(previous, source, previousAssets, previousPin)
          : undefined;
      if (keys.has(release.key) || (prior && prior.key !== release.key))
        throw new Error("Plugin identity mismatch.");
      keys.add(release.key);
      const valid: Selected = {};
      for (const { kind, id } of release.palettes) if (selected?.[kind] === id) valid[kind] = id;
      const validSettings = sanitizeSettings(release.manifest.contributes.settings, settings);
      return {
        release,
        enabled: enabled && !release.unsupported.length,
        previous: prior,
        selected: valid,
        ...(validSettings ? { settings: validSettings } : {}),
      };
    },
  );
  return { revision, installed };
}

export function change(installed: Installation[], edit: Edit) {
  const next = installed.slice();
  const key =
    "install" in edit
      ? edit.install.key
      : "toggle" in edit
        ? edit.toggle
        : "remove" in edit
          ? edit.remove
          : "choose" in edit
            ? edit.choose
            : "setSetting" in edit
              ? edit.setSetting
              : edit.rollback;
  const index = next.findIndex((row) => row.release.key === key);
  const current = next[index];
  if ("install" in edit) {
    const release = edit.install;
    if (release.unsupported.length) throw new Error(release.unsupported.join(" "));
    if (current)
      next[index] = {
        release,
        enabled: current.enabled,
        previous: current.release,
        selected: current.selected,
        settings: sanitizeSettings(release.manifest.contributes.settings, current.settings),
      };
    else next.push({ release, enabled: true });
  } else if (!current) throw new Error("This plugin is no longer installed.");
  else if ("remove" in edit) next.splice(index, 1);
  else if ("setSetting" in edit) {
    const field = current.release.manifest.contributes.settings.find((s) => s.key === edit.key);
    if (!field) throw new Error(`Unknown plugin setting: ${edit.key}`);
    const issue = pluginSettingValueIssue(field, edit.value);
    if (issue) throw new Error(`${field.title}: ${issue}`);
    next[index] = {
      ...current,
      settings: { ...current.settings, [edit.key]: edit.value },
    };
  } else if ("choose" in edit) {
    if (
      !current.enabled ||
      !current.release.palettes.some((p) => p.kind === edit.kind && p.id === edit.id)
    )
      throw new Error("This palette is unavailable.");
    const clear = current.selected?.[edit.kind] === edit.id;
    for (const [i, row] of next.entries()) {
      next[i] = {
        ...row,
        selected: { ...row.selected, [edit.kind]: i === index && !clear ? edit.id : undefined },
      };
    }
  } else if ("toggle" in edit) {
    if (current.release.unsupported.length) throw new Error("This release is unavailable.");
    next[index] = { ...current, enabled: !current.enabled };
  } else {
    if (!current.previous || current.previous.unsupported.length)
      throw new Error("The previous version is unavailable.");
    next[index] = { ...current, release: current.previous, previous: current.release };
  }
  if (next.length > maxEntries) throw new Error("This library already has 64 plugins.");
  return {
    plugins: next.map(({ release, enabled, previous, selected, settings }) => ({
      source: release.source,
      text: release.text,
      enabled,
      previous: previous?.text,
      assets: release.assets,
      pin: release.pin,
      previousPin: previous?.pin,
      previousAssets: previous?.assets,
      selected,
      ...(settings ? { settings } : {}),
    })),
  };
}

export function createPluginLibrary(scope: string) {
  let value = empty;
  const listeners = new Set<() => void>();
  let channel: BroadcastChannel | undefined;
  let readId = 0;
  function update(next: Library) {
    value = next;
    listeners.forEach((listener) => listener());
  }
  async function refresh() {
    if (!scope) return;
    const id = ++readId;
    try {
      const snapshot = await invoke<Snapshot>("settings_session_state", { scope });
      if (id === readId && snapshot.revision > value.revision) update(restore(snapshot));
    } catch (error) {
      if (id === readId) update({ ...empty, error: message(error) });
    }
  }
  async function write(revision: number, edit: Edit) {
    if (!scope || revision < 0 || revision !== value.revision)
      throw new Error("Plugins changed. Review the latest version and try again.");
    const document = change(value.installed, edit);
    try {
      const result = await invoke<Snapshot>("settings_session_commit", {
        scope,
        revision,
        document,
      });
      if (result.revision > value.revision) {
        ++readId;
        update(restore(result));
      }
      channel?.postMessage(scope);
    } catch (error) {
      if (message(error).includes("SETTINGS_REVISION_CONFLICT")) {
        await refresh();
        throw new Error(
          "Plugins changed in another window. Review the latest version and try again.",
        );
      }
      throw error;
    }
  }
  const store = {
    get: () => value,
    refresh,
    write,
    subscribe(listener: () => void) {
      listeners.add(listener);
      if (listeners.size === 1 && scope) {
        if (typeof BroadcastChannel !== "undefined") {
          channel = new BroadcastChannel("misty:plugins");
          channel.onmessage = (event) => {
            if (event.data === scope) void refresh();
          };
        }
        window.addEventListener("focus", refresh);
        void refresh();
      }
      return () => {
        listeners.delete(listener);
        if (!listeners.size) {
          ++readId;
          window.removeEventListener("focus", refresh);
          channel?.close();
          channel = undefined;
          queueMicrotask(() => {
            if (!listeners.size && stores.get(scope) === store) stores.delete(scope);
          });
        }
      };
    },
  };
  return store;
}
const stores = new Map<string, ReturnType<typeof createPluginLibrary>>();
export function usePluginLibrary(owner: string) {
  const scope = owner ? `plugins.v1:${owner}` : "";
  const store = useMemo(() => {
    const existing = stores.get(scope);
    if (existing) return existing;
    const next = createPluginLibrary(scope);
    stores.set(scope, next);
    return next;
  }, [scope]);
  const state = useSyncExternalStore(store.subscribe, store.get);
  return { ...state, refresh: store.refresh, write: store.write };
}

export function readPluginLibrarySettings(
  owner: string,
  key: string,
): Record<string, PluginSettingValue> {
  const scope = owner ? `plugins.v1:${owner}` : "";
  const store = stores.get(scope);
  if (!store) return {};
  const row = store.get().installed.find((entry) => entry.release.key === key);
  return row?.settings ? { ...row.settings } : {};
}

export async function writePluginLibrarySettings(
  owner: string,
  key: string,
  next: Record<string, PluginSettingValue>,
): Promise<void> {
  const scope = owner ? `plugins.v1:${owner}` : "";
  const store = stores.get(scope);
  if (!store) return;
  for (const [settingKey, value] of Object.entries(next)) {
    if (typeof value !== "string" && typeof value !== "number" && typeof value !== "boolean") {
      continue;
    }
    const current = store.get();
    if (current.revision < 0) return;
    const row = current.installed.find((entry) => entry.release.key === key);
    if (!row || row.settings?.[settingKey] === value) continue;
    try {
      await store.write(current.revision, { setSetting: key, key: settingKey, value });
    } catch {
      // Ignore schema/revision errors; local storage fallback still preserves values.
    }
  }
}
