import { useEffect, useMemo, useState } from "react";
import type { ActionBarItem, PathLineSegment, devicePlatform } from "@misty-ui/desktop";
import {
  mistyModes,
  resolveEngineMode,
  type EngineModeOption,
} from "@misty/agent-kit/engines/engineModes";
import {
  engineModeItem,
  modelEffortItem,
  profilePickerItem,
  useChatAccountProfile,
  useEngineAccountProfiles,
  useEngineModels,
  useEngineSpeed,
  useChatChoices,
  useComposerChoices,
  useEngineModes,
  usePermissionMode,
  useCollaborationStore,
} from "@features/agents/composerControls";
import { isBuddyWorkspace } from "@features/agents/page-agents/pageWorkspace";
import { mistyEngine, modelNamed, usablePick } from "@misty/agent-kit/engines/engineModels";
import { resolveProjectTarget, useRemoteTargetHealth } from "@features/agents/remote-projects";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { useAgentsOn } from "./elsewhere/agentsElsewhere";
import {
  WorkspaceDeviceMenu,
  type DeviceReadiness,
} from "@features/build/WorkspaceDeviceMenu";

export interface WorkLocalDevice {
  platform: ReturnType<typeof devicePlatform>;
  label: string;
}

const noModes: EngineModeOption[] = [];

/**
 * What every chat with an agent has around its message box, read from the agent itself: the mode as
 * an icon at the bar's start, the model with its effort and speed at its end, and the computer it
 * runs on as the first part of the line under the box.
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
  /** Render the single-engine Model picker in this hook. Set false when a caller provides a multi-provider picker. */
  includeModel?: boolean;
  /** Show the permission mode label alongside its icon (and fall back to standard modes while loading). */
  showModeLabel?: boolean;
}): {
  items: ActionBarItem[];
  device: PathLineSegment;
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
    includeModel = true,
    showModeLabel = false,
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
  const modes = hostId
    ? (there?.modes ?? noModes)
    : modesHere.length >= 2
      ? modesHere
      : showModeLabel
        ? mistyModes
        : modesHere;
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

  const speed = useEngineSpeed(hostId || !includeModel ? undefined : engine, currentModel);
  const accountProfiles = useEngineAccountProfiles(hostId ? undefined : engine);
  const { profileId, selectProfile } = useChatAccountProfile(
    account,
    conversationId,
    hostId ? undefined : engine,
  );

  const items = useMemo<ActionBarItem[]>(() => {
    const out: ActionBarItem[] = [];
    const modeItem = engineModeItem({
      conversationId,
      modes,
      current: currentMode,
      disabled,
      showLabel: showModeLabel,
    });
    // Buddy always has Full access, so there is nothing to choose.
    if (modeItem && !isBuddyWorkspace(workspaceId)) out.push(modeItem);

    const profileItem = profilePickerItem({
      engine: hostId ? undefined : engine,
      profiles: accountProfiles,
      selectedProfileId: profileId,
      onSelect: selectProfile,
      disabled,
    });
    if (profileItem) out.push(profileItem);

    const choosable = includeModel && (!hostId || Boolean(models?.length));
    const modelItem = !choosable
      ? null
      : modelEffortItem({
          accountId: account,
          conversationId,
          engine,
          speed,
          models,
          choices,
          disabled,
        });
    if (modelItem) out.push(modelItem);

    return out;
  }, [
    account,
    accountProfiles,
    choices,
    conversationId,
    currentMode,
    disabled,
    engine,
    hostId,
    includeModel,
    models,
    modes,
    profileId,
    selectProfile,
    showModeLabel,
    speed,
    workspaceId,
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
  const control = useMemo(
    () => (
      <WorkspaceDeviceMenu
        scope={scope}
        sessionId={conversationId}
        workspaceDefaultHostId={defaultDeviceId}
        folderHost={folderHost}
        folderHere={folderHere}
        localDevice={localDevice}
        requirements={requirements}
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

  const device = { id: "device", label: deviceReadiness.label, control };
  return { items, device, deviceReadiness };
}
