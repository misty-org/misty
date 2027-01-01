import { useEffect, type RefObject } from "react";
import { listen } from "@tauri-apps/api/event";
import { notify } from "@misty-ui/desktop";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import type { Failure, Item } from "@misty/agent-kit/turns/turnItemTypes";
import { limitProviderForEngine, type ProviderLimits } from "@misty/agent-kit/usage/providerUsage";
import type { TerminalAgentId } from "@features/agents";
import { engineModels } from "@features/agents/engines/enginesApi";
import { turnLimits } from "@features/agents/runs/local-run/turnLimits";
import { useTurnItemsStore } from "@features/agents/turns/turnItemsStore";
import { accountProfilesAPI, type AccountProfileView } from "@api/native/accountProfiles";
import { hasTauriInternals } from "@shared/platform/tauri";
import { consumeLimitWait, type PersistedLimitWait } from "./limitWaitStore";
import {
  classifyTurnFailure,
  evaluateSwitchBack,
  formatTupleSummary,
  planRoutingAction,
} from "./modelRoutingEngine";
import {
  routingTupleKey,
  useRoutingRuntimeStore,
  type ActiveRoutingCountdown,
  type ModelRoutingConfig,
  type RoutingAttemptRecord,
  type RoutingTuple,
  type SwitchBackRecord,
} from "./modelRoutingStore";

const NATIVE_RESUME_GRACE_MS = 4_000;
const nativeResumedRunIds = new Set<string>();

function noteNativeLimitResume(runId: string | undefined) {
  if (!runId) return;
  nativeResumedRunIds.add(runId);
  if (nativeResumedRunIds.size > 200) {
    const oldest = nativeResumedRunIds.values().next().value;
    if (oldest) nativeResumedRunIds.delete(oldest);
  }
}

function failureFromTurnItems(runId: string): Failure | null {
  const stored = useTurnItemsStore.getState().byRun[runId];
  if (!stored) return null;
  for (let idx = stored.order.length - 1; idx >= 0; idx -= 1) {
    const item: Item | undefined = stored.items[stored.order[idx] ?? ""];
    if (item?.type === "error") return item.failure;
  }
  return null;
}

function failureTextFromTurn(turn: ConversationTurn): string {
  for (let idx = turn.events.length - 1; idx >= 0; idx -= 1) {
    const event = turn.events[idx];
    if (event?.kind === "failed" && typeof event.payload.error === "string") {
      return event.payload.error;
    }
  }
  return "";
}

function makeCountdownId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `route-${crypto.randomUUID().slice(0, 8)}`;
  }
  return `route-${Date.now().toString(36)}`;
}

/** Observes newly failed turns in a thread and arms the 15-second cancel countdown (CHAT-05). */
export function useAutoRoutingTrigger(input: {
  conversationId: string;
  working: boolean;
  latestRun: ConversationTurn | undefined;
  engine: TerminalAgentId | undefined;
  engineLabel: string;
  model: string;
  effort: string;
  profileId: string | null;
  isLocalHost: boolean;
  engineOptions: readonly { value: TerminalAgentId; label: string }[];
  config: ModelRoutingConfig;
  waitItOutHere: boolean;
  limitWait: PersistedLimitWait | undefined;
  usageSnapshots: readonly ProviderLimits[];
}) {
  const {
    conversationId,
    working,
    latestRun,
    engine,
    engineLabel,
    model,
    effort,
    profileId,
    isLocalHost,
    engineOptions,
    config,
    waitItOutHere,
    limitWait,
    usageSnapshots,
  } = input;

  useEffect(() => {
    if (working || !latestRun || latestRun.status !== "failed") return;
    if (latestRun.run.by_itself) return;
    const prompt = latestRun.run.prompt?.trim();
    if (!prompt || !engine) return;

    const runtime = useRoutingRuntimeStore.getState();
    if (runtime.handledRuns[conversationId] === latestRun.run.id) return;
    if (limitWait && limitWait.failedRunId === latestRun.run.id) return;
    const limits = turnLimits(engine);
    const resumeAfterLimit = limits.resumeAfterLimit;
    if (!config.enabled && !waitItOutHere && !resumeAfterLimit) return;

    runtime.markRunHandled(conversationId, latestRun.run.id);

    let cancelled = false;
    void (async () => {
      const turnError = failureFromTurnItems(latestRun.run.id);
      const failureText = failureTextFromTurn(latestRun);
      const providerId = limitProviderForEngine(engine);
      const usageSnapshot =
        isLocalHost && providerId ? usageSnapshots.find((row) => row.id === providerId) : undefined;
      const classified = classifyTurnFailure({
        failureText,
        turnError,
        usageSnapshot,
      });

      if (classified.kind === "other" || classified.kind === "context_limit") return;
      // When Model Routing is off and only agent.resume_after_limit is enabled, only act on usage limits.
      if (!config.enabled && !waitItOutHere && classified.kind !== "rate_limit") return;
      // Don't re-arm a wait for a run that native resume_after_limit already resumed.
      if (nativeResumedRunIds.has(latestRun.run.id)) return;

      const installedEngines = isLocalHost
        ? engineOptions.map((opt) => ({ id: opt.value, label: opt.label }))
        : [{ id: engine, label: engineLabel }];

      const [modelsEntries, allProfiles] = isLocalHost
        ? await Promise.all([
            Promise.all(
              installedEngines.map(async (item) => {
                const list = await engineModels(item.id).catch(() => [] as EngineModel[]);
                return [item.id, list] as const;
              }),
            ),
            accountProfilesAPI.list().catch(() => [] as AccountProfileView[]),
          ])
        : ([[[engine, [] as EngineModel[]]] as const, [] as AccountProfileView[]] as const);

      if (cancelled) return;

      const modelsByEngine: Record<string, EngineModel[]> = Object.fromEntries(modelsEntries);
      const profilesByEngine: Record<string, AccountProfileView[]> = {};
      for (const profile of allProfiles) {
        (profilesByEngine[profile.engine] ??= []).push(profile);
      }

      const activeProfiles = profilesByEngine[engine] ?? [];
      const currentProfileLabel = profileId
        ? (activeProfiles.find((item) => item.id === profileId)?.name ?? "Account")
        : "Local sign-in";
      const activeModels = modelsByEngine[engine] ?? [];
      const currentModelObj = activeModels.find((m) => m.id === model || (!model && m.default));
      const currentTuple: RoutingTuple = {
        engine,
        engineLabel,
        model: model || currentModelObj?.id || "default",
        modelLabel: currentModelObj?.runs || currentModelObj?.label || model || engineLabel,
        effort,
        profileId,
        profileLabel: currentProfileLabel,
      };

      const triedSet = new Set(useRoutingRuntimeStore.getState().triedTuples[conversationId] ?? []);
      triedSet.add(routingTupleKey(currentTuple));

      const effectiveConfig: ModelRoutingConfig =
        resumeAfterLimit && limits.maxResumeWaitMs
          ? { ...config, maxWaitMs: Math.max(config.maxWaitMs, limits.maxResumeWaitMs) }
          : config;

      const plan = planRoutingAction({
        config: effectiveConfig,
        // On a remote host, never silently hop to local accounts/models; only wait on that host.
        // When only agent.resume_after_limit is enabled (routing off), wait on the current model instead of hopping.
        waitItOutHere: waitItOutHere || !isLocalHost || (!config.enabled && resumeAfterLimit),
        problem: classified.kind,
        resetAtMs: classified.resetAtMs,
        current: currentTuple,
        installedEngines,
        modelsByEngine,
        profilesByEngine,
        usageSnapshots: isLocalHost ? usageSnapshots : [],
        alreadyTriedKeys: triedSet,
      });

      if (cancelled || !plan.chosen) return;

      const attempts: RoutingAttemptRecord[] = plan.trace.map((step) => ({
        step: step.stepId,
        summary: step.candidateLabel,
        outcome: step.status === "chosen" ? "tried" : "skipped",
        detail: step.why,
      }));

      if (plan.chosen.kind === "notify") {
        if (triedSet.size > 1 || classified.isRateLimit) {
          useRoutingRuntimeStore.getState().setExhausted(conversationId, {
            runId: latestRun.run.id,
            problemLabel: classified.label,
            reason: classified.summary,
            attempts,
            atMs: Date.now(),
          });
          notify({
            tone: "error",
            message: `${classified.label} on ${formatTupleSummary(currentTuple)}. ${plan.chosen.reason}`,
          });
        }
        return;
      }

      const now = Date.now();
      const durationMs = Math.max(5, config.countdownSeconds) * 1000;
      useRoutingRuntimeStore.getState().setCountdown(conversationId, {
        id: makeCountdownId(),
        conversationId,
        runId: latestRun.run.id,
        prompt,
        problem: classified.kind,
        problemLabel: classified.label,
        reason: classified.summary,
        from: currentTuple,
        action: plan.chosen,
        originalResetAtMs: classified.resetAtMs,
        startedAtMs: now,
        durationMs,
        deadlineMs: now + durationMs,
        pausedRemainingMs: null,
        executing: false,
        attempts,
      });
    })();

    return () => {
      cancelled = true;
    };
  }, [
    config,
    conversationId,
    effort,
    engine,
    engineLabel,
    engineOptions,
    isLocalHost,
    latestRun,
    limitWait,
    model,
    profileId,
    usageSnapshots,
    waitItOutHere,
    working,
  ]);
}

/** Fires the countdown's action once its 15-second window expires (unless paused or canceled). */
export function useCountdownTicker(
  countdown: ActiveRoutingCountdown | null,
  executeNow: () => Promise<void>,
) {
  useEffect(() => {
    if (!countdown || countdown.executing || countdown.pausedRemainingMs !== null) return;
    const remaining = countdown.deadlineMs - Date.now();
    if (remaining <= 0) {
      void executeNow();
      return;
    }
    const timer = window.setTimeout(() => {
      void executeNow();
    }, remaining);
    return () => window.clearTimeout(timer);
  }, [countdown, executeNow]);
}

/** Resumes persisted limit waits when `Date.now() >= resetAtMs`, surviving restarts and sleep. */
export function usePersistedWaitRunner(input: {
  limitWait: PersistedLimitWait | undefined;
  working: boolean;
  hostId: string;
  hostOnline: boolean;
  dispatchHeldWait: (wait: PersistedLimitWait, manual: boolean) => Promise<void>;
}) {
  const { limitWait, working, hostId, hostOnline, dispatchHeldWait } = input;
  useEffect(() => {
    if (!limitWait || working) return;
    if (limitWait.hostId !== hostId) return;
    if (limitWait.hostId !== "local" && !hostOnline) return;

    let active = true;
    const failedRunId = limitWait.failedRunId;
    const nativeWakerMayResume =
      limitWait.hostId === "local" &&
      Boolean(failedRunId) &&
      !failedRunId!.endsWith("-resumed") &&
      turnLimits(limitWait.engine).resumeAfterLimit;

    // If native core_runner already fired resume_after_limit for this failed run, clear the
    // persisted wait immediately so we never dispatch a duplicate turn.
    if (failedRunId && nativeResumedRunIds.has(failedRunId)) {
      consumeLimitWait(limitWait.conversationId, limitWait.id);
      return;
    }

    let unlisten: (() => void) | undefined;
    if (hasTauriInternals()) {
      void listen<{ runId?: string }>("engine-limit-resuming", (event) => {
        const sourceRunId = event.payload?.runId;
        noteNativeLimitResume(sourceRunId);
        if (active && failedRunId && sourceRunId === failedRunId) {
          consumeLimitWait(limitWait.conversationId, limitWait.id);
        }
      })
        .then((fn) => {
          if (active) unlisten = fn;
          else fn();
        })
        .catch(() => undefined);
    }

    // When native agent.resume_after_limit is also active on the same local run, give the native
    // waker a brief grace window to emit `engine-limit-resuming` first; if the app restarted or
    // the native waker did not fire, the persisted runner resumes right after the grace window.
    const effectiveResumeAtMs = nativeWakerMayResume
      ? limitWait.resetAtMs + NATIVE_RESUME_GRACE_MS
      : limitWait.resetAtMs;

    const check = () => {
      if (!active) return;
      if (failedRunId && nativeResumedRunIds.has(failedRunId)) {
        consumeLimitWait(limitWait.conversationId, limitWait.id);
        return;
      }
      if (Date.now() >= effectiveResumeAtMs) {
        void dispatchHeldWait(limitWait, false);
      }
    };
    check();

    const remaining = effectiveResumeAtMs - Date.now();
    const intervalMs = remaining <= 2 * 60_000 ? 1_000 : 15_000;
    const intervalId = window.setInterval(check, intervalMs);
    const onWake = () => {
      if (document.visibilityState === "visible") check();
    };
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", onWake);
    return () => {
      active = false;
      unlisten?.();
      window.clearInterval(intervalId);
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", onWake);
    };
  }, [dispatchHeldWait, hostId, hostOnline, limitWait, working]);
}

/** Watches for original limit reset after an automatic switch and offers or executes switch-back. */
export function useSwitchBackWatcher(input: {
  conversationId: string;
  switchBackOffer: SwitchBackRecord | null;
  switchBackPolicy: ModelRoutingConfig["switchBack"];
  isLocalHost: boolean;
  usageSnapshots: readonly ProviderLimits[];
  workingRef: RefObject<boolean>;
  acceptSwitchBack: () => Promise<void>;
  onLowWarning: (warning: string | null) => void;
}) {
  const {
    conversationId,
    switchBackOffer,
    switchBackPolicy,
    isLocalHost,
    usageSnapshots,
    workingRef,
    acceptSwitchBack,
    onLowWarning,
  } = input;

  useEffect(() => {
    if (!switchBackOffer || switchBackOffer.dismissed || !isLocalHost) {
      onLowWarning(null);
      return;
    }

    const evaluate = () => {
      const check = evaluateSwitchBack({
        record: switchBackOffer,
        usageSnapshots,
      });
      onLowWarning(check.currentLowWarning);
      if (!check.originalReset || workingRef.current) return;
      if (switchBackPolicy === "auto") {
        void acceptSwitchBack();
      } else if (switchBackPolicy === "ask" && !switchBackOffer.readyToReturn) {
        useRoutingRuntimeStore.getState().markSwitchBackReady(conversationId);
      }
    };

    evaluate();
    const timer = window.setInterval(evaluate, 15_000);
    return () => window.clearInterval(timer);
  }, [
    acceptSwitchBack,
    conversationId,
    isLocalHost,
    onLowWarning,
    switchBackOffer,
    switchBackPolicy,
    usageSnapshots,
    workingRef,
  ]);
}
