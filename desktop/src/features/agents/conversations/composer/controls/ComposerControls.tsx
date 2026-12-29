import { registerComposerControl } from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
import { registerModelShortcuts } from "@/features/shortcuts";
import { ClipboardList, Shield, ShieldCheck, ShieldOff, Zap, type LucideIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import {
  AgentLogo,
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  ModelPicker,
  type ActionBarItem,
  type ActionBarMode,
  type ModelPickerSpeed,
} from "@misty/ui";
import { chooseMode } from "@/features/agents/plans/permission_mode";
import type { EngineModeKind, EngineModeOption } from "@misty/work/engines/engine_modes";
import {
  effortLabel,
  effortNote,
  mistyEngine,
  modelEfforts,
  shownModel,
  usablePick,
  type EngineModel,
} from "@misty/work/engines/engine_models";
import { engineModels } from "@/features/agents/engines/engines_api";
import { useComposerChoices, useModelEfforts, type ComposerChoices } from "./composer_choices";
import { chatEffort } from "./engine_options";

type Picker = {
  id: string;
  icon: ActionBarItem["icon"];
  name: string;
  value: string;
  priority: number;
  rows: ReactNode;
  disabled?: boolean;
  shrink?: boolean;
  /** Always its icon alone, with what is picked in the tooltip. */
  iconOnly?: boolean;
  /** Show a disclosure chevron next to the label when not icon-only. */
  chevron?: boolean;
  /** Optional trigger text/icon tone override. */
  triggerClassName?: string;
  onOpen?: () => void;
};
export function composerPicker(input: Picker): ActionBarItem {
  const { icon } = input;
  return {
    id: input.id,
    icon,
    label: input.value,
    priority: input.priority,
    shrink: input.shrink,
    disabled: input.disabled,
    menu: input.rows,
    render: (mode: ActionBarMode) => (
      <ComposerMenu input={input} mode={input.iconOnly ? "icon" : mode} />
    ),
  };
}

function ComposerMenu({ input, mode }: { input: Picker; mode: ActionBarMode }) {
  const { icon } = input;
  const [open, setOpen] = useState(false);
  const toggle = (next: boolean) => {
    setOpen(next);
    if (next) input.onOpen?.();
  };
  const trigger = (node: HTMLButtonElement | null) => {
    if (!node || input.disabled) return;
    return registerComposerControl(node, { open: () => toggle(true) });
  };
  return (
    <DropdownMenu open={open} onOpenChange={toggle}>
      {mode === "icon" ? (
        <MenuTrigger
          label={`${input.name}: ${input.value}`}
          iconOnly
          icon={icon}
          disabled={input.disabled}
          className={input.triggerClassName}
          ref={trigger}
          data-composer-control={input.id}
        />
      ) : (
        <MenuTrigger
          label={input.name}
          icon={icon}
          value={input.value}
          chevron={input.chevron ?? false}
          disabled={input.disabled}
          className={`max-w-full [&_[data-platform-mark=apple]]:-translate-y-px${input.triggerClassName ? ` ${input.triggerClassName}` : ""}`}
          ref={trigger}
          data-composer-control={input.id}
        />
      )}
      <DropdownMenuContent align="start" side="top" width="md" data-misty-layer-portal>
        {input.rows}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

const modeIcons: Record<EngineModeKind, LucideIcon> = {
  asks: Shield,
  edits: ShieldCheck,
  plans: ClipboardList,
  no_asking: ShieldOff,
};

const modeTriggerTones: Partial<Record<EngineModeKind, string>> = {
  plans: "text-tone-blue hover:text-tone-blue data-[state=open]:text-tone-blue",
  no_asking: "text-tone-amber hover:text-tone-amber data-[state=open]:text-tone-amber",
};

export function engineModeItem(props: {
  conversationId?: string;
  modes: EngineModeOption[];
  current?: EngineModeOption;
  disabled?: boolean;
  /** Show the permission mode label alongside its icon when the bar has room. */
  showLabel?: boolean;
}): ActionBarItem | null {
  const { modes, current, showLabel = false } = props;
  if (modes.length < 2 || !current) return null;
  const rows = (
    <>
      <MenuRadioGroup
        value={current.id}
        onValueChange={(id) => void chooseMode(props.conversationId, id)}
      >
        {modes.map((mode) => (
          <MenuRadioItem
            key={mode.id}
            icon={modeIcons[mode.kind]}
            value={mode.id}
            label={mode.label}
          />
        ))}
      </MenuRadioGroup>
    </>
  );
  return composerPicker({
    id: "mode",
    icon: modeIcons[current.kind],
    name: showLabel ? "Permissions" : "Mode",
    value: current.label,
    priority: 5,
    iconOnly: !showLabel,
    chevron: showLabel,
    triggerClassName: showLabel ? modeTriggerTones[current.kind] : undefined,
    rows,
    disabled: props.disabled,
  });
}

export function useEngineModels(engine: string | undefined) {
  const [models, setModels] = useState<{ engine: string; list: EngineModel[] }>();
  useEffect(() => {
    if (!engine || engine === mistyEngine) return;
    let current = true;
    void engineModels(engine).then((list) => current && setModels({ engine, list }));
    return () => {
      current = false;
    };
  }, [engine]);
  return models && models.engine === engine ? models.list : undefined;
}

/** The model, how hard it thinks and how fast it runs, as the bar's one long name. */
export function modelEffortItem(props: {
  accountId: string;
  conversationId?: string;
  engine?: string;
  speed?: ModelPickerSpeed;
  models?: EngineModel[];
  choices: ComposerChoices;
  selectedModels?: string[];
  onModelsChange?(models: string[]): void;
  disabled?: boolean;
}): ActionBarItem | null {
  const engine = props.engine;
  if (!engine || engine === mistyEngine || engine === "gemini") return null;
  const currentId = usablePick(engine, props.models, props.choices.model || "");
  const { current, list, value, label: shown } = shownModel(props.models, currentId);
  const byId = new Map(list.map((model) => [model.id, model]));
  const effortFor = (id: string) =>
    chatEffort({
      engine,
      modelId: id,
      model: byId.get(id),
      chosen: id === value ? props.choices.effort : undefined,
    });
  const efforts = modelEfforts(engine, current);
  const effort = efforts.length ? effortFor(value) : "";
  const choose = (patch: Partial<ComposerChoices>) =>
    useComposerChoices.getState().choose(props.accountId, props.conversationId, patch);
  const remember = (model: string, level: string) => {
    if (model && level) useModelEfforts.getState().remember(engine, model, level);
  };
  const pick = (model: string, level: string) => {
    props.onModelsChange?.([]);
    choose({ model, effort: level });
    remember(model, level);
  };
  const toggleModel = (model: string) => {
    if (!model || model === "default") return pick(model, effortFor(model));
    const selected = props.selectedModels?.length
      ? props.selectedModels
      : value && value !== "default"
        ? [value]
        : [];
    const next = selected.includes(model)
      ? selected.filter((id) => id !== model)
      : [...selected, model];
    if (next.length > 1) props.onModelsChange?.(next);
    else {
      const remaining = next[0] ?? value;
      pick(remaining, effortFor(remaining));
    }
  };
  const summary = props.selectedModels?.length
    ? `${props.selectedModels.length} models`
    : undefined;
  const setEffort = (level: string) => {
    choose({ effort: level });
    remember(value, level);
  };
  const icon = <AgentLogo agent={engine} />;
  const models =
    props.models === undefined
      ? undefined
      : list.map((model) => ({
          value: model.id,
          label: model.label,
          detail: model.detail ?? undefined,
          efforts: modelEfforts(engine, model),
          keywords: [model.id],
          section: model.section === "more" ? ("more" as const) : ("main" as const),
        }));
  const rows = (
    <>
      <MenuRadioGroup value={value} onValueChange={(model) => pick(model, effortFor(model))}>
        {list.map((model) => (
          <MenuRadioItem key={model.id} value={model.id} label={model.label} />
        ))}
      </MenuRadioGroup>
      {efforts.length ? (
        <>
          <MenuSeparator />
          <MenuRadioGroup value={effort} onValueChange={setEffort}>
            {efforts.map((level) => (
              <MenuRadioItem key={level} value={level} label={effortLabel(level, current)} />
            ))}
          </MenuRadioGroup>
        </>
      ) : null}
      {props.speed ? (
        <>
          <MenuSeparator />
          <MenuCheckItem
            icon={Zap}
            label={props.speed.label}
            checked={props.speed.on}
            onCheckedChange={props.speed.onChange}
          />
        </>
      ) : null}
    </>
  );
  return {
    id: "model",
    icon,
    label: summary ?? (effort ? `${shown}, ${effortLabel(effort, current)}` : shown),
    priority: 6,
    shrink: true,
    place: "end",
    disabled: props.disabled,
    menu: rows,
    render: (mode: ActionBarMode) => (
      <ModelPicker
        registerShortcuts={registerModelShortcuts}
        registerControls={registerComposerControl}
        label="Model"
        icon={icon}
        models={models}
        value={value}
        shown={summary ?? shown}
        selectedModels={summary ? props.selectedModels : undefined}
        onToggleModel={props.onModelsChange ? toggleModel : undefined}
        effort={effort}
        efforts={summary ? [] : efforts}
        effortFor={effortFor}
        effortLabel={(level) => effortLabel(level, current)}
        effortNote={(level) => effortNote(level, current)}
        onPick={pick}
        onEffort={setEffort}
        speed={props.speed}
        align="end"
        mode={mode}
        disabled={props.disabled}
      />
    ),
  };
}
