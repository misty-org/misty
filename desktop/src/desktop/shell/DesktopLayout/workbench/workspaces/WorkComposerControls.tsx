import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Zap } from "lucide-react";
import { MenuRadioGroup, MenuRadioItem, type ActionBarItem, type devicePlatform } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { resolveEngineMode, type EngineModeOption } from "@misty/work/engines/engine_modes";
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
import { resolveProjectTarget, useRemoteTargetHealth } from "@/features/remote-projects";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { useAgentsOn } from "./elsewhere/agents_elsewhere";
import {
  WorkspaceDeviceMenu,
  type DeviceReadiness,
} from "@/desktop/shell/DesktopLayout/workbench/WorkspaceDeviceMenu";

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

const noModes: EngineModeOption[] = [];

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
  /** Where the agent works. On another computer, that one says what its agent offers. */
  folder?: string;
  workspaceId?: string;
  defaultDeviceId?: string | null;
  needsBrowser?: boolean;
  needsCommandLock?: boolean;
  requiredSiteOrigins?: readonly string[];
  disabled?: boolean;
}): {
  items: ActionBarItem[];
  deviceControl: ReactNode;
  deviceReadiness: DeviceReadiness;
} {
  const {
    account,
    scope,
    conversationId,
    engine,
    localDevice,
    folder,
    workspaceId,
    defaultDeviceId,
    needsBrowser,
    needsCommandLock,
    requiredSiteOrigins,
    disabled = false,
  } = input;
  const [deviceReadiness, setDeviceReadiness] = useState<DeviceReadiness>({
    canSend: true,
    selectedDeviceId: defaultDeviceId ?? null,
    label: localDevice.label,
  });
  const target = useMemo(
    () => (parseRemoteFolder(folder) ? resolveProjectTarget(null, account, folder!) : undefined),
    [account, folder],
  );
  const hostId = parseRemoteFolder(folder)?.hostId;
  const { agents } = useAgentsOn(hostId);
  const there = agents?.find((agent) => agent.id === engine);
  const health = useRemoteTargetHealth(target);
  const modelsHere = useEngineModels(hostId ? undefined : engine);
  const models = hostId ? there?.models : modelsHere;
  const choices = useChatChoices(conversationId);
  const modesHere = useEngineModes(engine);
  const modes = hostId ? (there?.modes ?? noModes) : modesHere;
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

  // The faster speeds are a setting of this computer's own agents.
  const speedItem = useEngineSpeedControl(hostId ? undefined : engine, currentModel, disabled);

  const items = useMemo<ActionBarItem[]>(() => {
    const out: ActionBarItem[] = [];
    const choosable = !hostId || Boolean(models?.length);
    const modelItem = !choosable
      ? null
      : modelEffortItem({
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
  }, [
    account,
    choices,
    conversationId,
    currentMode,
    disabled,
    engine,
    hostId,
    models,
    modes,
    speedItem,
  ]);

  const { label: hostName, online } = health;
  const folderHost = useMemo(
    () => (hostId ? { id: hostId, label: hostName, online } : undefined),
    [hostId, hostName, online],
  );
  const folderHere = Boolean(folder) && !hostId;
  const requirements = useMemo(
    () => ({
      provider: engine,
      workspaceId,
      needsBrowser,
      needsCommandLock,
      requiredSiteOrigins,
    }),
    [engine, needsBrowser, needsCommandLock, requiredSiteOrigins, workspaceId],
  );
  const deviceControl = useMemo<ReactNode>(
    () => (
      <WorkspaceDeviceMenu
        scope={scope}
        sessionId={conversationId}
        workspaceDefaultHostId={defaultDeviceId}
        folderHost={folderHost}
        folderHere={folderHere}
        localDevice={localDevice}
        requirements={requirements}
        iconOnly={false}
        disabled={disabled}
        onReadinessChange={setDeviceReadiness}
      />
    ),
    [
      conversationId,
      defaultDeviceId,
      disabled,
      folderHere,
      folderHost,
      localDevice,
      requirements,
      scope,
    ],
  );

  return { items, deviceControl, deviceReadiness };
}
