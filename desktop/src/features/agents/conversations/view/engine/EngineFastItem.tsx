import { Zap } from "lucide-react";
import { useEffect, useState } from "react";
import { invoke } from "@/native/invoke";
import { MenuCheckItem, MenuSeparator } from "@misty/ui";
import {
  fastSpeed,
  runsFast,
  withSpeed,
  type EngineModel,
  type EngineSpeedSettings,
} from "@misty/work/engines/engine_models";

export function EngineFastItem({ engine, model }: { engine?: string; model?: EngineModel }) {
  const fast = fastSpeed(engine, model);
  const [settings, setSettings] = useState<EngineSpeedSettings>();
  const offered = Boolean(fast);
  useEffect(() => {
    if (!offered) return;
    void invoke<EngineSpeedSettings>("engine_settings_get")
      .then(setSettings)
      .catch(() => undefined);
  }, [offered]);
  if (!engine || !fast || !settings) return null;
  const on = runsFast(engine, settings, fast.tier);
  const toggle = (next: boolean) => {
    const changed = withSpeed(engine, settings, fast.tier, next);
    setSettings(changed);
    void invoke("engine_settings_set", { settings: changed }).catch(() => setSettings(settings));
  };
  return (
    <>
      <MenuSeparator />
      <MenuCheckItem icon={Zap} label={fast.label} checked={on} onCheckedChange={toggle} />
    </>
  );
}
