import { useCallback, useMemo, useRef } from "react";
import { Cpu, Zap } from "lucide-react";
import {
  AgentLogo,
  MenuCheckItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  ModelPicker,
  type ActionBarItem,
  type ActionBarMode,
} from "@misty-ui/desktop";
import type { TerminalAgentId } from "@features/agents";
import {
  chatEffort,
  useChatChoices,
  useComposerChoices,
  useEngineLastModels,
  useEngineSpeed,
  useModelEfforts,
} from "@features/agents/composerControls";
import { registerModelShortcuts } from "@features/settings/shortcuts";
import { openHubSection } from "@shared/lib/hubRoute";
import {
  effortLabel,
  effortNote,
  modelEfforts,
  shownModel,
  usablePick,
  type EngineModel,
} from "@misty/agent-kit/engines/engineModels";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import type { BuildThread } from "./buildThreads";
import {
  decodeChoice,
  encodeChoice,
  pickerCatalog,
  useAllEngineModels,
  type EngineOption,
} from "./engineModelCatalog";

/** Build's one picker over every installed agent's models, at the end of the composer's bar. */
export function useBuildComposerExtras({
  account,
  thread,
  checkout,
  engineOptions,
  activeEngine,
  activeEngineLabel,
  disabled,
  onSelectEngine,
}: {
  account: string;
  thread: BuildThread;
  checkout?: string;
  engineOptions: readonly EngineOption[];
  activeEngine?: TerminalAgentId;
  activeEngineLabel?: string;
  disabled: boolean;
  onSelectEngine(engine: TerminalAgentId): void;
}): { items: ActionBarItem[]; openModelPicker(): void } {
  const hostId = parseRemoteFolder(checkout)?.hostId;
  const modelsByEngine = useAllEngineModels(engineOptions, hostId);
  const choices = useChatChoices(thread.id);
  const pickerOpenRef = useRef<(() => void) | null>(null);

  const openModelPicker = useCallback(() => {
    pickerOpenRef.current?.();
  }, []);

  const catalog = useMemo(
    () => pickerCatalog(engineOptions, modelsByEngine),
    [engineOptions, modelsByEngine],
  );

  const activeModels = activeEngine ? modelsByEngine?.[activeEngine] : undefined;
  const savedModel = useEngineLastModels((state) =>
    activeEngine ? state.byEngine[activeEngine] : undefined,
  );
  const activeSelection = useMemo(() => {
    if (!activeEngine) {
      return {
        value: "",
        shown: "Choose model",
        effort: "",
        efforts: [] as string[],
        currentModel: undefined as EngineModel | undefined,
      };
    }
    if (!activeModels || activeModels.length === 0) {
      return {
        value: encodeChoice(activeEngine, "default"),
        shown: activeEngineLabel ?? activeEngine,
        effort: "",
        efforts: [] as string[],
        currentModel: undefined as EngineModel | undefined,
      };
    }
    const preferredModel = choices.model || (!thread.started ? savedModel : "") || "";
    const currentId = usablePick(activeEngine, activeModels, preferredModel);
    const { current, value: modelId, label } = shownModel(activeModels, currentId);
    const efforts = modelEfforts(activeEngine, current);
    const effort = efforts.length
      ? chatEffort({
          engine: activeEngine,
          modelId,
          model: current,
          chosen: choices.effort || undefined,
        })
      : "";
    return {
      value: encodeChoice(activeEngine, modelId),
      shown: label,
      effort,
      efforts,
      currentModel: current,
    };
  }, [
    activeEngine,
    activeEngineLabel,
    activeModels,
    choices.effort,
    choices.model,
    savedModel,
    thread.started,
  ]);

  const speed = useEngineSpeed(hostId ? undefined : activeEngine, activeSelection.currentModel);

  const items = useMemo<ActionBarItem[]>(() => {
    const out: ActionBarItem[] = [];

    if (engineOptions.length > 0) {
      const icon = activeEngine ? <AgentLogo agent={activeEngine} /> : Cpu;

      const effortFor = (encoded: string) => {
        const parsed = catalog.entryByValue.get(encoded) ?? decodeChoice(encoded);
        if (!parsed) return "";
        const levels = modelEfforts(parsed.engine, parsed.model);
        if (!levels.length) return "";
        return chatEffort({
          engine: parsed.engine,
          modelId: parsed.modelId,
          model: parsed.model,
          chosen: encoded === activeSelection.value ? choices.effort || undefined : undefined,
        });
      };

      const pick = (encoded: string, level: string) => {
        const parsed = catalog.entryByValue.get(encoded) ?? decodeChoice(encoded);
        if (!parsed) return;
        onSelectEngine(parsed.engine);
        useComposerChoices.getState().choose(account, thread.id, {
          model: parsed.modelId,
          effort: level,
        });
        if (parsed.modelId) {
          useEngineLastModels.getState().remember(parsed.engine, parsed.modelId);
        }
        if (parsed.modelId && level) {
          useModelEfforts.getState().remember(parsed.engine, parsed.modelId, level);
        }
      };

      const setEffort = (level: string) => {
        if (!activeEngine) return;
        const parsed = decodeChoice(activeSelection.value);
        const modelId = parsed?.modelId ?? "";
        useComposerChoices.getState().choose(account, thread.id, { effort: level });
        if (modelId && level) {
          useModelEfforts.getState().remember(activeEngine, modelId, level);
        }
      };

      const fallbackRows = (
        <>
          <MenuRadioGroup
            value={activeSelection.value}
            onValueChange={(next) => pick(next, effortFor(next))}
          >
            {(catalog.pickerModels ?? []).map((model) => (
              <MenuRadioItem key={model.value} value={model.value} label={model.label} />
            ))}
          </MenuRadioGroup>
          {activeSelection.efforts.length ? (
            <>
              <MenuSeparator />
              <MenuRadioGroup value={activeSelection.effort} onValueChange={setEffort}>
                {activeSelection.efforts.map((level) => (
                  <MenuRadioItem
                    key={level}
                    value={level}
                    label={effortLabel(level, activeSelection.currentModel)}
                  />
                ))}
              </MenuRadioGroup>
            </>
          ) : null}
          {speed ? (
            <>
              <MenuSeparator />
              <MenuCheckItem
                icon={Zap}
                label={speed.label}
                checked={speed.on}
                onCheckedChange={speed.onChange}
              />
            </>
          ) : null}
        </>
      );

      out.push({
        id: "model",
        icon,
        label: activeSelection.effort
          ? `${activeSelection.shown}, ${effortLabel(activeSelection.effort, activeSelection.currentModel)}`
          : activeSelection.shown,
        priority: 6,
        shrink: true,
        place: "end",
        disabled,
        menu: fallbackRows,
        render: (mode: ActionBarMode) => (
          <ModelPicker
            registerShortcuts={registerModelShortcuts}
            registerControls={(element, control) => {
              const visible = !element.closest("[inert], [aria-hidden='true']");
              if (visible) pickerOpenRef.current = control.open;
              return () => {
                if (visible && pickerOpenRef.current === control.open) {
                  pickerOpenRef.current = null;
                }
              };
            }}
            label="Model"
            icon={icon}
            models={catalog.pickerModels}
            value={activeSelection.value}
            shown={activeSelection.shown}
            effort={activeSelection.effort}
            efforts={activeSelection.efforts}
            effortFor={effortFor}
            effortLabel={(level) => effortLabel(level, activeSelection.currentModel)}
            effortNote={(level) => effortNote(level, activeSelection.currentModel)}
            onPick={pick}
            onEffort={setEffort}
            speed={speed}
            agents={engineOptions.map((option) => ({
              ...option,
              icon: <AgentLogo agent={option.value} />,
            }))}
            onManageAgents={() => openHubSection("engines-clis")}
            align="end"
            mode={mode}
            disabled={disabled}
          />
        ),
      });
    }

    return out;
  }, [
    account,
    activeEngine,
    activeSelection,
    catalog,
    choices.effort,
    disabled,
    engineOptions,
    onSelectEngine,
    speed,
    thread.id,
  ]);

  return { items, openModelPicker };
}
