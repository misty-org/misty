import { effectiveEffort, type EngineModel } from "@misty/work/engines/engine_models";
import { rememberedEffort } from "./composer_choices";

/** The level a turn runs at on this computer, which remembers the last one used with each model. */
export function chatEffort(input: {
  engine: string | undefined;
  modelId: string;
  model?: EngineModel;
  chosen?: string;
}): string {
  const { engine, modelId, model, chosen } = input;
  return effectiveEffort({
    engine,
    model,
    chosen,
    remembered: rememberedEffort(engine, model?.id ?? modelId),
  });
}
