import { useCallback } from "react";
import { useCachedResource } from "@api/cache/cachedResource";
import { invoke } from "@api/native/invoke";

export interface EngineSettings {
  binOverrides?: Record<string, unknown>;
  codexHome?: string | null;
  customModels?: Record<string, string[]>;
  [key: string]: unknown;
}

/** Changes the saved settings, and says why when that fails. */
export type SaveEngineSettings = (
  change: (settings: EngineSettings) => EngineSettings,
) => Promise<string | null>;

export const binKey = (engine: string) =>
  `${engine.replace(/-([a-z])/g, (_, letter: string) => letter.toUpperCase())}Bin`;

const ENGINE_SETTINGS_KEY = "engine-config/settings";

const engineSettingsAPI = {
  get: () => invoke<EngineSettings>("engine_settings_get"),
  async update(change: (settings: EngineSettings) => EngineSettings): Promise<EngineSettings> {
    const next = change(await invoke<EngineSettings>("engine_settings_get"));
    await invoke("engine_settings_set", { settings: next });
    return next;
  },
};

export function useEngineSettings() {
  const resource = useCachedResource(ENGINE_SETTINGS_KEY, engineSettingsAPI.get, {
    persist: "device",
  });
  const { set } = resource;
  const save = useCallback(
    async (change: (settings: EngineSettings) => EngineSettings): Promise<string | null> => {
      try {
        set(await engineSettingsAPI.update(change));
        return null;
      } catch (error) {
        return error instanceof Error ? error.message : String(error);
      }
    },
    [set],
  );
  const loadError =
    !resource.data && !resource.loading && resource.error
      ? resource.error instanceof Error
        ? resource.error.message
        : String(resource.error)
      : null;
  const { reload } = resource;
  const retry = useCallback(() => void reload(), [reload]);
  return { settings: resource.data ?? null, loadError, retry, save };
}
