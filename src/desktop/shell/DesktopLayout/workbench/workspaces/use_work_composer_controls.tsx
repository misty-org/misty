import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Zap } from "lucide-react";
import {
  MenuRadioGroup,
  MenuRadioItem,
  devicePlatform,
  type ActionBarItem,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import {
  composerPicker,
  engineModeItem,
  modelEffortItem,
  useEngineModels,
} from "@/features/agents/conversations/composer/controls/ComposerControls";
import {
  useChatChoices,
  useComposerChoices,
} from "@/features/agents/conversations/composer/controls/composer_choices";
import { resolveEngineMode, useEngineModes } from "@/features/agents/engines/engine_modes";
import {
  mistyEngine,
  modelNamed,
  usablePick,
  type EngineModel,
} from "@/features/agents/engines/engines_api";
import { usePermissionMode } from "@/features/agents/plans/permission_mode";
import { useCollaborationStore } from "@/features/agents/plans/store";
import { WorkspaceDeviceMenu } from "../WorkspaceDeviceMenu";

export interface WorkLocalDevice {
  platform: ReturnType<typeof devicePlatform>;
  label: string;
}

interface EngineSettings {
  codexServiceTier?: string | null;
  claudeFastMode?: boolean | null;
  [key: string]: unknown;
}

function useEngineSpeedControl(
  engine: string | undefined,
  model: EngineModel | undefined,
  disabled: boolean,
): ActionBarItem | null {
  const fast = model?.fast;
  const offered = Boolean(fast) && (engine === "claude" || engine === "codex");
  const [settings, setSettings] = useState<EngineSettings>();
  useEffect(() => {
    if (!offered) return;
    let active = true;
    void invoke<EngineSettings>("engine_settings_get")
      .then((next) => {
        if (active) setSettings(next);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [offered]);
  if (!offered || !fast || !settings) return null;
  const isFast =
    engine === "claude"
      ? settings.claudeFastMode === true
      : settings.codexServiceTier === fast.tier;
  const setFast = (next: boolean) => {
    const changed =
      engine === "claude"
        ? { ...settings, claudeFastMode: next ? true : null }
        : { ...settings, codexServiceTier: next ? fast.tier : null };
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
