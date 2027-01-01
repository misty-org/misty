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

export const ROUTING_PROBLEM_OPTIONS: readonly { value: RoutingProblemKind; label: string }[] = [
  { value: "rate_limit", label: "Rate limit reached" },
  { value: "signed_out", label: "Signed out" },
  { value: "billing", label: "Billing issue" },
  { value: "temporarily_unavailable", label: "Temporarily unavailable" },
  { value: "model_unavailable", label: "Model unavailable" },
  { value: "connection_failed", label: "Connection failed" },
  { value: "context_limit", label: "Context limit reached" },
];

export function routingProblemLabel(kind: RoutingProblemKind): string {
  switch (kind) {
    case "rate_limit":
      return "Rate limit reached";
    case "signed_out":
      return "Signed out";
    case "billing":
      return "Billing issue";
    case "temporarily_unavailable":
      return "Temporarily unavailable";
    case "model_unavailable":
      return "Model unavailable";
    case "connection_failed":
      return "Connection failed";
    case "context_limit":
      return "Context limit reached";
    case "other":
      return "Turn failed";
  }
}

export interface ClassifiedFailure {
  kind: RoutingProblemKind;
  label: string;
  isRateLimit: boolean;
  resetAtMs: number | null;
  summary: string;
  allowsAccountHop: boolean;
  allowsModelHop: boolean;
  allowsWait: boolean;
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

export function isProviderAtLimit(
  engine: string,
  snapshots: readonly ProviderLimits[],
  now = Date.now(),
): { limited: boolean; resetAtMs: number | null } {
  const providerId = limitProviderForEngine(engine);
  if (!providerId) return { limited: false, resetAtMs: null };
  const snapshot = snapshots.find((row) => row.id === providerId);
  if (!snapshot || snapshot.status !== "ok") return { limited: false, resetAtMs: null };
  const blocked = snapshot.windows.find(
    (window) =>
      (window.status === "rejected" || window.usedPercent >= 100) &&
      (window.resetsAt == null || window.resetsAt > now),
  );
  if (!blocked) return { limited: false, resetAtMs: null };
  return { limited: true, resetAtMs: blocked.resetsAt ?? null };
}

export function classifyTurnFailure(input: {
  failureText?: string;
  turnError?: Failure | null;
  usageSnapshot?: ProviderLimits;
  now?: number;
}): ClassifiedFailure {
  const now = input.now ?? Date.now();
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
    allowsAccountHop: kind === "rate_limit" || kind === "signed_out" || kind === "billing",
    allowsModelHop:
      kind === "rate_limit" ||
      kind === "signed_out" ||
      kind === "billing" ||
      kind === "temporarily_unavailable" ||
      kind === "model_unavailable",
    allowsWait: kind === "rate_limit",
  };
}

export function matchesModelPattern(pattern: string, modelId: string): boolean {
  const cleanPattern = pattern.trim().toLowerCase();
  const cleanModel = modelId.trim().toLowerCase();
  if (!cleanPattern || cleanPattern === "*") return true;
  if (!cleanModel || cleanModel === "default")
    return cleanPattern === "default" || cleanPattern === "*";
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

export function resolveConcreteModelForEntry(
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

export function findTierForModel(
  config: ModelRoutingConfig,
  engine: string,
  modelId: string,
): { tier: RoutingTier; matchedEntryIndex: number; viaFallback: boolean } | null {
  const cleanEngine = engine.trim().toLowerCase();
  const cleanModel = modelId.trim();

  for (const tier of config.tiers) {
    const exactIndex = tier.entries.findIndex(
      (entry) =>
        entry.engine === cleanEngine &&
        entry.kind === "model" &&
        entry.model.toLowerCase() === cleanModel.toLowerCase(),
    );
    if (exactIndex >= 0) {
      return { tier, matchedEntryIndex: exactIndex, viaFallback: false };
    }
    const patternIndex = tier.entries.findIndex(
      (entry) =>
        entry.engine === cleanEngine &&
        entry.kind === "pattern" &&
        matchesModelPattern(entry.model, cleanModel || "default"),
    );
    if (patternIndex >= 0) {
      return { tier, matchedEntryIndex: patternIndex, viaFallback: false };
    }
  }

  if (config.fallbackTierId) {
    const fallback = config.tiers.find((tier) => tier.id === config.fallbackTierId);
    if (fallback) {
      return { tier: fallback, matchedEntryIndex: -1, viaFallback: true };
    }
  }
  return null;
}

export interface TierSwitchAlternative {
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
  usageSnapshots?: readonly ProviderLimits[];
  now?: number;
}): TierSwitchAlternative[] {
  const found = findTierForModel(input.config, input.engine, input.modelId);
  if (!found) return [];
  const now = input.now ?? Date.now();
  const snapshots = input.usageSnapshots ?? [];
  const out: TierSwitchAlternative[] = [];
  const seen = new Set<string>();
  const currentKey = `${input.engine.toLowerCase()}::${(input.modelId || "default").toLowerCase()}`;

  for (const entry of found.tier.entries) {
    if (!input.installedEngineIds.has(entry.engine)) continue;
    const resolved = resolveConcreteModelForEntry(entry, input.modelsByEngine);
    if (!resolved) continue;
    const key = `${entry.engine.toLowerCase()}::${(resolved.modelId || "default").toLowerCase()}`;
    if (key === currentKey || seen.has(key)) continue;
    seen.add(key);
    const { limited } = isProviderAtLimit(entry.engine, snapshots, now);
    out.push({
      engine: entry.engine,
      engineLabel: engineName(entry.engine),
      modelId: resolved.modelId,
      modelLabel: resolved.modelLabel,
      effort: entry.effort,
      tierName: found.tier.name,
      limited,
    });
  }
  return out;
}

export interface RoutingTraceStep {
  id: string;
  stepId: RoutingStepId;
  stepLabel: string;
  candidateLabel: string;
  /** The agent the candidate runs with, when it is one. */
  engine?: string;
  status: "chosen" | "skipped" | "unavailable";
  why: string;
}

export interface RoutingPlanContext {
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

function problemCapabilities(problem: RoutingProblemKind) {
  return {
    allowsAccountHop: problem === "rate_limit" || problem === "signed_out" || problem === "billing",
    allowsModelHop:
      problem === "rate_limit" ||
      problem === "signed_out" ||
      problem === "billing" ||
      problem === "temporarily_unavailable" ||
      problem === "model_unavailable",
    allowsWait: problem === "rate_limit",
  };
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
  const trace: RoutingTraceStep[] = [];
  const caps = problemCapabilities(problem);
  const installedMap = new Map(context.installedEngines.map((item) => [item.id, item.label]));
  const tried = context.alreadyTriedKeys ?? new Set<string>();
  const matchedTier = findTierForModel(config, current.engine, current.model);

  if (problem === "context_limit" || problem === "other") {
    const reason =
      problem === "context_limit"
        ? "Context limits cannot be recovered by switching models automatically."
        : "This error needs your attention before continuing.";
    trace.push({
      id: "notify-attention",
      stepId: "notify_and_stop",
      stepLabel: ROUTING_STEP_META.notify_and_stop.label,
      candidateLabel: "Notify you",
      status: "chosen",
      why: reason,
    });
    return {
      chosen: { kind: "notify", reason },
      trace,
      matchedTierName: matchedTier?.tier.name ?? null,
    };
  }

  if (!config.enabled && !waitItOutHere) {
    trace.push({
      id: "routing-disabled",
      stepId: "notify_and_stop",
      stepLabel: ROUTING_STEP_META.notify_and_stop.label,
      candidateLabel: "Model routing is turned off",
      status: "skipped",
      why: "Turn on Model routing to switch accounts or models automatically.",
    });
    return {
      chosen: null,
      trace,
      matchedTierName: matchedTier?.tier.name ?? null,
    };
  }

  let chosen: PlannedRoutingAction | null = null;

  for (const step of config.steps) {
    const stepLabel = ROUTING_STEP_META[step.id].label;

    if (step.id === "another_account") {
      if (waitItOutHere) {
        trace.push({
          id: "step-account-wait-here",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Other accounts",
          status: "skipped",
          why: "This chat is set to wait it out here.",
        });
        continue;
      }
      if (!step.enabled) {
        trace.push({
          id: "step-account-disabled",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Other accounts",
          status: "skipped",
          why: "Step is turned off.",
        });
        continue;
      }
      if (!caps.allowsAccountHop) {
        trace.push({
          id: "step-account-inapplicable",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Other accounts",
          status: "skipped",
          why: `Switching accounts does not fix ${routingProblemLabel(problem).toLowerCase()}.`,
        });
        continue;
      }
      if (!supportsAccountProfiles(current.engine)) {
        trace.push({
          id: "step-account-unsupported",
          stepId: step.id,
          stepLabel,
          candidateLabel: current.engineLabel,
          engine: current.engine,
          status: "unavailable",
          why: `${current.engineLabel} does not use multiple account profiles.`,
        });
        continue;
      }

      const enabledProfiles = (context.profilesByEngine[current.engine] ?? []).filter(
        (profile) => profile.enabled,
      );
      const candidates: { profileId: string | null; label: string; signedIn: boolean | null }[] =
        [];
      if (current.profileId !== null) {
        candidates.push({ profileId: null, label: "Local sign-in", signedIn: true });
      }
      for (const profile of enabledProfiles) {
        if (profile.id === current.profileId) continue;
        candidates.push({
          profileId: profile.id,
          label: profile.name,
          signedIn: profile.signedIn,
        });
      }

      if (candidates.length === 0) {
        trace.push({
          id: "step-account-none",
          stepId: step.id,
          stepLabel,
          candidateLabel: `No other ${current.engineLabel} account`,
          status: "unavailable",
          why: "Add a second account profile in Hub › Agents.",
        });
        continue;
      }

      for (const candidate of candidates) {
        const target: RoutingTuple = {
          ...current,
          profileId: candidate.profileId,
          profileLabel: candidate.label,
        };
        const candidateTitle = `${current.engineLabel} (${candidate.label})`;
        if (candidate.signedIn === false) {
          trace.push({
            id: `account-${candidate.profileId ?? "local"}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: candidateTitle,
            engine: current.engine,
            status: "skipped",
            why: "Account is signed out.",
          });
          continue;
        }
        if (tried.has(routingTupleKey(target))) {
          trace.push({
            id: `account-${candidate.profileId ?? "local"}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: candidateTitle,
            engine: current.engine,
            status: "skipped",
            why: "Already tried during this recovery.",
          });
          continue;
        }
        if (!chosen) {
          chosen = {
            kind: "switch_account",
            target,
            reason: `Switch to ${candidateTitle}`,
          };
          trace.push({
            id: `account-${candidate.profileId ?? "local"}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: candidateTitle,
            engine: current.engine,
            status: "chosen",
            why: "Available signed-in account on the same engine.",
          });
        } else {
          trace.push({
            id: `account-${candidate.profileId ?? "local"}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: candidateTitle,
            engine: current.engine,
            status: "skipped",
            why: "Earlier fallback option already matched.",
          });
        }
      }
      continue;
    }

    if (step.id === "next_tier_model") {
      if (waitItOutHere) {
        trace.push({
          id: "step-tier-wait-here",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Tier models",
          status: "skipped",
          why: "This chat is set to wait it out here.",
        });
        continue;
      }
      if (!step.enabled) {
        trace.push({
          id: "step-tier-disabled",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Tier models",
          status: "skipped",
          why: "Step is turned off.",
        });
        continue;
      }
      if (!caps.allowsModelHop) {
        trace.push({
          id: "step-tier-inapplicable",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Tier models",
          status: "skipped",
          why: `Switching models does not fix ${routingProblemLabel(problem).toLowerCase()}.`,
        });
        continue;
      }
      if (!matchedTier || matchedTier.tier.entries.length === 0) {
        trace.push({
          id: "step-tier-none",
          stepId: step.id,
          stepLabel,
          candidateLabel: "No matching tier",
          status: "unavailable",
          why: "This model is not in any tier and no fallback tier is set.",
        });
        continue;
      }

      const currentTupleKey = routingTupleKey(current);
      for (const entry of matchedTier.tier.entries) {
        const entryEngineLabel = installedMap.get(entry.engine) ?? engineName(entry.engine);
        const entryTitle = `${entryEngineLabel}, ${entry.label || entry.model}`;
        if (!installedMap.has(entry.engine)) {
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: entryTitle,
            engine: entry.engine,
            status: "unavailable",
            why: `${entryEngineLabel} is not installed on this computer.`,
          });
          continue;
        }
        const resolved = resolveConcreteModelForEntry(entry, context.modelsByEngine);
        if (!resolved) {
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: entryTitle,
            engine: entry.engine,
            status: "unavailable",
            why: `No installed ${entryEngineLabel} model matches ${entry.model}.`,
          });
          continue;
        }

        const profiles = (context.profilesByEngine[entry.engine] ?? []).filter((p) => p.enabled);
        const targetProfileId = entry.engine === current.engine ? current.profileId : null;
        const targetProfileLabel = targetProfileId
          ? (profiles.find((p) => p.id === targetProfileId)?.name ?? "Account")
          : "Local sign-in";

        const target: RoutingTuple = {
          engine: entry.engine,
          engineLabel: entryEngineLabel,
          model: resolved.modelId,
          modelLabel: resolved.modelLabel,
          effort: entry.effort || current.effort,
          profileId: targetProfileId,
          profileLabel: targetProfileLabel,
        };
        const targetKey = routingTupleKey(target);
        const targetDisplay = formatTupleSummary(target);

        if (targetKey === currentTupleKey) {
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: targetDisplay,
            engine: entry.engine,
            status: "skipped",
            why: "Currently active model that just failed.",
          });
          continue;
        }
        if (tried.has(targetKey)) {
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: targetDisplay,
            engine: entry.engine,
            status: "skipped",
            why: "Already tried during this recovery.",
          });
          continue;
        }
        if (problem === "rate_limit" && entry.engine === current.engine) {
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: targetDisplay,
            engine: entry.engine,
            status: "skipped",
            why: `Same ${entryEngineLabel} account is currently rate-limited.`,
          });
          continue;
        }
        const limitCheck = isProviderAtLimit(entry.engine, context.usageSnapshots, now);
        if (limitCheck.limited) {
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: targetDisplay,
            engine: entry.engine,
            status: "skipped",
            why: `${entryEngineLabel} is currently at its usage limit.`,
          });
          continue;
        }

        if (!chosen) {
          chosen = {
            kind: "switch_model",
            target,
            tierId: matchedTier.tier.id,
            tierName: matchedTier.tier.name,
            reason: `Switch to ${targetDisplay} in ${matchedTier.tier.name}`,
          };
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: targetDisplay,
            engine: entry.engine,
            status: "chosen",
            why: `Next available model in ${matchedTier.tier.name}.`,
          });
        } else {
          trace.push({
            id: `tier-${entry.id}`,
            stepId: step.id,
            stepLabel,
            candidateLabel: targetDisplay,
            engine: entry.engine,
            status: "skipped",
            why: "Earlier fallback option already matched.",
          });
        }
      }
      continue;
    }

    if (step.id === "wait_for_reset") {
      if (!step.enabled && !waitItOutHere) {
        trace.push({
          id: "step-wait-disabled",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Wait for reset",
          status: "skipped",
          why: "Step is turned off.",
        });
        continue;
      }
      if (!caps.allowsWait) {
        trace.push({
          id: "step-wait-inapplicable",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Wait for reset",
          status: "skipped",
          why: "Waiting applies only to usage limits.",
        });
        continue;
      }
      if (resetAtMs === null) {
        trace.push({
          id: "step-wait-no-time",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Wait for reset",
          status: "unavailable",
          why: "The provider did not report when the limit resets.",
        });
        continue;
      }
      const waitMs = resetAtMs - now;
      if (waitMs <= 0) {
        trace.push({
          id: "step-wait-elapsed",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Wait for reset",
          status: "skipped",
          why: "Reset time has already passed. Retry directly.",
        });
        continue;
      }
      if (waitMs > config.maxWaitMs) {
        trace.push({
          id: "step-wait-over-cap",
          stepId: step.id,
          stepLabel,
          candidateLabel: `Reset at ${formatResetClockTime(resetAtMs, now)}`,
          status: "skipped",
          why: `Longer than your maximum wait of ${formatWaitCapLabel(config.maxWaitMs)}.`,
        });
        continue;
      }

      if (!chosen) {
        chosen = {
          kind: "wait",
          resetAtMs,
          waitMs,
          reason: `Wait until ${formatResetClockTime(resetAtMs, now)}`,
        };
        trace.push({
          id: "step-wait-chosen",
          stepId: step.id,
          stepLabel,
          candidateLabel: `Wait until ${formatResetClockTime(resetAtMs, now)}`,
          status: "chosen",
          why: `Within your ${formatWaitCapLabel(config.maxWaitMs)} maximum wait.`,
        });
      } else {
        trace.push({
          id: "step-wait-later",
          stepId: step.id,
          stepLabel,
          candidateLabel: `Wait until ${formatResetClockTime(resetAtMs, now)}`,
          status: "skipped",
          why: "Earlier fallback option already matched.",
        });
      }
      continue;
    }

    if (step.id === "notify_and_stop") {
      if (!chosen) {
        const reason = `No automatic fallback could recover from ${routingProblemLabel(problem).toLowerCase()}.`;
        chosen = { kind: "notify", reason };
        trace.push({
          id: "step-notify-chosen",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Notify you and keep the failed turn",
          status: "chosen",
          why: "Reached the end of your fallback steps.",
        });
      } else {
        trace.push({
          id: "step-notify-later",
          stepId: step.id,
          stepLabel,
          candidateLabel: "Notify you and stop",
          status: "skipped",
          why: "Earlier fallback option already matched.",
        });
      }
    }
  }

  return {
    chosen,
    trace,
    matchedTierName: matchedTier?.tier.name ?? null,
  };
}

export function evaluateSwitchBack(input: {
  record: SwitchBackRecord;
  usageSnapshots: readonly ProviderLimits[];
  now?: number;
}): { originalReset: boolean; currentLowWarning: string | null } {
  const now = input.now ?? Date.now();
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
