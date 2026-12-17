// Adapted from T3 Code, revision 3230a8a3. Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
export type UsageProviderKind = string;
export type UsageDay = string;
export type UsageResolution = "day" | "hour";
export type UsageModelSelector = { provider?: string; model: string };
export type UsageModelFilter = {
  include?: readonly UsageModelSelector[];
  exclude?: readonly UsageModelSelector[];
};
export type UsageModelPriceOverride = {
  inputCostPerMillionTokens: number;
  outputCostPerMillionTokens: number;
  cacheReadCostPerMillionTokens?: number;
  cacheWriteCostPerMillionTokens?: number;
};
export type UsageCostSource = "unpriced" | "providerReported" | "modelPriced";
export type UsageTokenTotals = {
  uncachedInputTokens: number;
  cachedInputTokens: number;
  cacheCreationTokens: number;
  outputTokens: number;
  reasoningTokens: number;
};
export type UsageCategoryCost = {
  input: number;
  cacheRead: number;
  cacheWrite: number;
  output: number;
};
export type UsageBucket = {
  day: string;
  hourStart?: string;
  provider: string;
  model: string;
  sourcePath?: string;
  totals: UsageTokenTotals;
  costUsd: number;
  cacheSavingsUsd: number;
  categoryCostUsd?: UsageCategoryCost;
  fastCostUsd?: number;
  ultrafastCostUsd?: number;
  speedPremiumUsd?: number;
  costSource: UsageCostSource;
  records: number;
  unpricedRecords: number;
  unpricedTokens: number;
  sessions: number;
};
export type UsageSpeed = "standard" | "fast" | "ultrafast";

export interface UsageRecord {
  readonly provider: UsageProviderKind;
  readonly timestampMs: number;
  readonly model: string;
  readonly rateModel?: string;
  readonly sessionId: string;
  readonly totals: UsageTokenTotals;
  /** The part of `totals.cacheCreationTokens` written with a 1-hour TTL. */
  readonly cacheCreation1hTokens?: number;
  readonly reportedCostUsd: number | null;
  readonly speed: UsageSpeed;
  /** Number of underlying model requests summed into a turn summary when > 1. */
  readonly modelCalls?: number;
  readonly unresolvedServiceTierTurnId?: string;
  readonly dedupeKey: string | null;
}

export const EMPTY_TOTALS: UsageTokenTotals = {
  uncachedInputTokens: 0,
  cachedInputTokens: 0,
  cacheCreationTokens: 0,
  outputTokens: 0,
  reasoningTokens: 0,
};
