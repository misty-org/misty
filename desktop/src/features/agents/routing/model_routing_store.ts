import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import {
  DEFAULT_MAX_LIMIT_WAIT_MS,
  MAX_LIMIT_WAIT_MS,
  MIN_AUTO_WAIT_CAP_MS,
  clampWaitDurationMs,
} from "./limit_wait_store";

export type RoutingStepId =
  "another_account" | "next_tier_model" | "wait_for_reset" | "notify_and_stop";

export interface RoutingStepConfig {
  id: RoutingStepId;
  enabled: boolean;
}

export type RoutingEntryKind = "model" | "pattern";

export interface RoutingTierEntry {
  id: string;
  engine: string;
  /** Exact model id or wildcard pattern containing `*`. */
  model: string;
  kind: RoutingEntryKind;
  /** Optional reasoning effort to apply when switching to this entry. */
  effort: string;
  label?: string;
}

export interface RoutingTier {
  id: string;
  name: string;
  entries: RoutingTierEntry[];
}

export type SwitchBackPolicy = "ask" | "auto" | "stay";

export interface ModelRoutingConfig {
  version: 1;
  enabled: boolean;
  tiers: RoutingTier[];
  /** Tier used when the active model is not listed in any tier, or null to skip the tier step. */
  fallbackTierId: string | null;
  steps: RoutingStepConfig[];
  /** Max time to wait for a usage limit reset (1 hour to 7 days, default 6 hours). */
  maxWaitMs: number;
  /** Countdown window before an automatic switch or wait executes (default 15 seconds). */
  countdownSeconds: number;
  /** Behavior when the original account or model's usage limit resets. */
  switchBack: SwitchBackPolicy;
}

export const ROUTING_STEP_META: Readonly<
  Record<RoutingStepId, { label: string; description: string; pinnedLast?: boolean }>
> = {
  another_account: {
    label: "Another signed-in account",
    description:
      "Switch to another signed-in account profile on the same engine, skipping accounts at their limit.",
  },
  next_tier_model: {
    label: "Next model in the tier",
    description:
      "Switch to the next available equivalent model in the matching tier on this computer.",
  },
  wait_for_reset: {
    label: "Wait for the limit to reset",
    description:
      "If the provider reports when the limit resets and it is within your maximum wait, wait and continue automatically.",
  },
  notify_and_stop: {
    label: "Notify me and stop",
    description: "Tell you what stopped the turn and leave recovery buttons in the chat.",
    pinnedLast: true,
  },
};

export const DEFAULT_ROUTING_COUNTDOWN_SECONDS = 15;

export function createDefaultRoutingTiers(): RoutingTier[] {
  return [
    {
      id: "flagship",
      name: "Flagship",
      entries: [
        {
          id: "flagship-claude-opus",
          engine: "claude",
          model: "*opus*",
          kind: "pattern",
          effort: "high",
          label: "Claude Opus",
        },
        {
          id: "flagship-codex-gpt5",
          engine: "codex",
          model: "*gpt-5*",
          kind: "pattern",
          effort: "high",
          label: "Codex GPT-5",
        },
        {
          id: "flagship-agy-pro",
          engine: "agy",
          model: "*pro*",
          kind: "pattern",
          effort: "high",
          label: "Antigravity Pro",
        },
        {
          id: "flagship-grok-4",
          engine: "grok",
          model: "*grok-4*",
          kind: "pattern",
          effort: "high",
          label: "Grok 4",
        },
      ],
    },
    {
      id: "balanced",
      name: "Balanced",
      entries: [
        {
          id: "balanced-claude-sonnet",
          engine: "claude",
          model: "*sonnet*",
          kind: "pattern",
          effort: "medium",
          label: "Claude Sonnet",
        },
        {
          id: "balanced-codex",
          engine: "codex",
          model: "*codex*",
          kind: "pattern",
          effort: "medium",
          label: "Codex",
        },
        {
          id: "balanced-agy-flash",
          engine: "agy",
          model: "*flash*",
          kind: "pattern",
          effort: "medium",
          label: "Antigravity Flash",
        },
        {
          id: "balanced-grok-3",
          engine: "grok",
          model: "*grok-3*",
          kind: "pattern",
          effort: "medium",
          label: "Grok 3",
        },
      ],
    },
    {
      id: "fast",
      name: "Fast",
      entries: [
        {
          id: "fast-claude-haiku",
          engine: "claude",
          model: "*haiku*",
          kind: "pattern",
          effort: "low",
          label: "Claude Haiku",
        },
        {
          id: "fast-codex-mini",
          engine: "codex",
          model: "*mini*",
          kind: "pattern",
          effort: "low",
          label: "Codex Mini",
        },
        {
          id: "fast-gemini",
          engine: "gemini",
          model: "*",
          kind: "pattern",
          effort: "",
          label: "Gemini CLI",
        },
      ],
    },
  ];
}

export function createDefaultRoutingSteps(): RoutingStepConfig[] {
  return [
    { id: "another_account", enabled: true },
    { id: "next_tier_model", enabled: true },
    { id: "wait_for_reset", enabled: true },
    { id: "notify_and_stop", enabled: true },
  ];
}

export const DEFAULT_MODEL_ROUTING_CONFIG: ModelRoutingConfig = {
  version: 1,
  enabled: true,
  tiers: createDefaultRoutingTiers(),
  fallbackTierId: "flagship",
  steps: createDefaultRoutingSteps(),
  maxWaitMs: DEFAULT_MAX_LIMIT_WAIT_MS,
  countdownSeconds: DEFAULT_ROUTING_COUNTDOWN_SECONDS,
  switchBack: "ask",
};

const ALL_STEP_IDS: readonly RoutingStepId[] = [
  "another_account",
  "next_tier_model",
  "wait_for_reset",
  "notify_and_stop",
];

function isStepId(value: unknown): value is RoutingStepId {
  return typeof value === "string" && (ALL_STEP_IDS as readonly string[]).includes(value);
}

function makeId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}-${crypto.randomUUID().slice(0, 8)}`;
  }
  return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

function normalizeEntry(raw: unknown): RoutingTierEntry | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const item = raw as Record<string, unknown>;
  const engine = typeof item.engine === "string" ? item.engine.trim().toLowerCase() : "";
  const model = typeof item.model === "string" ? item.model.trim() : "";
  if (!engine || !model) return undefined;
  const kind: RoutingEntryKind =
    item.kind === "pattern" || (item.kind !== "model" && model.includes("*")) ? "pattern" : "model";
  return {
    id: typeof item.id === "string" && item.id.trim() ? item.id.trim() : makeId("entry"),
    engine,
    model,
    kind,
    effort: typeof item.effort === "string" ? item.effort.trim() : "",
    label: typeof item.label === "string" && item.label.trim() ? item.label.trim() : undefined,
  };
}

function normalizeTier(raw: unknown): RoutingTier | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const item = raw as Record<string, unknown>;
  const name = typeof item.name === "string" ? item.name.trim() : "";
  if (!name) return undefined;
  const entries = Array.isArray(item.entries)
    ? item.entries.map(normalizeEntry).filter((entry): entry is RoutingTierEntry => Boolean(entry))
    : [];
  return {
    id: typeof item.id === "string" && item.id.trim() ? item.id.trim() : makeId("tier"),
    name,
    entries,
  };
}

function normalizeSteps(raw: unknown): RoutingStepConfig[] {
  const seen = new Set<RoutingStepId>();
  const ordered: RoutingStepConfig[] = [];
  if (Array.isArray(raw)) {
    for (const item of raw) {
      if (!item || typeof item !== "object" || Array.isArray(item)) continue;
      const record = item as Record<string, unknown>;
      if (!isStepId(record.id) || seen.has(record.id)) continue;
      seen.add(record.id);
      if (record.id === "notify_and_stop") continue;
      ordered.push({ id: record.id, enabled: record.enabled !== false });
    }
  }
  for (const fallback of createDefaultRoutingSteps()) {
    if (fallback.id === "notify_and_stop") continue;
    if (!seen.has(fallback.id)) ordered.push(fallback);
  }
  ordered.push({ id: "notify_and_stop", enabled: true });
  return ordered;
}

function normalizeConfig(raw: unknown): ModelRoutingConfig {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return DEFAULT_MODEL_ROUTING_CONFIG;
  const source = raw as Record<string, unknown>;
  const tiers = Array.isArray(source.tiers)
    ? source.tiers.map(normalizeTier).filter((tier): tier is RoutingTier => Boolean(tier))
    : createDefaultRoutingTiers();
  const fallbackTierId =
    source.fallbackTierId === null
      ? null
      : typeof source.fallbackTierId === "string" &&
          tiers.some((tier) => tier.id === source.fallbackTierId)
        ? source.fallbackTierId
        : (tiers[0]?.id ?? null);
  const rawMaxWait =
    typeof source.maxWaitMs === "number" && Number.isFinite(source.maxWaitMs)
      ? Math.max(MIN_AUTO_WAIT_CAP_MS, Math.min(MAX_LIMIT_WAIT_MS, source.maxWaitMs))
      : DEFAULT_MAX_LIMIT_WAIT_MS;
  const rawCountdown =
    typeof source.countdownSeconds === "number" && Number.isFinite(source.countdownSeconds)
      ? Math.max(5, Math.min(60, Math.round(source.countdownSeconds)))
      : DEFAULT_ROUTING_COUNTDOWN_SECONDS;
  const switchBack: SwitchBackPolicy =
    source.switchBack === "auto" || source.switchBack === "stay" || source.switchBack === "ask"
      ? source.switchBack
      : "ask";
  return {
    version: 1,
    enabled: source.enabled !== false,
    tiers,
    fallbackTierId,
    steps: normalizeSteps(source.steps),
    maxWaitMs: rawMaxWait,
    countdownSeconds: rawCountdown,
    switchBack,
  };
}

export const useModelRoutingSetting = createDeviceSetting<ModelRoutingConfig>({
  scope: "shell.model-routing.v1",
  defaults: DEFAULT_MODEL_ROUTING_CONFIG,
  normalize: normalizeConfig,
});

export function useModelRoutingConfig(): { config: ModelRoutingConfig; loaded: boolean } {
  const value = useModelRoutingSetting((state) => state.value);
  const loaded = useModelRoutingSetting((state) => state.loaded);
  return { config: value, loaded };
}

export function getModelRoutingConfig(): ModelRoutingConfig {
  return useModelRoutingSetting.getState().value;
}

export function setModelRoutingEnabled(enabled: boolean): void {
  useModelRoutingSetting.getState().set((current) => ({ ...current, enabled }));
}

export function setFallbackTierId(fallbackTierId: string | null): void {
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    fallbackTierId:
      fallbackTierId && current.tiers.some((tier) => tier.id === fallbackTierId)
        ? fallbackTierId
        : null,
  }));
}

export function setMaxWaitMs(ms: number): void {
  const clamped = clampWaitDurationMs(ms);
  useModelRoutingSetting.getState().set((current) => ({ ...current, maxWaitMs: clamped }));
}

export function setSwitchBackPolicy(switchBack: SwitchBackPolicy): void {
  useModelRoutingSetting.getState().set((current) => ({ ...current, switchBack }));
}

export function toggleRoutingStep(stepId: RoutingStepId, enabled: boolean): void {
  if (stepId === "notify_and_stop") return;
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    steps: current.steps.map((step) => (step.id === stepId ? { ...step, enabled } : step)),
  }));
}

export function moveRoutingStep(stepId: RoutingStepId, direction: "up" | "down"): void {
  if (stepId === "notify_and_stop") return;
  useModelRoutingSetting.getState().set((current) => {
    const movable = current.steps.filter((step) => step.id !== "notify_and_stop");
    const index = movable.findIndex((step) => step.id === stepId);
    if (index < 0) return current;
    const nextIndex = direction === "up" ? index - 1 : index + 1;
    if (nextIndex < 0 || nextIndex >= movable.length) return current;
    const reordered = [...movable];
    const [picked] = reordered.splice(index, 1);
    reordered.splice(nextIndex, 0, picked!);
    return {
      ...current,
      steps: [...reordered, { id: "notify_and_stop", enabled: true }],
    };
  });
}

export function reorderRoutingSteps(order: readonly RoutingStepId[]): void {
  useModelRoutingSetting.getState().set((current) => {
    const movable = current.steps.filter((step) => step.id !== "notify_and_stop");
    const byId = new Map(movable.map((step) => [step.id, step]));
    const reordered: typeof movable = [];
    const seen = new Set<RoutingStepId>();
    for (const id of order) {
      const step = byId.get(id);
      if (step && !seen.has(id)) {
        seen.add(id);
        reordered.push(step);
      }
    }
    for (const step of movable) {
      if (!seen.has(step.id)) reordered.push(step);
    }
    return {
      ...current,
      steps: [...reordered, { id: "notify_and_stop", enabled: true }],
    };
  });
}

export function addRoutingTier(
  name: string,
  initialEntry?: Omit<RoutingTierEntry, "id">,
): RoutingTier {
  const created: RoutingTier = {
    id: makeId("tier"),
    name: name.trim() || "New tier",
    entries: initialEntry ? [{ ...initialEntry, id: makeId("entry") }] : [],
  };
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: [...current.tiers, created],
  }));
  return created;
}

export function renameRoutingTier(tierId: string, name: string): void {
  const trimmed = name.trim();
  if (!trimmed) return;
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: current.tiers.map((tier) => (tier.id === tierId ? { ...tier, name: trimmed } : tier)),
  }));
}

export function deleteRoutingTier(tierId: string): { deleted: RoutingTier; index: number } | null {
  const current = useModelRoutingSetting.getState().value;
  const index = current.tiers.findIndex((tier) => tier.id === tierId);
  if (index < 0) return null;
  const deleted = current.tiers[index]!;
  useModelRoutingSetting.getState().set((prev) => {
    const nextTiers = prev.tiers.filter((tier) => tier.id !== tierId);
    const nextFallback =
      prev.fallbackTierId === tierId ? (nextTiers[0]?.id ?? null) : prev.fallbackTierId;
    return { ...prev, tiers: nextTiers, fallbackTierId: nextFallback };
  });
  return { deleted, index };
}

export function restoreRoutingTier(tier: RoutingTier, index: number): void {
  useModelRoutingSetting.getState().set((current) => {
    if (current.tiers.some((existing) => existing.id === tier.id)) return current;
    const next = [...current.tiers];
    const at = Math.max(0, Math.min(index, next.length));
    next.splice(at, 0, tier);
    return { ...current, tiers: next };
  });
}

export function moveRoutingTier(tierId: string, direction: "up" | "down"): void {
  useModelRoutingSetting.getState().set((current) => {
    const index = current.tiers.findIndex((tier) => tier.id === tierId);
    if (index < 0) return current;
    const nextIndex = direction === "up" ? index - 1 : index + 1;
    if (nextIndex < 0 || nextIndex >= current.tiers.length) return current;
    const next = [...current.tiers];
    const [picked] = next.splice(index, 1);
    next.splice(nextIndex, 0, picked!);
    return { ...current, tiers: next };
  });
}

export function addTierEntry(
  tierId: string,
  entry: Omit<RoutingTierEntry, "id">,
): RoutingTierEntry | null {
  const cleanEngine = entry.engine.trim().toLowerCase();
  const cleanModel = entry.model.trim();
  if (!cleanEngine || !cleanModel) return null;
  const created: RoutingTierEntry = {
    ...entry,
    id: makeId("entry"),
    engine: cleanEngine,
    model: cleanModel,
  };
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: current.tiers.map((tier) =>
      tier.id === tierId ? { ...tier, entries: [...tier.entries, created] } : tier,
    ),
  }));
  return created;
}

export function updateTierEntry(
  tierId: string,
  entryId: string,
  patch: Partial<Omit<RoutingTierEntry, "id">>,
): void {
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: current.tiers.map((tier) =>
      tier.id === tierId
        ? {
            ...tier,
            entries: tier.entries.map((entry) =>
              entry.id === entryId ? { ...entry, ...patch } : entry,
            ),
          }
        : tier,
    ),
  }));
}

export function removeTierEntry(
  tierId: string,
  entryId: string,
): { tierId: string; entry: RoutingTierEntry; index: number } | null {
  const tier = useModelRoutingSetting
    .getState()
    .value.tiers.find((candidate) => candidate.id === tierId);
  if (!tier) return null;
  const index = tier.entries.findIndex((candidate) => candidate.id === entryId);
  if (index < 0) return null;
  const entry = tier.entries[index]!;
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: current.tiers.map((item) =>
      item.id === tierId
        ? { ...item, entries: item.entries.filter((candidate) => candidate.id !== entryId) }
        : item,
    ),
  }));
  return { tierId, entry, index };
}

export function restoreTierEntry(tierId: string, entry: RoutingTierEntry, index: number): void {
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: current.tiers.map((tier) => {
      if (tier.id !== tierId) return tier;
      if (tier.entries.some((existing) => existing.id === entry.id)) return tier;
      const next = [...tier.entries];
      const at = Math.max(0, Math.min(index, next.length));
      next.splice(at, 0, entry);
      return { ...tier, entries: next };
    }),
  }));
}

export function moveTierEntry(tierId: string, entryId: string, direction: "up" | "down"): void {
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: current.tiers.map((tier) => {
      if (tier.id !== tierId) return tier;
      const index = tier.entries.findIndex((entry) => entry.id === entryId);
      if (index < 0) return tier;
      const nextIndex = direction === "up" ? index - 1 : index + 1;
      if (nextIndex < 0 || nextIndex >= tier.entries.length) return tier;
      const next = [...tier.entries];
      const [picked] = next.splice(index, 1);
      next.splice(nextIndex, 0, picked!);
      return { ...tier, entries: next };
    }),
  }));
}

export function reorderTierEntries(tierId: string, order: readonly string[]): void {
  useModelRoutingSetting.getState().set((current) => ({
    ...current,
    tiers: current.tiers.map((tier) => {
      if (tier.id !== tierId) return tier;
      const byId = new Map(tier.entries.map((entry) => [entry.id, entry]));
      const next: RoutingTierEntry[] = [];
      const seen = new Set<string>();
      for (const id of order) {
        const entry = byId.get(id);
        if (entry && !seen.has(id)) {
          seen.add(id);
          next.push(entry);
        }
      }
      for (const entry of tier.entries) {
        if (!seen.has(entry.id)) next.push(entry);
      }
      return { ...tier, entries: next };
    }),
  }));
}

export function resetModelRoutingConfig(disableOnReset = false): void {
  useModelRoutingSetting.getState().set({
    ...DEFAULT_MODEL_ROUTING_CONFIG,
    enabled: !disableOnReset,
    tiers: createDefaultRoutingTiers(),
    steps: createDefaultRoutingSteps(),
  });
}

/* ------------------------------------------------------------------------- */
/* Ephemeral per-thread routing runtime state                                */
/* ------------------------------------------------------------------------- */

export type RoutingProblemKind =
  | "rate_limit"
  | "signed_out"
  | "billing"
  | "temporarily_unavailable"
  | "model_unavailable"
  | "connection_failed"
  | "context_limit"
  | "other";

export interface RoutingTuple {
  engine: string;
  engineLabel: string;
  model: string;
  modelLabel: string;
  effort: string;
  profileId: string | null;
  profileLabel: string;
}

export type PlannedRoutingAction =
  | { kind: "switch_account"; target: RoutingTuple; reason: string }
  | { kind: "switch_model"; target: RoutingTuple; tierId: string; tierName: string; reason: string }
  | { kind: "wait"; resetAtMs: number; waitMs: number; reason: string }
  | { kind: "notify"; reason: string };

export interface RoutingAttemptRecord {
  step: RoutingStepId;
  summary: string;
  outcome: "tried" | "skipped";
  detail?: string;
}

export interface ActiveRoutingCountdown {
  id: string;
  conversationId: string;
  runId: string;
  prompt: string;
  problem: RoutingProblemKind;
  problemLabel: string;
  reason: string;
  from: RoutingTuple;
  action: Exclude<PlannedRoutingAction, { kind: "notify" }>;
  originalResetAtMs: number | null;
  startedAtMs: number;
  durationMs: number;
  deadlineMs: number;
  pausedRemainingMs: number | null;
  executing: boolean;
  attempts: RoutingAttemptRecord[];
}

export interface SwitchBackRecord {
  conversationId: string;
  original: RoutingTuple;
  current: RoutingTuple;
  switchedAtMs: number;
  originalResetAtMs: number | null;
  readyToReturn: boolean;
  dismissed: boolean;
}

export interface RoutingExhaustedRecord {
  runId: string;
  problemLabel: string;
  reason: string;
  attempts: RoutingAttemptRecord[];
  atMs: number;
}

interface RoutingRuntimeState {
  countdowns: Record<string, ActiveRoutingCountdown>;
  switchBack: Record<string, SwitchBackRecord>;
  exhausted: Record<string, RoutingExhaustedRecord>;
  handledRuns: Record<string, string>;
  /** Tuples already tried during the current failure chain, cleared once a turn succeeds. */
  triedTuples: Record<string, string[]>;
  setCountdown(conversationId: string, countdown: ActiveRoutingCountdown | null): void;
  pauseCountdown(conversationId: string, paused: boolean): void;
  setCountdownExecuting(conversationId: string, executing: boolean): void;
  setSwitchBack(conversationId: string, record: SwitchBackRecord | null): void;
  markSwitchBackReady(conversationId: string): void;
  dismissSwitchBack(conversationId: string): void;
  setExhausted(conversationId: string, record: RoutingExhaustedRecord | null): void;
  markRunHandled(conversationId: string, runId: string): void;
  recordTriedTuple(conversationId: string, tupleKey: string): void;
  clearTriedTuples(conversationId: string): void;
}

export function routingTupleKey(
  tuple: Pick<RoutingTuple, "engine" | "model" | "profileId">,
): string {
  return `${tuple.engine.toLowerCase()}::${(tuple.profileId ?? "__local__").toLowerCase()}::${(tuple.model || "default").toLowerCase()}`;
}

export const useRoutingRuntimeStore = create<RoutingRuntimeState>((set) => ({
  countdowns: {},
  switchBack: {},
  exhausted: {},
  handledRuns: {},
  triedTuples: {},

  setCountdown(conversationId, countdown) {
    set((state) => {
      const next = { ...state.countdowns };
      if (countdown) next[conversationId] = countdown;
      else delete next[conversationId];
      return { countdowns: next };
    });
  },

  pauseCountdown(conversationId, paused) {
    set((state) => {
      const current = state.countdowns[conversationId];
      if (!current || current.executing) return state;
      const now = Date.now();
      if (paused) {
        if (current.pausedRemainingMs !== null) return state;
        const remaining = Math.max(1000, current.deadlineMs - now);
        return {
          countdowns: {
            ...state.countdowns,
            [conversationId]: { ...current, pausedRemainingMs: remaining },
          },
        };
      }
      if (current.pausedRemainingMs === null) return state;
      return {
        countdowns: {
          ...state.countdowns,
          [conversationId]: {
            ...current,
            deadlineMs: now + current.pausedRemainingMs,
            pausedRemainingMs: null,
          },
        },
      };
    });
  },

  setCountdownExecuting(conversationId, executing) {
    set((state) => {
      const current = state.countdowns[conversationId];
      if (!current) return state;
      return {
        countdowns: {
          ...state.countdowns,
          [conversationId]: { ...current, executing },
        },
      };
    });
  },

  setSwitchBack(conversationId, record) {
    set((state) => {
      const next = { ...state.switchBack };
      if (record) next[conversationId] = record;
      else delete next[conversationId];
      return { switchBack: next };
    });
  },

  markSwitchBackReady(conversationId) {
    set((state) => {
      const current = state.switchBack[conversationId];
      if (!current || current.readyToReturn || current.dismissed) return state;
      return {
        switchBack: {
          ...state.switchBack,
          [conversationId]: { ...current, readyToReturn: true },
        },
      };
    });
  },

  dismissSwitchBack(conversationId) {
    set((state) => {
      const current = state.switchBack[conversationId];
      if (!current) return state;
      return {
        switchBack: {
          ...state.switchBack,
          [conversationId]: { ...current, dismissed: true },
        },
      };
    });
  },

  setExhausted(conversationId, record) {
    set((state) => {
      const next = { ...state.exhausted };
      if (record) next[conversationId] = record;
      else delete next[conversationId];
      return { exhausted: next };
    });
  },

  markRunHandled(conversationId, runId) {
    set((state) => ({
      handledRuns: { ...state.handledRuns, [conversationId]: runId },
    }));
  },

  recordTriedTuple(conversationId, tupleKey) {
    set((state) => {
      const existing = state.triedTuples[conversationId] ?? [];
      if (existing.includes(tupleKey)) return state;
      return {
        triedTuples: { ...state.triedTuples, [conversationId]: [...existing, tupleKey] },
      };
    });
  },

  clearTriedTuples(conversationId) {
    set((state) => {
      if (!state.triedTuples[conversationId]?.length) return state;
      const next = { ...state.triedTuples };
      delete next[conversationId];
      return { triedTuples: next };
    });
  },
}));
