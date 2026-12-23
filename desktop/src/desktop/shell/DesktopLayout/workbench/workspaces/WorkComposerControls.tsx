import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Zap } from "lucide-react";
import { MenuRadioGroup, MenuRadioItem, type ActionBarItem, type devicePlatform } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { resolveEngineMode } from "@misty/work/engines/engine_modes";
import {
  composerPicker,
  engineModeItem,
  modelEffortItem,
  useEngineModels,
  useChatChoices,
  useComposerChoices,
  useEngineModes,
  usePermissionMode,
  useCollaborationStore,
} from "@/features/agents/composer_controls";
import {
  fastSpeed,
  mistyEngine,
  modelNamed,
  runsFast,
  usablePick,
  withSpeed,
  type EngineModel,
  type EngineSpeedSettings,
} from "@misty/work/engines/engine_models";
import { WorkspaceDeviceMenu } from "@/desktop/shell/DesktopLayout/workbench/WorkspaceDeviceMenu";

export interface WorkLocalDevice {
  platform: ReturnType<typeof devicePlatform>;
  label: string;
}

function useEngineSpeedControl(
  engine: string | undefined,
  model: EngineModel | undefined,
  disabled: boolean,
): ActionBarItem | null {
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
  if (!engine || !fast || !settings) return null;
  const isFast = runsFast(engine, settings, fast.tier);
  const setFast = (next: boolean) => {
    const changed = withSpeed(engine, settings, fast.tier, next);
    setSettings(changed);
    void invoke("engine_settings_set", { settings: changed }).catch(() => setSettings(settings));
  };
  return composerPicker({
    id: "speed",
    icon: Zap,
    name: "Speed",
    value: isFast ? fast.label || "Fast" : "Normal",
    priority: 4,
    disabled,
    rows: (
      <MenuRadioGroup
        value={isFast ? "fast" : "normal"}
        onValueChange={(value) => setFast(value === "fast")}
      >
        <MenuRadioItem value="normal" label="Normal" />
        <MenuRadioItem value="fast" icon={Zap} label={fast.label || "Fast"} />
      </MenuRadioGroup>
    ),
  });
}

/**
 * Shared engine-aware runtime controls for Work page composers:
 * left side: Model, Effort, Speed, Mode (all pulled from the active engine provider);
 * right side: Device (`WorkspaceDeviceMenu`).
 */
export function useWorkComposerControls(input: {
  account: string;
  scope: string;
  conversationId: string;
  engine: string | undefined;
  localDevice: WorkLocalDevice;
  disabled?: boolean;
}): { items: ActionBarItem[]; deviceControl: ReactNode } {
  const { account, scope, conversationId, engine, localDevice, disabled = false } = input;
  const models = useEngineModels(engine);
  const choices = useChatChoices(conversationId);
  const modes = useEngineModes(engine);
  const savedMode = usePermissionMode(conversationId);
  const planning = useCollaborationStore((s) =>
    conversationId ? s.modeFor(conversationId) === "plan" : s.draftMode === "plan",
  );
  const currentMode = useMemo(
    () => resolveEngineMode(modes, savedMode, planning),
    [modes, savedMode, planning],
  );

  useEffect(() => {
    if (account && conversationId) {
      void useComposerChoices.getState().load(account, conversationId);
    }
  }, [account, conversationId]);

  const currentModel = useMemo(() => {
    if (!engine || engine === mistyEngine) return undefined;
    const currentId = usablePick(engine, models, choices.model || "");
    return modelNamed(models, currentId);
  }, [engine, models, choices.model]);

  const speedItem = useEngineSpeedControl(engine, currentModel, disabled);

  const items = useMemo<ActionBarItem[]>(() => {
    const out: ActionBarItem[] = [];
    const modelItem = modelEffortItem({
      accountId: account,
      conversationId,
      engine,
      models,
      choices,
      disabled,
    });
    if (modelItem) out.push(modelItem);

    if (speedItem) out.push(speedItem);

    const modeItem = engineModeItem({
      conversationId,
      modes,
      current: currentMode,
      disabled,
    });
    if (modeItem) out.push(modeItem);

    return out;
  }, [account, choices, conversationId, currentMode, disabled, engine, models, modes, speedItem]);

  const deviceControl = useMemo<ReactNode>(
    () => (
      <WorkspaceDeviceMenu
        scope={scope}
        sessionId={conversationId}
        localDevice={localDevice}
        iconOnly={false}
        disabled={disabled}
      />
    ),
    [conversationId, disabled, localDevice, scope],
  );

  return { items, deviceControl };
}
