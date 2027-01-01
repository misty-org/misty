import { supportsAccountProfiles } from "@misty/agent-kit/engines/engineNames";
import type { TerminalAgentId } from "@features/agents";
import {
  useComposerChoices,
  useModelEfforts,
  type ComposerChoices,
} from "@features/agents/conversations/composer/controls/composerChoices";
import {
  accountProfilesAPI,
  notifyAccountProfilesChanged,
  type AccountProfileView,
} from "@api/native/accountProfiles";
import { formatResetClockTime, scheduleLimitWait } from "./limitWaitStore";
import { useRoutingRuntimeStore } from "./modelRoutingStore";

export interface RoutingEngineOption {
  value: TerminalAgentId;
  label: string;
}

export interface SwitchTargetInput {
  engine: string;
  model?: string;
  effort?: string;
  profileId?: string | null;
}

/** Applies a switched engine, model, effort, and per-chat account profile to local stores. */
export async function applyRoutingSelection(input: {
  account: string;
  conversationId: string;
  currentEngine?: TerminalAgentId;
  isLocalHost: boolean;
  target: SwitchTargetInput;
  onSelectEngine: (engine: TerminalAgentId) => void;
}): Promise<void> {
  const { account, conversationId, currentEngine, isLocalHost, target, onSelectEngine } = input;
  const nextEngine = target.engine as TerminalAgentId;
  if (nextEngine && nextEngine !== currentEngine) {
    onSelectEngine(nextEngine);
  }
  const choicesState = useComposerChoices.getState();
  const existing = choicesState.byConversation[conversationId];
  const nextProfileMap = { ...(existing?.profileByEngine ?? {}) };
  if (target.profileId !== undefined) {
    if (target.profileId) nextProfileMap[nextEngine] = target.profileId;
    else delete nextProfileMap[nextEngine];
  }

  const patch: Partial<ComposerChoices> = {};
  if (target.model !== undefined) patch.model = target.model;
  if (target.effort !== undefined) patch.effort = target.effort;
  if (target.profileId !== undefined) {
    patch.profileId = target.profileId ?? "";
    patch.profileByEngine = nextProfileMap;
  }

  if (Object.keys(patch).length > 0) {
    choicesState.choose(account, conversationId, patch);
  }
  if (target.model && target.effort) {
    useModelEfforts.getState().remember(nextEngine, target.model, target.effort);
  }
  if (
    isLocalHost &&
    target.profileId !== undefined &&
    account &&
    conversationId &&
    supportsAccountProfiles(nextEngine)
  ) {
    await accountProfilesAPI
      .setChatProfile(account, conversationId, nextEngine, target.profileId)
      .catch(() => undefined);
    notifyAccountProfilesChanged();
  }
}

/** Saves a wait for a chat's usage limit to reset, and returns the words that say so. */
export async function createPersistedThreadWait(input: {
  conversationId: string;
  engine: string;
  engineLabel: string;
  model: string;
  effort: string;
  profileId: string | null;
  hostId: string;
  isLocalHost: boolean;
  resetAtMs: number;
  prompt: string;
  reason: string;
  failedRunId?: string;
}): Promise<string> {
  let profileLabel = "Local sign-in";
  if (input.isLocalHost && input.profileId && supportsAccountProfiles(input.engine)) {
    const profiles = await accountProfilesAPI
      .list(input.engine)
      .catch(() => [] as AccountProfileView[]);
    profileLabel = profiles.find((item) => item.id === input.profileId)?.name ?? "Account";
  }
  useRoutingRuntimeStore.getState().setCountdown(input.conversationId, null);
  const { isLocalHost: _, ...held } = input;
  const wait = scheduleLimitWait({ ...held, profileLabel });
  return `Waiting until ${formatResetClockTime(wait.resetAtMs)} to continue this turn.`;
}
