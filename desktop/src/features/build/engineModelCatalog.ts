import { useEffect, useMemo, useState } from "react";
import type { ModelPickerModel } from "@misty-ui/desktop";
import type { TerminalAgentId } from "@features/agents";
import { engineModels } from "@features/agents/composerControls";
import { modelEfforts, type EngineModel } from "@misty/agent-kit/engines/engineModels";
import { useAgentsOn } from "./workspaces/elsewhere/agentsElsewhere";

export interface EngineOption {
  value: TerminalAgentId;
  label: string;
}

const VALUE_SEPARATOR = "\0";

export function encodeChoice(engine: string, modelId: string): string {
  return `${engine}${VALUE_SEPARATOR}${modelId}`;
}

export function decodeChoice(
  encoded: string,
): { engine: TerminalAgentId; modelId: string; model?: EngineModel } | null {
  const index = encoded.indexOf(VALUE_SEPARATOR);
  if (index <= 0) return null;
  return {
    engine: encoded.slice(0, index) as TerminalAgentId,
    modelId: encoded.slice(index + 1) || "default",
  };
}

/** Loads models across all installed engines so Build can offer one unified searchable model picker. */
export function useAllEngineModels(
  engineOptions: ReadonlyArray<Pick<EngineOption, "value">>,
  hostId: string | undefined,
): Record<string, EngineModel[]> | undefined {
  const { agents: remoteAgents } = useAgentsOn(hostId);
  const [localByEngine, setLocalByEngine] = useState<Record<string, EngineModel[]>>();
  const engineKey = engineOptions.map((opt) => opt.value).join(",");

  useEffect(() => {
    if (hostId) return;
    if (!engineOptions.length) {
      setLocalByEngine({});
      return;
    }
    let active = true;
    const ids = engineOptions.map((opt) => opt.value);
    void Promise.all(
      ids.map(async (id) => {
        const list = await engineModels(id).catch(() => [] as EngineModel[]);
        return [id, list] as const;
      }),
    ).then((entries) => {
      if (!active) return;
      setLocalByEngine(Object.fromEntries(entries));
    });
    return () => {
      active = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed by engineKey
  }, [engineKey, hostId]);

  return useMemo(() => {
    if (hostId) {
      if (!remoteAgents) return undefined;
      const map: Record<string, EngineModel[]> = {};
      for (const agent of remoteAgents) {
        map[agent.id] = agent.models ?? [];
      }
      return map;
    }
    return localByEngine;
  }, [hostId, localByEngine, remoteAgents]);
}

/** Every agent's models as the picker lists them, and what each one stands for. */
export function pickerCatalog(
  engineOptions: readonly EngineOption[],
  modelsByEngine: Record<string, EngineModel[]> | undefined,
) {
  if (modelsByEngine === undefined) {
    return {
      pickerModels: undefined as ModelPickerModel[] | undefined,
      entryByValue: new Map<
        string,
        { engine: TerminalAgentId; modelId: string; model?: EngineModel }
      >(),
    };
  }
  const pickerModels: ModelPickerModel[] = [];
  const entryByValue = new Map<
    string,
    { engine: TerminalAgentId; modelId: string; model?: EngineModel }
  >();
  for (const option of engineOptions) {
    const raw = modelsByEngine[option.value] ?? [];
    if (raw.length === 0) {
      const value = encodeChoice(option.value, "default");
      pickerModels.push({
        value,
        label: option.label,
        detail: option.value,
        efforts: [],
        keywords: [option.label, option.value],
        section: "main",
        provider: option.label,
      });
      entryByValue.set(value, { engine: option.value, modelId: "default" });
      continue;
    }
    for (const model of raw) {
      const value = encodeChoice(option.value, model.id);
      pickerModels.push({
        value,
        label: model.label,
        detail: model.id !== "default" ? `${option.label}, ${model.id}` : option.label,
        efforts: modelEfforts(option.value, model),
        keywords: [option.label, option.value, model.id, model.label],
        section: model.section === "more" ? "more" : "main",
        provider: option.label,
      });
      entryByValue.set(value, { engine: option.value, modelId: model.id, model });
    }
  }
  return { pickerModels, entryByValue };
}
