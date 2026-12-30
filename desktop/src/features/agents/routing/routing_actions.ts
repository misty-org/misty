import { supportsAccountProfiles } from "@misty/work/engines/engine_names";
import type { TerminalAgentId } from "@/features/agents";
import {
  useComposerChoices,
  useModelEfforts,
  type ComposerChoices,
} from "@/features/agents/conversations/composer/controls/composer_choices";
import {
  accountProfilesAPI,
  notifyAccountProfilesChanged,
  type AccountProfileView,
} from "@/native/account_profiles";
import {
  formatResetClockTime,
  scheduleLimitWait,
  type PersistedLimitWait,
} from "./limit_wait_store";
import { useRoutingRuntimeStore } from "./model_routing_store";

export interface RoutingEngineOption {
  value: TerminalAgentId;
  label: string;
}

export interface SwitchTargetInput {
  engine: string;
  model?: string;
  effort?: string;
  profileId?: string | null;
  profileLabel?: string;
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

/** Resolves profile display label and persists a CHAT-06 wait-for-reset entry for a thread. */
export async function createPersistedThreadWait(input: {
  account: string;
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
}): Promise<{ wait: PersistedLimitWait; noticeMessage: string }> {
  let profileLabel = "Local sign-in";
  if (input.isLocalHost && input.profileId && supportsAccountProfiles(input.engine)) {
    const profiles = await accountProfilesAPI
      .list(input.engine)
      .catch(() => [] as AccountProfileView[]);
    profileLabel = profiles.find((item) => item.id === input.profileId)?.name ?? "Account";
  }
  useRoutingRuntimeStore.getState().setCountdown(input.conversationId, null);
  const wait = scheduleLimitWait({
    conversationId: input.conversationId,
    account: input.account,
    prompt: input.prompt,
    engine: input.engine,
    engineLabel: input.engineLabel,
    model: input.model,
    effort: input.effort,
    profileId: input.profileId,
    profileLabel,
    hostId: input.hostId,
    failedRunId: input.failedRunId,
    reason: input.reason,
    resetAtMs: input.resetAtMs,
  });
  return {
    wait,
    noticeMessage: `Waiting until ${formatResetClockTime(wait.resetAtMs)} to continue this turn.`,
  };
}
