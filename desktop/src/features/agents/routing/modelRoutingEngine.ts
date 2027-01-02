import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import { engineName, supportsAccountProfiles } from "@misty/agent-kit/engines/engineNames";
import type { Failure } from "@misty/agent-kit/turns/turnItemTypes";
import {
  evaluateLowUsage,
  limitProviderForEngine,
  type ProviderLimits,
} from "@misty/agent-kit/usage/providerUsage";
import type { AccountProfileView } from "@api/native/accountProfiles";
import {
  formatResetClockTime,
  formatWaitCapLabel,
  parseResetAtFromFailure,
} from "./limitWaitStore";
import {
  ROUTING_STEP_META,
  routingTupleKey,
  type ModelRoutingConfig,
  type PlannedRoutingAction,
  type RoutingProblemKind,
  type RoutingStepId,
  type RoutingTier,
  type RoutingTierEntry,
  type RoutingTuple,
  type SwitchBackRecord,
} from "./modelRoutingStore";

const PROBLEM_LABELS: Record<RoutingProblemKind, string> = {
  rate_limit: "Rate limit reached",
  signed_out: "Signed out",
  billing: "Billing issue",
  temporarily_unavailable: "Temporarily unavailable",
  model_unavailable: "Model unavailable",
  connection_failed: "Connection failed",
  context_limit: "Context limit reached",
  other: "Turn failed",
};

/** The problems a person can pick in "Test a model". */
export const ROUTING_PROBLEM_OPTIONS = (Object.keys(PROBLEM_LABELS) as RoutingProblemKind[])
  .filter((kind) => kind !== "other")
  .map((value) => ({ value, label: PROBLEM_LABELS[value] }));

export const routingProblemLabel = (kind: RoutingProblemKind): string => PROBLEM_LABELS[kind];

const ACCOUNT_HOP_FIXES: ReadonlySet<RoutingProblemKind> = new Set([
  "rate_limit",
  "signed_out",
  "billing",
]);
const MODEL_HOP_FIXES: ReadonlySet<RoutingProblemKind> = new Set([
  ...ACCOUNT_HOP_FIXES,
  "temporarily_unavailable",
  "model_unavailable",
]);

export interface ClassifiedFailure {
  kind: RoutingProblemKind;
  label: string;
  isRateLimit: boolean;
  resetAtMs: number | null;
  summary: string;
}

const CONTEXT_LIMIT_RE =
  /context\s*(?:window|length|limit)|too many tokens|maximum context|prompt is too long|token limit exceeded/i;
const RATE_LIMIT_RE =
  /rate\s*limit|usage\s*limit|quota\s*(?:exceeded|reached|limit)|too many requests|\b429\b|hit your limit|out of usage|limit\s+resets?|weekly\s+limit|session\s+limit|5-?hour\s+limit|usage\s+cap/i;
const SIGNED_OUT_RE =
  /not signed in|signed out|sign in(?:\s+again)?|unauthenticated|authentication\s*(?:failed|required|expired)|invalid\s*(?:api\s*key|token|credentials)|unauthorized|\b401\b|login\s*required|session\s*expired/i;
const BILLING_RE =
  /billing|payment\s*required|insufficient\s*(?:credits|funds|balance)|credit\s*(?:limit|balance|exhausted)|out of credits|\b402\b|subscription\s*(?:expired|inactive)/i;
const MODEL_UNAVAILABLE_RE =
  /model\s*(?:not\s*found|unavailable|deprecated|does not exist|unsupported|not\s*available)|unknown\s+model|invalid\s+model/i;
const TEMP_UNAVAILABLE_RE =
  /temporarily\s*unavailable|service\s*unavailable|overloaded|high\s*demand|\b502\b|\b503\b|\b529\b|internal\s+server\s+error|\b500\b/i;
const CONNECTION_RE =
  /network\s*error|connection\s*(?:failed|refused|reset|closed|timed?\s*out)|econnrefused|enotfound|etimedout|offline|fetch\s*failed|could not reach/i;

function activeLimitResetAt(snapshot: ProviderLimits | undefined, now: number): number | null {
  if (!snapshot || snapshot.status !== "ok") return null;
  const blocked = snapshot.windows
    .filter(
      (window) =>
        (window.status === "rejected" || window.usedPercent >= 100) &&
        window.resetsAt != null &&
        window.resetsAt > now,
    )
    .sort(
      (a, b) => (a.resetsAt ?? Number.MAX_SAFE_INTEGER) - (b.resetsAt ?? Number.MAX_SAFE_INTEGER),
    );
  return blocked[0]?.resetsAt ?? null;
}

function isProviderAtLimit(
  engine: string,
  snapshots: readonly ProviderLimits[],
  now: number,
): boolean {
  const providerId = limitProviderForEngine(engine);
  const snapshot = providerId ? snapshots.find((row) => row.id === providerId) : undefined;
  if (snapshot?.status !== "ok") return false;
  return snapshot.windows.some(
    (window) =>
      (window.status === "rejected" || window.usedPercent >= 100) &&
      (window.resetsAt == null || window.resetsAt > now),
  );
}

export function classifyTurnFailure(input: {
  failureText?: string;
  turnError?: Failure | null;
  usageSnapshot?: ProviderLimits;
}): ClassifiedFailure {
  const now = Date.now();
  const rawMessage = (input.turnError?.message || input.failureText || "").trim();
  const snapshotReset = activeLimitResetAt(input.usageSnapshot, now);

  let kind: RoutingProblemKind = "other";
  if (input.turnError?.class === "usage_limit") {
    kind = "rate_limit";
  } else if (input.turnError?.class === "sign_in_needed") {
    kind = "signed_out";
  } else if (input.turnError?.class === "transport_error") {
    kind = "connection_failed";
  } else if (CONTEXT_LIMIT_RE.test(rawMessage)) {
    kind = "context_limit";
  } else if (RATE_LIMIT_RE.test(rawMessage)) {
    kind = "rate_limit";
  } else if (SIGNED_OUT_RE.test(rawMessage)) {
    kind = "signed_out";
  } else if (BILLING_RE.test(rawMessage)) {
    kind = "billing";
  } else if (MODEL_UNAVAILABLE_RE.test(rawMessage)) {
    kind = "model_unavailable";
  } else if (TEMP_UNAVAILABLE_RE.test(rawMessage)) {
    kind = "temporarily_unavailable";
  } else if (CONNECTION_RE.test(rawMessage)) {
    kind = "connection_failed";
  } else if (snapshotReset !== null) {
    kind = "rate_limit";
  }

  const parsedTextReset = parseResetAtFromFailure(rawMessage, now);
  const structuredReset =
    typeof input.turnError?.resetAtMs === "number" && input.turnError.resetAtMs > now
      ? input.turnError.resetAtMs
      : null;
  const resetAtMs =
    kind === "rate_limit" ? (structuredReset ?? snapshotReset ?? parsedTextReset) : null;

  return {
    kind,
    label: routingProblemLabel(kind),
    isRateLimit: kind === "rate_limit",
    resetAtMs,
    summary: rawMessage || routingProblemLabel(kind),
  };
}

function matchesModelPattern(pattern: string, modelId: string): boolean {
  const cleanPattern = pattern.trim().toLowerCase();
  const cleanModel = modelId.trim().toLowerCase();
  if (!cleanPattern || cleanPattern === "*") return true;
  if (!cleanModel || cleanModel === "default") return cleanPattern === "default";
  if (!cleanPattern.includes("*")) return cleanPattern === cleanModel;
  const escaped = cleanPattern.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*");
  return new RegExp(`^${escaped}$`, "i").test(cleanModel);
}

export function matchingModelsForEntry(
  entry: Pick<RoutingTierEntry, "engine" | "model" | "kind">,
  modelsByEngine: Record<string, EngineModel[]>,
): EngineModel[] {
  const list = modelsByEngine[entry.engine] ?? [];
  if (entry.kind === "model") {
    const exact = list.find((model) => model.id.toLowerCase() === entry.model.toLowerCase());
    return exact ? [exact] : [];
  }
  return list.filter(
    (model) =>
      matchesModelPattern(entry.model, model.id) || matchesModelPattern(entry.model, model.label),
  );
}

function resolveConcreteModelForEntry(
  entry: RoutingTierEntry,
  modelsByEngine: Record<string, EngineModel[]>,
): { modelId: string; modelLabel: string } | null {
  const list = modelsByEngine[entry.engine] ?? [];
  if (entry.kind === "model") {
    const exact = list.find((model) => model.id.toLowerCase() === entry.model.toLowerCase());
    if (exact) return { modelId: exact.id, modelLabel: exact.runs || exact.label || exact.id };
    if (list.length === 0 || entry.engine === "claude" || entry.engine === "gemini") {
      return { modelId: entry.model, modelLabel: entry.label || entry.model };
    }
    return null;
  }

  const matched = matchingModelsForEntry(entry, modelsByEngine);
  if (matched.length > 0) {
    const preferred =
      matched.find((model) => model.default) ??
      matched.find((model) => model.section !== "more") ??
      matched[0]!;
    return {
      modelId: preferred.id,
      modelLabel: preferred.runs || preferred.label || preferred.id,
    };
  }
  if (entry.model === "*" && (entry.engine === "gemini" || list.length === 0)) {
    return { modelId: "", modelLabel: entry.label || `${engineName(entry.engine)} default` };
  }
  return null;
}

function findTierForModel(
  config: ModelRoutingConfig,
  engine: string,
  modelId: string,
): RoutingTier | undefined {
  const cleanEngine = engine.trim().toLowerCase();
  const cleanModel = modelId.trim();
  return (
    config.tiers.find((tier) =>
      tier.entries.some(
        (entry) =>
          entry.engine === cleanEngine &&
          (entry.kind === "model"
            ? entry.model.toLowerCase() === cleanModel.toLowerCase()
            : matchesModelPattern(entry.model, cleanModel || "default")),
      ),
    ) ?? config.tiers.find((tier) => tier.id === config.fallbackTierId)
  );
}

interface TierSwitchAlternative {
  engine: string;
  engineLabel: string;
  modelId: string;
  modelLabel: string;
  effort: string;
  tierName: string;
  limited: boolean;
}

export function tierAlternativesForChat(input: {
  config: ModelRoutingConfig;
  engine: string;
  modelId: string;
  installedEngineIds: ReadonlySet<string>;
  modelsByEngine: Record<string, EngineModel[]>;
  usageSnapshots: readonly ProviderLimits[];
  now: number;
}): TierSwitchAlternative[] {
  const tier = findTierForModel(input.config, input.engine, input.modelId);
  if (!tier) return [];
  const out: TierSwitchAlternative[] = [];
  const seen = new Set<string>();
  const currentKey = `${input.engine.toLowerCase()}::${(input.modelId || "default").toLowerCase()}`;

  for (const entry of tier.entries) {
    if (!input.installedEngineIds.has(entry.engine)) continue;
    const resolved = resolveConcreteModelForEntry(entry, input.modelsByEngine);
    if (!resolved) continue;
    const key = `${entry.engine.toLowerCase()}::${(resolved.modelId || "default").toLowerCase()}`;
    if (key === currentKey || seen.has(key)) continue;
    seen.add(key);
    out.push({
      engine: entry.engine,
      engineLabel: engineName(entry.engine),
      modelId: resolved.modelId,
      modelLabel: resolved.modelLabel,
      effort: entry.effort,
      tierName: tier.name,
      limited: isProviderAtLimit(entry.engine, input.usageSnapshots, input.now),
    });
  }
  return out;
}

interface RoutingTraceStep {
  id: string;
  stepId: RoutingStepId;
  stepLabel: string;
  candidateLabel: string;
  /** The agent the candidate runs with, when it is one. */
  engine?: string;
  status: "chosen" | "skipped" | "unavailable";
  why: string;
}

interface RoutingPlanContext {
  config: ModelRoutingConfig;
  waitItOutHere: boolean;
  problem: RoutingProblemKind;
  resetAtMs: number | null;
  now?: number;
  current: RoutingTuple;
  installedEngines: readonly { id: string; label: string }[];
  modelsByEngine: Record<string, EngineModel[]>;
  profilesByEngine: Record<string, AccountProfileView[]>;
  usageSnapshots: readonly ProviderLimits[];
  alreadyTriedKeys?: ReadonlySet<string>;
}

export interface RoutingPlanResult {
  chosen: PlannedRoutingAction | null;
  trace: RoutingTraceStep[];
  matchedTierName: string | null;
}

export function formatTupleSummary(tuple: RoutingTuple): string {
  const modelPart =
    tuple.modelLabel && tuple.modelLabel.toLowerCase() !== tuple.engineLabel.toLowerCase()
      ? `, ${tuple.modelLabel}`
      : "";
  const profilePart = tuple.profileId ? ` (${tuple.profileLabel})` : "";
  return `${tuple.engineLabel}${profilePart}${modelPart}`;
}

export function planRoutingAction(context: RoutingPlanContext): RoutingPlanResult {
  const now = context.now ?? Date.now();
  const { config, current, problem, resetAtMs, waitItOutHere } = context;
  const installed = new Map(context.installedEngines.map((item) => [item.id, item.label]));
  const tried = context.alreadyTriedKeys ?? new Set<string>();
  const tier = findTierForModel(config, current.engine, current.model);
  const problemWords = routingProblemLabel(problem).toLowerCase();
  const trace: RoutingTraceStep[] = [];
  let chosen: PlannedRoutingAction | null = null;

  const note = (
    stepId: RoutingStepId,
    id: string,
    status: RoutingTraceStep["status"],
    candidateLabel: string,
    why: string,
    engine?: string,
  ) => {
    const stepLabel = ROUTING_STEP_META[stepId].label;
    trace.push({
      id,
      stepId,
      stepLabel,
      candidateLabel,
      ...(engine ? { engine } : {}),
      status,
      why,
    });
  };
  /** Takes the first option that works; the ones after it are only listed. */
  const offer = (
    stepId: RoutingStepId,
    id: string,
    candidateLabel: string,
    action: PlannedRoutingAction,
    why: string,
    engine?: string,
  ) => {
    if (chosen) {
      note(
        stepId,
        id,
        "skipped",
        candidateLabel,
        "Earlier fallback option already matched.",
        engine,
      );
      return;
    }
    chosen = action;
    note(stepId, id, "chosen", candidateLabel, why, engine);
  };

  const tryAccounts = (enabled: boolean) => {
    const skip = (id: string, why: string) =>
      note("another_account", id, "skipped", "Other accounts", why);
    if (waitItOutHere)
      return skip("step-account-wait-here", "This chat is set to wait it out here.");
    if (!enabled) return skip("step-account-disabled", "Step is turned off.");
    if (!ACCOUNT_HOP_FIXES.has(problem))
      return skip("step-account-inapplicable", `Switching accounts does not fix ${problemWords}.`);
    if (!supportsAccountProfiles(current.engine))
      return note(
        "another_account",
        "step-account-unsupported",
        "unavailable",
        current.engineLabel,
        `${current.engineLabel} does not use multiple account profiles.`,
        current.engine,
      );

    const candidates: { profileId: string | null; label: string; signedIn: boolean | null }[] = [];
    if (current.profileId !== null)
      candidates.push({ profileId: null, label: "Local sign-in", signedIn: true });
    for (const profile of context.profilesByEngine[current.engine] ?? []) {
      if (!profile.enabled || profile.id === current.profileId) continue;
      candidates.push({ profileId: profile.id, label: profile.name, signedIn: profile.signedIn });
    }
    if (candidates.length === 0)
      return note(
        "another_account",
        "step-account-none",
        "unavailable",
        `No other ${current.engineLabel} account`,
        "Add a second account profile in Hub › Agents.",
      );

    for (const { profileId, label, signedIn } of candidates) {
      const target = { ...current, profileId, profileLabel: label };
      const id = `account-${profileId ?? "local"}`;
      const title = `${current.engineLabel} (${label})`;
      const refused =
        signedIn === false
          ? "Account is signed out."
          : tried.has(routingTupleKey(target))
            ? "Already tried during this recovery."
            : null;
      if (refused) note("another_account", id, "skipped", title, refused, current.engine);
      else
        offer(
          "another_account",
          id,
          title,
          { kind: "switch_account", target, reason: `Switch to ${title}` },
          "Available signed-in account on the same engine.",
          current.engine,
        );
    }
  };

  const tryTier = (enabled: boolean) => {
    const skip = (id: string, why: string) =>
      note("next_tier_model", id, "skipped", "Tier models", why);
    if (waitItOutHere) return skip("step-tier-wait-here", "This chat is set to wait it out here.");
    if (!enabled) return skip("step-tier-disabled", "Step is turned off.");
    if (!MODEL_HOP_FIXES.has(problem))
      return skip("step-tier-inapplicable", `Switching models does not fix ${problemWords}.`);
    if (!tier || tier.entries.length === 0)
      return note(
        "next_tier_model",
        "step-tier-none",
        "unavailable",
        "No matching tier",
        "This model is not in any tier and no fallback tier is set.",
      );

    for (const entry of tier.entries) {
      const { engine } = entry;
      const id = `tier-${entry.id}`;
      const engineLabel = installed.get(engine) ?? engineName(engine);
      const resolved = installed.has(engine)
        ? resolveConcreteModelForEntry(entry, context.modelsByEngine)
        : null;
      if (!resolved) {
        note(
          "next_tier_model",
          id,
          "unavailable",
          `${engineLabel}, ${entry.label || entry.model}`,
          installed.has(engine)
            ? `No installed ${engineLabel} model matches ${entry.model}.`
            : `${engineLabel} is not installed on this computer.`,
          engine,
        );
        continue;
      }

      const profileId = engine === current.engine ? current.profileId : null;
      const profile = (context.profilesByEngine[engine] ?? []).find(
        (item) => item.enabled && item.id === profileId,
      );
      const target: RoutingTuple = {
        engine,
        engineLabel,
        model: resolved.modelId,
        modelLabel: resolved.modelLabel,
        effort: entry.effort || current.effort,
        profileId,
        profileLabel: profileId ? (profile?.name ?? "Account") : "Local sign-in",
      };
      const title = formatTupleSummary(target);
      const key = routingTupleKey(target);
      const refused =
        key === routingTupleKey(current)
          ? "Currently active model that just failed."
          : tried.has(key)
            ? "Already tried during this recovery."
            : problem === "rate_limit" && engine === current.engine
              ? `Same ${engineLabel} account is currently rate-limited.`
              : isProviderAtLimit(engine, context.usageSnapshots, now)
                ? `${engineLabel} is currently at its usage limit.`
                : null;
      if (refused) note("next_tier_model", id, "skipped", title, refused, engine);
      else
        offer(
          "next_tier_model",
          id,
          title,
          {
            kind: "switch_model",
            target,
            tierName: tier.name,
            reason: `Switch to ${title} in ${tier.name}`,
          },
          `Next available model in ${tier.name}.`,
          engine,
        );
    }
  };

  const tryWait = (enabled: boolean) => {
    const skip = (id: string, why: string, label = "Wait for reset") =>
      note("wait_for_reset", id, "skipped", label, why);
    if (!enabled && !waitItOutHere) return skip("step-wait-disabled", "Step is turned off.");
    if (problem !== "rate_limit")
      return skip("step-wait-inapplicable", "Waiting applies only to usage limits.");
    if (resetAtMs === null)
      return note(
        "wait_for_reset",
        "step-wait-no-time",
        "unavailable",
        "Wait for reset",
        "The provider did not report when the limit resets.",
      );
    const waitMs = resetAtMs - now;
    const clock = formatResetClockTime(resetAtMs, now);
    const cap = formatWaitCapLabel(config.maxWaitMs);
    if (waitMs <= 0)
      return skip("step-wait-elapsed", "Reset time has already passed. Retry directly.");
    if (waitMs > config.maxWaitMs)
      return skip(
        "step-wait-over-cap",
        `Longer than your maximum wait of ${cap}.`,
        `Reset at ${clock}`,
      );
    offer(
      "wait_for_reset",
      chosen ? "step-wait-later" : "step-wait-chosen",
      `Wait until ${clock}`,
      { kind: "wait", resetAtMs, reason: `Wait until ${clock}` },
      `Within your ${cap} maximum wait.`,
    );
  };

  const notifyAndStop = () => {
    const reason = `No automatic fallback could recover from ${problemWords}.`;
    offer(
      "notify_and_stop",
      chosen ? "step-notify-later" : "step-notify-chosen",
      chosen ? "Notify you and stop" : "Notify you and keep the failed turn",
      { kind: "notify", reason },
      "Reached the end of your fallback steps.",
    );
  };

  if (problem === "context_limit" || problem === "other") {
    const reason =
      problem === "context_limit"
        ? "Context limits cannot be recovered by switching models automatically."
        : "This error needs your attention before continuing.";
    offer("notify_and_stop", "notify-attention", "Notify you", { kind: "notify", reason }, reason);
  } else if (!config.enabled && !waitItOutHere) {
    note(
      "notify_and_stop",
      "routing-disabled",
      "skipped",
      "Model routing is turned off",
      "Turn on Model routing to switch accounts or models automatically.",
    );
  } else {
    for (const step of config.steps) {
      if (step.id === "another_account") tryAccounts(step.enabled);
      else if (step.id === "next_tier_model") tryTier(step.enabled);
      else if (step.id === "wait_for_reset") tryWait(step.enabled);
      else notifyAndStop();
    }
  }

  return { chosen, trace, matchedTierName: tier?.name ?? null };
}

export function evaluateSwitchBack(input: {
  record: SwitchBackRecord;
  usageSnapshots: readonly ProviderLimits[];
}): { originalReset: boolean; currentLowWarning: string | null } {
  const now = Date.now();
  const { record, usageSnapshots } = input;
  const elapsedMs = now - record.switchedAtMs;

  let originalReset = false;
  if (record.originalResetAtMs !== null && now >= record.originalResetAtMs) {
    originalReset = true;
  } else if (elapsedMs >= 60_000) {
    const providerId = limitProviderForEngine(record.original.engine);
    const snapshot = providerId ? usageSnapshots.find((row) => row.id === providerId) : undefined;
    if (
      snapshot &&
      snapshot.status === "ok" &&
      snapshot.fetchedAt &&
      snapshot.fetchedAt > record.switchedAtMs
    ) {
      const stillBlocked = snapshot.windows.some(
        (window) =>
          (window.status === "rejected" || window.usedPercent >= 95) &&
          (window.resetsAt == null || window.resetsAt > now),
      );
      if (!stillBlocked) originalReset = true;
    }
  }

  const currentProvider = limitProviderForEngine(record.current.engine);
  const currentSnapshot = currentProvider
    ? usageSnapshots.find((row) => row.id === currentProvider)
    : undefined;
  const lowAlert = evaluateLowUsage(currentSnapshot, now);
  const currentLowWarning = lowAlert
    ? lowAlert.severity === "limited"
      ? `${lowAlert.providerName} has reached its limit.`
      : `${lowAlert.providerName} is running low (${lowAlert.remainingPercent}% left).`
    : null;

  return { originalReset, currentLowWarning };
}
