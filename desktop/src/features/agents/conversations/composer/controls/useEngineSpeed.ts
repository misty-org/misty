import { useEffect, useState } from "react";
import type { ModelPickerSpeed } from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import {
  fastSpeed,
  runsFast,
  withSpeed,
  type EngineModel,
  type EngineSpeedSettings,
} from "@misty/agent-kit/engines/engineModels";

/** The model's faster speed, which is a setting of this computer's own agents. */
export function useEngineSpeed(
  engine: string | undefined,
  model: EngineModel | undefined,
): ModelPickerSpeed | undefined {
  const fast = fastSpeed(engine, model);
  const offered = Boolean(fast);
  const [settings, setSettings] = useState<EngineSpeedSettings>();
  useEffect(() => {
    if (!offered) return;
    let active = true;
    void invoke<EngineSpeedSettings>("engine_settings_get")
      .then((next) => {
        if (active) setSettings(next);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [offered]);
  if (!engine || !fast || !settings) return undefined;
  return {
    label: fast.label || "Fast",
    on: runsFast(engine, settings, fast.tier),
    onChange(next) {
      const changed = withSpeed(engine, settings, fast.tier, next);
      setSettings(changed);
      void invoke("engine_settings_set", { settings: changed }).catch(() => setSettings(settings));
    },
  };
}
