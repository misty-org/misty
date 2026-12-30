import { useEffect } from "react";
import { useAuth } from "./sessions/auth_state";
import { useSettingsStore } from "@/features/settings";
import { useDevicePreferences } from "@/features/settings";
import { mutateState } from "@/features/settings";

const scope = "hosted";

export function DevicePreferencesBridge() {
  const { transitioning } = useAuth();
  const loaded = useSettingsStore((s) => s.loaded);
  const available = useSettingsStore((s) => s.settings !== null);
  useEffect(() => {
    if (!useSettingsStore.getState().loaded) void useSettingsStore.getState().load();
  }, []);
  useEffect(() => {
    if (!loaded || !available || transitioning) return;
    let active = true;
    const initialize = async () => {
      const seed = await mutateState<Record<string, unknown>>(
        `settings-baseline:${scope}`,
        () => {
          return useSettingsStore.getState().settings?.document ?? {};
        },
        (s) => {
          const document = useSettingsStore.getState().settings?.document ?? {};
          const shortcuts = (s.shortcuts ?? {}) as Record<string, unknown>;
          return {
            ...s,
            shortcuts: {
              ...shortcuts,
              overrides_json:
                shortcuts.overrides_json ??
                (document.shortcuts as Record<string, unknown> | undefined)?.overrides_json ??
                "[]",
            },
          };
        },
      );
      if (!active) return;
      await useDevicePreferences.getState().configure(JSON.stringify([scope]), seed);
    };
    void initialize().catch((error) => useDevicePreferences.setState({ error: String(error) }));
    return () => {
      active = false;
      useDevicePreferences.getState().disconnect();
    };
  }, [loaded, available, transitioning]);
  return null;
}
