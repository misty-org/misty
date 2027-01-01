import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { notify } from "@misty-ui/desktop";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import type { ProviderLimits } from "@misty/agent-kit/usage/providerUsage";
import type { TerminalAgentId } from "@features/agents";
import {
  profileIdForEngine,
  useChatChoices,
} from "@features/agents/conversations/composer/controls/composerChoices";
import {
  cancelLimitWait,
  consumeLimitWait,
  setWaitItOutHere as persistWaitItOutHere,
  useLimitWait,
  useWaitItOutHere,
  type PersistedLimitWait,
} from "./limitWaitStore";
import { formatTupleSummary } from "./modelRoutingEngine";
import {
  routingTupleKey,
  useModelRoutingConfig,
  useRoutingRuntimeStore,
  type ActiveRoutingCountdown,
  type RoutingExhaustedRecord,
  type SwitchBackRecord,
} from "./modelRoutingStore";
import {
  applyRoutingSelection,
  createPersistedThreadWait,
  type RoutingEngineOption,
  type SwitchTargetInput,
} from "./routingActions";
import { useRoutingUsageSnapshots } from "./routingUsage";
import {
  useAutoRoutingTrigger,
  useCountdownTicker,
  usePersistedWaitRunner,
  useSwitchBackWatcher,
} from "./useRoutingEffects";

export type { RoutingEngineOption, SwitchTargetInput };

export interface AgentRoutingContextValue {
  account: string;
  conversationId: string;
  engine?: TerminalAgentId;
  engineLabel: string;
  model: string;
  effort: string;
  profileId: string | null;
  hostId: string;
  hostOnline: boolean;
  working: boolean;
  engineOptions: readonly RoutingEngineOption[];
  usageSnapshots: readonly ProviderLimits[];
  latestFailedRunId?: string;
  countdown: ActiveRoutingCountdown | null;
  limitWait: PersistedLimitWait | undefined;
  switchBackOffer: SwitchBackRecord | null;
  switchBackLowWarning: string | null;
  exhausted: RoutingExhaustedRecord | null;
  waitItOutHere: boolean;
  setWaitItOutHere: (enabled: boolean) => void;
  openModelPicker?: () => void;
  switchAndRetry: (target: SwitchTargetInput, prompt: string) => Promise<void>;
  startWaitForReset: (input: {
    resetAtMs: number;
    prompt: string;
    reason: string;
    failedRunId?: string;
  }) => Promise<PersistedLimitWait>;
  cancelWait: () => void;
  tryWaitNow: () => Promise<void>;
  cancelCountdown: () => void;
  executeCountdownNow: () => Promise<void>;
  pauseCountdown: (paused: boolean) => void;
  acceptSwitchBack: () => Promise<void>;
  declineSwitchBack: () => void;
}

const AgentRoutingContext = createContext<AgentRoutingContextValue | null>(null);

export function useAgentRoutingContext(): AgentRoutingContextValue | null {
  return useContext(AgentRoutingContext);
}

export interface AgentRoutingProviderProps {
  account: string;
  conversationId: string;
  engine?: TerminalAgentId;
  engineLabel?: string;
  /** Remote host ID if this thread runs on another computer; omit or "local" for this computer. */
  hostId?: string;
  /** False when the thread's chosen computer is currently offline; never falls back locally. */
  hostOnline?: boolean;
  working: boolean;
  runs: readonly ConversationTurn[];
  engineOptions: readonly RoutingEngineOption[];
  /** Optional live local usage snapshots from the desktop shell; falls back to cached snapshots. */
  usageSnapshots?: readonly ProviderLimits[];
  onSelectEngine: (engine: TerminalAgentId) => void;
  onOpenModelPicker?: () => void;
  /** Dispatches a prompt in this thread (optionally overriding engine immediately after a switch). */
  onSendPrompt: (
    prompt: string,
    override?: { engine?: TerminalAgentId },
  ) => Promise<unknown> | void;
  children: ReactNode;
}

/**
 * Coordinates automatic model routing (CHAT-05), persisted up-to-7-day limit waits (CHAT-06),
 * and failed-turn recovery actions (CHAT-07) for a single thread.
 */
export function AgentRoutingProvider({
  account,
  conversationId,
  engine,
  engineLabel: engineLabelProp,
  hostId: hostIdProp,
  hostOnline = true,
  working,
  runs,
  engineOptions,
  usageSnapshots: usageSnapshotsProp,
  onSelectEngine,
  onOpenModelPicker,
  onSendPrompt,
  children,
}: AgentRoutingProviderProps) {
  const hostId = hostIdProp || "local";
  const isLocalHost = hostId === "local";
  const engineLabel = engineLabelProp || (engine ? engineName(engine) : "Agent");

  const { config } = useModelRoutingConfig();
  const choices = useChatChoices(conversationId);
  const profileId = profileIdForEngine(choices, engine) ?? null;
  const limitWait = useLimitWait(conversationId);
  const waitItOutHere = useWaitItOutHere(conversationId);

  const countdown = useRoutingRuntimeStore((state) => state.countdowns[conversationId] ?? null);
  const switchBackOffer = useRoutingRuntimeStore(
    (state) => state.switchBack[conversationId] ?? null,
  );
  const exhausted = useRoutingRuntimeStore((state) => state.exhausted[conversationId] ?? null);
  const usageSnapshots = useRoutingUsageSnapshots(isLocalHost, usageSnapshotsProp);
  const [switchBackLowWarning, setSwitchBackLowWarning] = useState<string | null>(null);

  const sendPromptRef = useRef(onSendPrompt);
  const selectEngineRef = useRef(onSelectEngine);
  const workingRef = useRef(working);
  const hostOnlineRef = useRef(hostOnline);
  sendPromptRef.current = onSendPrompt;
  selectEngineRef.current = onSelectEngine;
  workingRef.current = working;
  hostOnlineRef.current = hostOnline;

  const latestRun = runs.at(-1);
  const latestFailedRunId =
    latestRun && latestRun.status === "failed" ? latestRun.run.id : undefined;

  useEffect(() => {
    if (latestRun?.status === "completed") {
      useRoutingRuntimeStore.getState().clearTriedTuples(conversationId);
      useRoutingRuntimeStore.getState().setExhausted(conversationId, null);
    }
  }, [conversationId, latestRun?.run.id, latestRun?.status]);

  useEffect(() => {
    if (working && countdown && !countdown.executing) {
      useRoutingRuntimeStore.getState().setCountdown(conversationId, null);
    }
  }, [conversationId, countdown, working]);

  const applySelection = useCallback(
    (target: SwitchTargetInput) =>
      applyRoutingSelection({
        account,
        conversationId,
        currentEngine: engine,
        isLocalHost,
        target,
        onSelectEngine: (next) => selectEngineRef.current(next),
      }),
    [account, conversationId, engine, isLocalHost],
  );

  const dispatchPromptOnEngine = useCallback(
    async (prompt: string, targetEngine?: TerminalAgentId) => {
      await new Promise<void>((resolve) => {
        requestAnimationFrame(() => resolve());
      });
      await sendPromptRef.current(prompt, targetEngine ? { engine: targetEngine } : undefined);
    },
    [],
  );

  const switchAndRetry = useCallback(
    async (target: SwitchTargetInput, prompt: string) => {
      useRoutingRuntimeStore.getState().setCountdown(conversationId, null);
      useRoutingRuntimeStore.getState().setExhausted(conversationId, null);
      cancelLimitWait(conversationId);
      await applySelection(target);
      await dispatchPromptOnEngine(prompt, target.engine as TerminalAgentId);
    },
    [applySelection, conversationId, dispatchPromptOnEngine],
  );

  const startWaitForReset = useCallback(
    async (input: {
      resetAtMs: number;
      prompt: string;
      reason: string;
      failedRunId?: string;
    }): Promise<PersistedLimitWait> => {
      const { wait, noticeMessage } = await createPersistedThreadWait({
        account,
        conversationId,
        engine: engine ?? "claude",
        engineLabel,
        model: choices.model || "",
        effort: choices.effort || "",
        profileId,
        hostId,
        isLocalHost,
        ...input,
      });
      notify({ message: noticeMessage });
      return wait;
    },
    [
      account,
      choices.effort,
      choices.model,
      conversationId,
      engine,
      engineLabel,
      hostId,
      isLocalHost,
      profileId,
    ],
  );

  const cancelWait = useCallback(() => {
    if (cancelLimitWait(conversationId)) {
      notify({ message: "Canceled waiting for the usage limit reset." });
    }
  }, [conversationId]);

  const dispatchHeldWait = useCallback(
    async (wait: PersistedLimitWait, manual: boolean) => {
      if (workingRef.current || wait.hostId !== hostId) return;
      if (wait.hostId !== "local" && !hostOnlineRef.current) {
        if (manual) {
          notify({
            tone: "error",
            message: "The chosen computer is offline. Waiting until it comes back.",
          });
        }
        return;
      }
      const claimed = consumeLimitWait(conversationId, wait.id);
      if (!claimed) return;
      await applySelection({
        engine: claimed.engine,
        model: claimed.model,
        effort: claimed.effort,
        profileId: claimed.profileId,
      });
      if (!manual) notify({ message: "Usage limit reset. Continuing your turn." });
      await dispatchPromptOnEngine(claimed.prompt, claimed.engine as TerminalAgentId);
    },
    [applySelection, conversationId, dispatchPromptOnEngine, hostId],
  );

  const tryWaitNow = useCallback(async () => {
    if (limitWait) await dispatchHeldWait(limitWait, true);
  }, [dispatchHeldWait, limitWait]);

  const cancelCountdown = useCallback(() => {
    useRoutingRuntimeStore.getState().setCountdown(conversationId, null);
  }, [conversationId]);

  const pauseCountdown = useCallback(
    (paused: boolean) => {
      useRoutingRuntimeStore.getState().pauseCountdown(conversationId, paused);
    },
    [conversationId],
  );

  const executeCountdownNow = useCallback(async () => {
    const active = useRoutingRuntimeStore.getState().countdowns[conversationId];
    if (!active || active.executing) return;
    useRoutingRuntimeStore.getState().setCountdownExecuting(conversationId, true);
    const { action, from, prompt, originalResetAtMs, runId, reason } = active;
    try {
      if (action.kind === "wait") {
        await startWaitForReset({
          resetAtMs: action.resetAtMs,
          prompt,
          reason,
          failedRunId: runId,
        });
        return;
      }
      const target = action.target;
      useRoutingRuntimeStore.getState().recordTriedTuple(conversationId, routingTupleKey(from));
      useRoutingRuntimeStore.getState().recordTriedTuple(conversationId, routingTupleKey(target));
      if (config.switchBack !== "stay") {
        useRoutingRuntimeStore.getState().setSwitchBack(conversationId, {
          conversationId,
          original: from,
          current: target,
          switchedAtMs: Date.now(),
          originalResetAtMs,
          readyToReturn: false,
          dismissed: false,
        });
      }
      await switchAndRetry(target, prompt);
      notify({ message: `Switched to ${formatTupleSummary(target)} and retried.` });
    } catch (error) {
      useRoutingRuntimeStore.getState().setCountdown(conversationId, null);
      const detail =
        typeof error === "string" ? error : error instanceof Error ? error.message : "";
      notify({ tone: "error", message: detail || "Could not complete automatic switch." });
    }
  }, [config.switchBack, conversationId, startWaitForReset, switchAndRetry]);

  const acceptSwitchBack = useCallback(async () => {
    const offer = useRoutingRuntimeStore.getState().switchBack[conversationId];
    if (!offer) return;
    useRoutingRuntimeStore.getState().setSwitchBack(conversationId, null);
    await applySelection(offer.original);
    notify({ message: `Switched back to ${formatTupleSummary(offer.original)}.` });
  }, [applySelection, conversationId]);

  const declineSwitchBack = useCallback(() => {
    useRoutingRuntimeStore.getState().dismissSwitchBack(conversationId);
  }, [conversationId]);

  const handleSetWaitItOutHere = useCallback(
    (enabled: boolean) => {
      persistWaitItOutHere(conversationId, enabled);
      if (enabled) {
        notify({ message: "This chat will wait for resets instead of switching models." });
      }
    },
    [conversationId],
  );

  useAutoRoutingTrigger({
    conversationId,
    working,
    latestRun,
    engine,
    engineLabel,
    model: choices.model || "",
    effort: choices.effort || "",
    profileId,
    isLocalHost,
    engineOptions,
    config,
    waitItOutHere,
    limitWait,
    usageSnapshots,
  });
  useCountdownTicker(countdown, executeCountdownNow);
  usePersistedWaitRunner({ limitWait, working, hostId, hostOnline, dispatchHeldWait });
  useSwitchBackWatcher({
    conversationId,
    switchBackOffer,
    switchBackPolicy: config.switchBack,
    isLocalHost,
    usageSnapshots,
    workingRef,
    acceptSwitchBack,
    onLowWarning: setSwitchBackLowWarning,
  });

  const value = useMemo<AgentRoutingContextValue>(
    () => ({
      account,
      conversationId,
      engine,
      engineLabel,
      model: choices.model || "",
      effort: choices.effort || "",
      profileId,
      hostId,
      hostOnline,
      working,
      engineOptions,
      usageSnapshots,
      latestFailedRunId,
      countdown,
      limitWait,
      switchBackOffer,
      switchBackLowWarning,
      exhausted,
      waitItOutHere,
      setWaitItOutHere: handleSetWaitItOutHere,
      openModelPicker: onOpenModelPicker,
      switchAndRetry,
      startWaitForReset,
      cancelWait,
      tryWaitNow,
      cancelCountdown,
      executeCountdownNow,
      pauseCountdown,
      acceptSwitchBack,
      declineSwitchBack,
    }),
    [
      acceptSwitchBack,
      account,
      cancelCountdown,
      cancelWait,
      choices.effort,
      choices.model,
      conversationId,
      countdown,
      declineSwitchBack,
      engine,
      engineLabel,
      engineOptions,
      executeCountdownNow,
      exhausted,
      handleSetWaitItOutHere,
      hostId,
      hostOnline,
      latestFailedRunId,
      limitWait,
      onOpenModelPicker,
      pauseCountdown,
      profileId,
      startWaitForReset,
      switchAndRetry,
      switchBackLowWarning,
      switchBackOffer,
      tryWaitNow,
      usageSnapshots,
      waitItOutHere,
      working,
    ],
  );

  return <AgentRoutingContext.Provider value={value}>{children}</AgentRoutingContext.Provider>;
}
