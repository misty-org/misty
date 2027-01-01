import { create } from "zustand";
import { createDeviceSetting } from "@shared/lib/deviceSetting";
import {
  DEFAULT_MAX_LIMIT_WAIT_MS,
  MAX_LIMIT_WAIT_MS,
  MIN_AUTO_WAIT_CAP_MS,
  clampWaitDurationMs,
} from "./limitWaitStore";

export type RoutingStepId =
  | "another_account"
  | "next_tier_model"
  | "wait_for_reset"
  | "notify_and_stop";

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

const DEFAULT_ROUTING_COUNTDOWN_SECONDS = 15;

/** One default model: engine, pattern, name and the effort it starts with. */
const pattern = (
  id: string,
  engine: string,
  model: string,
  label: string,
  effort: string,
): RoutingTierEntry => ({ id, engine, model, kind: "pattern", effort, label });

const DEFAULT_TIERS: RoutingTier[] = [
  {
    id: "flagship",
    name: "Flagship",
    entries: [
      pattern("flagship-claude-opus", "claude", "*opus*", "Claude Opus", "high"),
      pattern("flagship-codex-gpt5", "codex", "*gpt-5*", "Codex GPT-5", "high"),
      pattern("flagship-agy-pro", "agy", "*pro*", "Antigravity Pro", "high"),
      pattern("flagship-grok-4", "grok", "*grok-4*", "Grok 4", "high"),
    ],
  },
  {
    id: "balanced",
    name: "Balanced",
    entries: [
      pattern("balanced-claude-sonnet", "claude", "*sonnet*", "Claude Sonnet", "medium"),
      pattern("balanced-codex", "codex", "*codex*", "Codex", "medium"),
      pattern("balanced-agy-flash", "agy", "*flash*", "Antigravity Flash", "medium"),
      pattern("balanced-grok-3", "grok", "*grok-3*", "Grok 3", "medium"),
    ],
  },
  {
    id: "fast",
    name: "Fast",
    entries: [
      pattern("fast-claude-haiku", "claude", "*haiku*", "Claude Haiku", "low"),
      pattern("fast-codex-mini", "codex", "*mini*", "Codex Mini", "low"),
      pattern("fast-gemini", "gemini", "*", "Gemini CLI", ""),
    ],
  },
];

const DEFAULT_STEPS: RoutingStepConfig[] = [
  { id: "another_account", enabled: true },
  { id: "next_tier_model", enabled: true },
  { id: "wait_for_reset", enabled: true },
  { id: "notify_and_stop", enabled: true },
];

const DEFAULT_MODEL_ROUTING_CONFIG: ModelRoutingConfig = {
  version: 1,
  enabled: true,
  tiers: DEFAULT_TIERS,
  fallbackTierId: "flagship",
  steps: DEFAULT_STEPS,
  maxWaitMs: DEFAULT_MAX_LIMIT_WAIT_MS,
  countdownSeconds: DEFAULT_ROUTING_COUNTDOWN_SECONDS,
  switchBack: "ask",
};

const makeId = (prefix: string) => `${prefix}-${crypto.randomUUID().slice(0, 8)}`;

const recordOf = (raw: unknown): Record<string, unknown> | undefined =>
  raw && typeof raw === "object" && !Array.isArray(raw)
    ? (raw as Record<string, unknown>)
    : undefined;
const textOf = (raw: unknown): string => (typeof raw === "string" ? raw.trim() : "");

function normalizeEntry(raw: unknown): RoutingTierEntry | undefined {
  const item = recordOf(raw);
  const engine = textOf(item?.engine).toLowerCase();
  const model = textOf(item?.model);
  if (!item || !engine || !model) return undefined;
  const isPattern = item.kind === "pattern" || (item.kind !== "model" && model.includes("*"));
  return {
    id: textOf(item.id) || makeId("entry"),
    engine,
    model,
    kind: isPattern ? "pattern" : "model",
    effort: textOf(item.effort),
    label: textOf(item.label) || undefined,
  };
}

function normalizeTier(raw: unknown): RoutingTier | undefined {
  const item = recordOf(raw);
  const name = textOf(item?.name);
  if (!item || !name) return undefined;
  return {
    id: textOf(item.id) || makeId("tier"),
    name,
    entries: Array.isArray(item.entries)
      ? item.entries.flatMap((entry) => normalizeEntry(entry) ?? [])
      : [],
  };
}

/** Every step once, in the saved order, with "Notify me and stop" always on and last. */
function normalizeSteps(raw: unknown): RoutingStepConfig[] {
  const steps = new Map<RoutingStepId, RoutingStepConfig>();
  for (const value of Array.isArray(raw) ? raw : []) {
    const item = recordOf(value);
    const known = DEFAULT_STEPS.find((step) => step.id === item?.id);
    if (known && !steps.has(known.id))
      steps.set(known.id, { id: known.id, enabled: item!.enabled !== false });
  }
  for (const step of DEFAULT_STEPS) if (!steps.has(step.id)) steps.set(step.id, step);
  steps.delete("notify_and_stop");
  return [...steps.values(), { id: "notify_and_stop", enabled: true }];
}

const numberWithin = (raw: unknown, min: number, max: number, fallback: number) =>
  typeof raw === "number" && Number.isFinite(raw) ? Math.max(min, Math.min(max, raw)) : fallback;

function normalizeConfig(raw: unknown): ModelRoutingConfig {
  const source = recordOf(raw);
  if (!source) return DEFAULT_MODEL_ROUTING_CONFIG;
  const tiers = Array.isArray(source.tiers)
    ? source.tiers.flatMap((tier) => normalizeTier(tier) ?? [])
    : DEFAULT_TIERS;
  const fallback = tiers.find((tier) => tier.id === source.fallbackTierId) ?? tiers[0];
  return {
    version: 1,
    enabled: source.enabled !== false,
    tiers,
    fallbackTierId: source.fallbackTierId === null ? null : (fallback?.id ?? null),
    steps: normalizeSteps(source.steps),
    maxWaitMs: numberWithin(
      source.maxWaitMs,
      MIN_AUTO_WAIT_CAP_MS,
      MAX_LIMIT_WAIT_MS,
      DEFAULT_MAX_LIMIT_WAIT_MS,
    ),
    countdownSeconds: Math.round(
      numberWithin(source.countdownSeconds, 5, 60, DEFAULT_ROUTING_COUNTDOWN_SECONDS),
    ),
    switchBack:
      source.switchBack === "auto" || source.switchBack === "stay" ? source.switchBack : "ask",
  };
}

const useModelRoutingSetting = createDeviceSetting<ModelRoutingConfig>({
  scope: "shell.model-routing.v1",
  defaults: DEFAULT_MODEL_ROUTING_CONFIG,
  normalize: normalizeConfig,
});

export function useModelRoutingConfig(): { config: ModelRoutingConfig; loaded: boolean } {
  const value = useModelRoutingSetting((state) => state.value);
  const loaded = useModelRoutingSetting((state) => state.loaded);
  return { config: value, loaded };
}

const change = (next: (current: ModelRoutingConfig) => Partial<ModelRoutingConfig>) =>
  useModelRoutingSetting.getState().set((current) => ({ ...current, ...next(current) }));

const changeTier = (tierId: string, next: (tier: RoutingTier) => Partial<RoutingTier>) =>
  change(({ tiers }) => ({
    tiers: tiers.map((tier) => (tier.id === tierId ? { ...tier, ...next(tier) } : tier)),
  }));

/** The same items in the order of `ids`; what `ids` leaves out keeps its place at the end. */
function inOrder<T extends { id: string }>(items: readonly T[], ids: readonly string[]): T[] {
  const picked = [...new Set(ids)].flatMap((id) => items.find((item) => item.id === id) ?? []);
  return [...picked, ...items.filter((item) => !picked.includes(item))];
}

/** Puts a removed item back where it was, unless it is there already. */
function putBack<T extends { id: string }>(items: readonly T[], item: T, index: number): T[] {
  return items.some((existing) => existing.id === item.id)
    ? [...items]
    : items.toSpliced(index, 0, item);
}

export const setModelRoutingEnabled = (enabled: boolean) => change(() => ({ enabled }));

export const setFallbackTierId = (tierId: string | null) =>
  change(({ tiers }) => ({
    fallbackTierId: tiers.find((tier) => tier.id === tierId)?.id ?? null,
  }));

export const setMaxWaitMs = (ms: number) =>
  change(() => ({ maxWaitMs: clampWaitDurationMs(ms) }));

export const setSwitchBackPolicy = (switchBack: SwitchBackPolicy) => change(() => ({ switchBack }));

export function toggleRoutingStep(stepId: RoutingStepId, enabled: boolean): void {
  if (stepId === "notify_and_stop") return;
  change(({ steps }) => ({
    steps: steps.map((step) => (step.id === stepId ? { ...step, enabled } : step)),
  }));
}

/** Takes the ids of the steps that can move; "Notify me and stop" stays last. */
export const reorderRoutingSteps = (order: readonly RoutingStepId[]) =>
  change(({ steps }) => ({ steps: inOrder(steps, order) }));

export const addRoutingTier = (name: string) =>
  change(({ tiers }) => ({ tiers: [...tiers, { id: makeId("tier"), name, entries: [] }] }));

export const renameRoutingTier = (tierId: string, name: string) =>
  changeTier(tierId, () => ({ name }));

export function deleteRoutingTier(tierId: string): { deleted: RoutingTier; index: number } | null {
  const { tiers } = useModelRoutingSetting.getState().value;
  const index = tiers.findIndex((tier) => tier.id === tierId);
  const deleted = tiers[index];
  if (!deleted) return null;
  change((current) => {
    const left = current.tiers.filter((tier) => tier.id !== tierId);
    return {
      tiers: left,
      fallbackTierId:
        current.fallbackTierId === tierId ? (left[0]?.id ?? null) : current.fallbackTierId,
    };
  });
  return { deleted, index };
}

export const restoreRoutingTier = (tier: RoutingTier, index: number) =>
  change(({ tiers }) => ({ tiers: putBack(tiers, tier, index) }));

export function moveRoutingTier(tierId: string, direction: "up" | "down"): void {
  change(({ tiers }) => {
    const from = tiers.findIndex((tier) => tier.id === tierId);
    const to = direction === "up" ? from - 1 : from + 1;
    const tier = tiers[from];
    if (!tier || to < 0 || to >= tiers.length) return {};
    return { tiers: tiers.toSpliced(from, 1).toSpliced(to, 0, tier) };
  });
}

export const addTierEntry = (tierId: string, entry: Omit<RoutingTierEntry, "id">) =>
  changeTier(tierId, ({ entries }) => ({
    entries: [...entries, { ...entry, id: makeId("entry") }],
  }));

export function removeTierEntry(
  tierId: string,
  entryId: string,
): { entry: RoutingTierEntry; index: number } | null {
  const { tiers } = useModelRoutingSetting.getState().value;
  const entries = tiers.find((tier) => tier.id === tierId)?.entries ?? [];
  const index = entries.findIndex((entry) => entry.id === entryId);
  const entry = entries[index];
  if (!entry) return null;
  changeTier(tierId, (tier) => ({ entries: tier.entries.filter((item) => item.id !== entryId) }));
  return { entry, index };
}

export const restoreTierEntry = (tierId: string, entry: RoutingTierEntry, index: number) =>
  changeTier(tierId, ({ entries }) => ({ entries: putBack(entries, entry, index) }));

export const reorderTierEntries = (tierId: string, order: readonly string[]) =>
  changeTier(tierId, ({ entries }) => ({ entries: inOrder(entries, order) }));

/** The original tiers and steps, with automatic routing turned off. */
export const resetModelRoutingConfig = () =>
  change(() => ({ ...DEFAULT_MODEL_ROUTING_CONFIG, enabled: false }));

/* What routing is doing in each chat right now. Kept in memory only. */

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
  | { kind: "switch_model"; target: RoutingTuple; tierName: string; reason: string }
  | { kind: "wait"; resetAtMs: number; reason: string }
  | { kind: "notify"; reason: string };

export interface RoutingAttemptRecord {
  step: RoutingStepId;
  summary: string;
  outcome: "tried" | "skipped";
  detail?: string;
}

export interface ActiveRoutingCountdown {
  runId: string;
  prompt: string;
  problem: RoutingProblemKind;
  problemLabel: string;
  reason: string;
  from: RoutingTuple;
  action: Exclude<PlannedRoutingAction, { kind: "notify" }>;
  originalResetAtMs: number | null;
  durationMs: number;
  deadlineMs: number;
  pausedRemainingMs: number | null;
  executing: boolean;
}

export interface SwitchBackRecord {
  original: RoutingTuple;
  current: RoutingTuple;
  switchedAtMs: number;
  originalResetAtMs: number | null;
  readyToReturn: boolean;
  dismissed: boolean;
}

export interface RoutingExhaustedRecord {
  runId: string;
  attempts: RoutingAttemptRecord[];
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
  /** The countdown is over and its switch or wait is being carried out. */
  startCountdownAction(conversationId: string): void;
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

/** The map with one chat's entry replaced, or taken out when it is null. */
function withEntry<T>(map: Record<string, T>, id: string, entry: T | null): Record<string, T> {
  const { [id]: _previous, ...rest } = map;
  return entry === null ? rest : { ...rest, [id]: entry };
}

export const useRoutingRuntimeStore = create<RoutingRuntimeState>((set) => ({
  countdowns: {},
  switchBack: {},
  exhausted: {},
  handledRuns: {},
  triedTuples: {},

  setCountdown(id, countdown) {
    set((state) => ({ countdowns: withEntry(state.countdowns, id, countdown) }));
  },

  pauseCountdown(id, paused) {
    set((state) => {
      const current = state.countdowns[id];
      if (!current || current.executing || paused === (current.pausedRemainingMs !== null))
        return state;
      const now = Date.now();
      const next: ActiveRoutingCountdown =
        current.pausedRemainingMs === null
          ? { ...current, pausedRemainingMs: Math.max(1000, current.deadlineMs - now) }
          : {
              ...current,
              deadlineMs: now + current.pausedRemainingMs,
              pausedRemainingMs: null,
            };
      return { countdowns: withEntry(state.countdowns, id, next) };
    });
  },

  startCountdownAction(id) {
    set((state) => {
      const current = state.countdowns[id];
      if (!current) return state;
      return { countdowns: withEntry(state.countdowns, id, { ...current, executing: true }) };
    });
  },

  setSwitchBack(id, record) {
    set((state) => ({ switchBack: withEntry(state.switchBack, id, record) }));
  },

  markSwitchBackReady(id) {
    set((state) => {
      const current = state.switchBack[id];
      if (!current || current.readyToReturn || current.dismissed) return state;
      return { switchBack: withEntry(state.switchBack, id, { ...current, readyToReturn: true }) };
    });
  },

  dismissSwitchBack(id) {
    set((state) => {
      const current = state.switchBack[id];
      if (!current) return state;
      return { switchBack: withEntry(state.switchBack, id, { ...current, dismissed: true }) };
    });
  },

  setExhausted(id, record) {
    set((state) => ({ exhausted: withEntry(state.exhausted, id, record) }));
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
      return { triedTuples: withEntry(state.triedTuples, conversationId, null) };
    });
  },
}));
