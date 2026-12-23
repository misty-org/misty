import type { EngineModeOption } from "./engine_modes";
import { modelName } from "./model_names";

/** Misty's own agent. The others run through a CLI on the owner's computer. */
export const mistyEngine = "misty";

export interface EngineInfo {
  id: string;
  name: string;
  installed: boolean;
  version: string | null;
  supportsImages?: boolean;
  supportsWorkerWorktrees?: boolean;
  supportsTopLevelWorkerWorktrees?: boolean;
  supportsWorkerRepositorySelection?: boolean;
  supportsMcp?: boolean;
  supportsWebSearch?: boolean;
  supportsEffort?: boolean;
  modes?: EngineModeOption[];
}

export interface EngineModel {
  id: string;
  label: string;
  detail?: string | null;
  runs?: string | null;
  efforts?: EngineEffort[] | null;
  defaultEffort?: string | null;
  contextWindow?: number | null;
  section?: "main" | "more" | null;
  fast?: { label: string; tier: string } | null;
  notice?: string | null;
  default: boolean;
}

export interface EngineEffort {
  id: string;
  name?: string;
  description?: string;
  badge?: string;
}

const ACCOUNT_LISTED = new Set(["codex"]);

export function usablePick(
  engine: string,
  models: readonly EngineModel[] | undefined,
  id: string,
): string {
  if (engine === "gemini") return "";
  if (!id || !ACCOUNT_LISTED.has(engine) || !models?.length) return id;
  return models.some((model) => model.id === id) ? id : "";
}

export function modelNamed(
  models: readonly EngineModel[] | undefined,
  id: string,
): EngineModel | undefined {
  return id ? models?.find((model) => model.id === id) : models?.find((model) => model.default);
}

export function modelEfforts(engine: string | undefined, model?: EngineModel): string[] {
  if (!engine || engine === mistyEngine) return [];
  return model?.efforts?.map((level) => level.id) ?? [];
}

export function effortLabel(effort: string, model?: EngineModel): string {
  const named = model?.efforts?.find((level) => level.id === effort)?.name;
  if (named) return named;
  return effort === "xhigh" ? "Extra high" : effort.charAt(0).toUpperCase() + effort.slice(1);
}

export function effortNote(effort: string, model?: EngineModel): string | undefined {
  return model?.efforts?.find((level) => level.id === effort)?.badge ?? undefined;
}

export function pickEffort(
  levels: readonly string[],
  candidates: ReadonlyArray<string | null | undefined>,
): string {
  for (const level of [...candidates, "medium"]) if (level && levels.includes(level)) return level;
  return levels[0] ?? "";
}

/** The level a turn runs at: the one that was chosen, the one last used with this model, or the model's own. */
export function effectiveEffort(input: {
  engine: string | undefined;
  model?: EngineModel;
  chosen?: string;
  remembered?: string;
}): string {
  return pickEffort(modelEfforts(input.engine, input.model), [
    input.chosen,
    input.remembered,
    input.model?.defaultEffort,
  ]);
}

/** What the composer shows for the chosen model. */
export function shownModel(models: readonly EngineModel[] | undefined, id: string) {
  const current = modelNamed(models, id);
  const list = [...(models ?? [])];
  // It may have been removed, or the list may not be here yet. What was chosen stays in sight.
  if (id && !current) list.unshift({ id, label: modelName(id, id), default: false });
  return {
    current,
    list,
    value: current?.id ?? id,
    label: current ? current.runs || current.label : id ? modelName(id, id) : "Default model",
  };
}

/** The two settings that hold whether an agent runs faster at a higher price. */
export interface EngineSpeedSettings {
  codexServiceTier?: string | null;
  claudeFastMode?: boolean | null;
}

/** The faster speed a model has, when its agent can be told to use it. */
export const fastSpeed = (engine: string | undefined, model: EngineModel | undefined) =>
  engine === "claude" || engine === "codex" ? (model?.fast ?? undefined) : undefined;

export const runsFast = (engine: string, settings: EngineSpeedSettings, tier: string) =>
  engine === "claude" ? settings.claudeFastMode === true : settings.codexServiceTier === tier;

export const withSpeed = <T extends EngineSpeedSettings>(
  engine: string,
  settings: T,
  tier: string,
  fast: boolean,
): T =>
  engine === "claude"
    ? { ...settings, claudeFastMode: fast ? true : null }
    : { ...settings, codexServiceTier: fast ? tier : null };
