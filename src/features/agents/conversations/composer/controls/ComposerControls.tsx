import { registerComposerControl } from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
import { registerModelShortcuts } from "@/features/shortcuts";
import {
  ClipboardList,
  Cpu,
  Globe,
  Keyboard,
  Shield,
  ShieldCheck,
  ShieldOff,
  X,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  hasMark,
  IconButton,
  Mark,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  ModelPicker,
  Surface,
  Text,
  type ActionBarItem,
  type ActionBarMode,
  type ButtonIcon,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import { captureAttachmentFromDataUrl } from "@/features/agents/runs/invocations/capture_attachment";
import { EngineFastItem } from "@/features/agents/conversations/view/engine/EngineFastItem";
import { chooseEngineMode } from "@/features/agents/plans/permission_mode";
import type { EngineModeKind, EngineModeOption } from "@/features/agents/engines/engine_modes";
import {
  engineModels,
  mistyEngine,
  modelNamed,
  usablePick,
  type EngineModel,
} from "@/features/agents/engines/engines_api";
import { modelName } from "@/features/agents/engines/model_names";
import { useComposerChoices, useModelEfforts, type ComposerChoices } from "./composer_choices";
import { effectiveEffort, effortLabel, effortNote, modelEfforts } from "./engine_options";
import { useComposerVim } from "./composer_vim";
import type { VimMode } from "./vim_keys";

export async function captureRegionFile(): Promise<File | null> {
  const shot = await invoke<{ dataUrl: string; width: number; height: number } | null>(
    "misty_capture_region",
  );
  if (!shot) return null;
  const capture = await captureAttachmentFromDataUrl(shot.dataUrl, shot.width, shot.height);
  const [head, data] = capture.dataUrl.split(",", 2);
  const type = /^data:([^;]+)/.exec(head)?.[1] ?? "image/jpeg";
  const bytes = Uint8Array.from(window.atob(data), (character) => character.charCodeAt(0));
  return new File([bytes], "Screen capture.jpg", { type });
}

type Picker = {
  id: string;
  icon: ActionBarItem["icon"];
  name: string;
  value: string;
  priority: number;
  rows: ReactNode;
  disabled?: boolean;
  shrink?: boolean;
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
    render: (mode: ActionBarMode) => <ComposerMenu input={input} mode={mode} />,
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
          ref={trigger}
          data-composer-control={input.id}
        />
      ) : (
        <MenuTrigger
          label={input.name}
          icon={icon}
          value={input.value}
          chevron={false}
          disabled={input.disabled}
          className="max-w-full [&_[data-platform-mark=apple]]:-translate-y-px"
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

export function engineModeItem(props: {
  conversationId?: string;
  modes: EngineModeOption[];
  current?: EngineModeOption;
  disabled?: boolean;
}): ActionBarItem | null {
  const { modes, current } = props;
  if (modes.length < 2 || !current) return null;
  const rows = (
    <>
      <MenuRadioGroup
        value={current.id}
        onValueChange={(id) => {
          const next = modes.find((mode) => mode.id === id);
          if (next) void chooseEngineMode(props.conversationId, next);
        }}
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
    name: "Mode",
    value: current.label,
    priority: 5,
    rows,
    disabled: props.disabled,
  });
}

export function vimItem(props: { on: boolean; mode: VimMode }): ActionBarItem | null {
  if (!props.on) return null;
  return composerPicker({
    id: "vim",
    icon: Keyboard,
    name: "Vim",
    value: props.mode === "normal" ? "Normal" : "Insert",
    priority: 2,
    rows: (
      <>
        <MenuItem
          label="Turn off Vim keys"
          onSelect={() => useComposerVim.getState().toggle(false)}
        />
      </>
    ),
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

export function modelEffortItem(props: {
  accountId: string;
  conversationId?: string;
  engine?: string;
  engineName?: string;
  models?: EngineModel[];
  choices: ComposerChoices;
  selectedModels?: string[];
  onModelsChange?(models: string[]): void;
  disabled?: boolean;
}): ActionBarItem | null {
  const engine = props.engine;
  if (!engine || engine === mistyEngine || engine === "gemini") return null;
  const currentId = usablePick(engine, props.models, props.choices.model || "");
  const current = modelNamed(props.models, currentId);
  const list = [...(props.models ?? [])];
  if (currentId && !current)
    list.unshift({ id: currentId, label: modelName(currentId, currentId), default: false });
  const value = current?.id ?? currentId;
  const shown = current
    ? current.runs || current.label
    : currentId
      ? modelName(currentId, currentId)
      : "Default model";
  const byId = new Map(list.map((model) => [model.id, model]));
  const effortFor = (id: string) =>
    effectiveEffort({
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
  // T3 Code ComposerFooterControls.tsx (3230a8a3, MIT © 2026 T3 Tools Inc.).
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
  const icon: ButtonIcon = hasMark(`engine:${engine}`) ? <Mark of={`engine:${engine}`} /> : Cpu;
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
          <EngineFastItem engine={engine} model={current} />
        </>
      ) : null}
    </>
  );
  return {
    id: "model",
    icon: icon as ActionBarItem["icon"],
    label: summary ?? (effort ? `${shown}, ${effortLabel(effort, current)}` : shown),
    priority: 6,
    shrink: true,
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
        effortRows={<EngineFastItem engine={engine} model={current} />}
        mode={mode}
        disabled={props.disabled}
      />
    ),
  };
}

export function BrowserChip(props: { onRemove(): void }) {
  return (
    <Surface
      as="span"
      tone="well"
      radius="md"
      className="inline-flex h-7 shrink-0 items-center gap-1.5 pr-1 pl-2.5"
    >
      <Text bare size="meta" tone="default" className="inline-flex items-center gap-1.5">
        <Globe aria-hidden className="shrink-0" />
        <span>Misty's browser</span>
      </Text>
      <IconButton label="Remove Misty's browser" size="sm" onClick={props.onRemove}>
        <X />
      </IconButton>
    </Surface>
  );
}
