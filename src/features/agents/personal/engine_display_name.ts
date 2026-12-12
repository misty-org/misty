import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";

export function engineDisplayName(engine: string): string {
  return ENGINE_NAMES[engine as EngineId] ?? engine;
}
