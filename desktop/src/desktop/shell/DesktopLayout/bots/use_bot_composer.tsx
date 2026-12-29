import { useMemo } from "react";
import { CalendarClock, Monitor } from "lucide-react";
import {
  AgentLogo,
  MenuRadioGroup,
  MenuRadioItem,
  ModelPicker,
  type ActionBarItem,
  type PathLineSegment,
} from "@misty/ui";
import { shownModel, usablePick } from "@misty/work/engines/engine_models";
import type { TerminalAgentId } from "@/features/agents";
import { registerComposerControl } from "@/features/agents/composer_controls";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import type { StoredBotRecord } from "@/features/sessions";
import { registerModelShortcuts } from "@/features/shortcuts";
import { openHubSection } from "@/shared/lib/hub_route";
import {
  decodeChoice,
  encodeChoice,
  pickerCatalog,
  useAllEngineModels,
} from "@/desktop/shell/DesktopLayout/workbench/BuildComposerControls";
import { nextRunText, useNextRuns } from "./bot_automations";
import { saveBotChange } from "./bot_cards";
import type { BotComputer } from "./use_computers";

/**
 * A thread's composer bar and the line under it, for a Bot. The model is on its card, so picking one
 * changes the Bot everywhere. Where a thread says which folder and branch it works in, a Bot says
 * which computer it lives on and when it next works by itself.
 */
export function useBotComposer({
  bot,
  computer,
  onAbout,
  onSchedules,
}: {
  bot: StoredBotRecord;
  computer: BotComputer;
  onAbout(): void;
  onSchedules(): void;
}): { items: ActionBarItem[]; path: PathLineSegment[] } {
  const engineKey = [...new Set([bot.provider, ...computer.engines])].filter(Boolean).join(",");
  const engines = useMemo(
    () =>
      engineKey
        .split(",")
        .filter(Boolean)
        .map((id) => ({ value: id as TerminalAgentId, label: engineDisplayName(id) })),
    [engineKey],
  );
  const modelsByEngine = useAllEngineModels(
    engines,
    computer.here ? undefined : `device:${computer.id}`,
  );
  const next = useNextRuns(bot.account).get(bot.botId);

  const items = useMemo<ActionBarItem[]>(() => {
    if (!engines.length) return [];
    const own = modelsByEngine?.[bot.provider];
    const current = own?.length
      ? shownModel(own, usablePick(bot.provider, own, bot.model || ""))
      : undefined;
    const value = encodeChoice(bot.provider, current?.value ?? "default");
    const shown = current?.label ?? (bot.model || engineDisplayName(bot.provider));
    // How hard it thinks isn't on a Bot's card, so its picker offers no levels.
    const models = pickerCatalog(engines, modelsByEngine).pickerModels?.map((model) => ({
      ...model,
      efforts: [],
    }));
    const pick = (encoded: string) => {
      const choice = decodeChoice(encoded);
      if (!choice || encoded === value) return;
      const model = choice.modelId === "default" ? "" : choice.modelId;
      const name = models?.find((item) => item.value === encoded)?.label ?? choice.modelId;
      void saveBotChange(
        bot,
        { card: { provider: choice.engine, model } },
        `${bot.name} runs on ${name}`,
      );
    };
    const icon = <AgentLogo agent={bot.provider} />;
    return [
      {
        id: "model",
        icon,
        label: shown,
        priority: 6,
        shrink: true,
        place: "end",
        menu: (
          <MenuRadioGroup value={value} onValueChange={pick}>
            {(models ?? []).map((model) => (
              <MenuRadioItem key={model.value} value={model.value} label={model.label} />
            ))}
          </MenuRadioGroup>
        ),
        render: (mode) => (
          <ModelPicker
            registerShortcuts={registerModelShortcuts}
            registerControls={registerComposerControl}
            label="Model"
            icon={icon}
            models={models}
            value={value}
            shown={shown}
            effort=""
            efforts={[]}
            effortFor={() => ""}
            effortLabel={(level) => level}
            onPick={pick}
            onEffort={() => {}}
            agents={engines.map((engine) => ({
              ...engine,
              icon: <AgentLogo agent={engine.value} />,
            }))}
            onManageAgents={() => openHubSection("engines-clis")}
            align="end"
            mode={mode}
          />
        ),
      },
    ];
  }, [bot, engines, modelsByEngine]);

  const path: PathLineSegment[] = [
    { id: "computer", icon: Monitor, label: computer.name || "This computer", onSelect: onAbout },
    {
      id: "schedule",
      icon: CalendarClock,
      label: next ? `Next ${nextRunText(next)}` : "No automations",
      onSelect: onSchedules,
    },
  ];
  return { items, path };
}
