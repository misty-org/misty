// Adapted from T3 Code, revision 3230a8a3. Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import type {
  UsageCategoryCost,
  UsageCostSource,
  UsageModelPriceOverride,
  UsageTokenTotals,
} from "./usage_types";

import type { UsageRecord, UsageSpeed } from "./usage_types";

export interface TokenRates {
  readonly inputCostPerToken: number;
  readonly outputCostPerToken: number;
  readonly cacheReadCostPerToken: number;
  readonly cacheCreationCostPerToken: number;
  /** Cache writes with a 1-hour TTL; the 5-minute rate when unpublished. */
  readonly cacheCreation1hCostPerToken: number;
}

interface SpeedRates extends TokenRates {
  readonly fast: TokenRates | null;
  readonly ultrafast: TokenRates | null;
}

/** A request whose prompt exceeds `thresholdTokens` bills every token at this tier. */
interface ContextTier {
  readonly thresholdTokens: number;
  readonly rate: SpeedRates;
}

/** Omits LiteLLM's flex and batches variants, which transcripts do not record. */
export interface ModelRate extends SpeedRates {
  /** Sorted by descending threshold. */
  readonly contextTiers: readonly ContextTier[];
}

export type RateTable = ReadonlyMap<string, ModelRate>;

export function createOverrideRateTable(
  overrides: Readonly<Record<string, UsageModelPriceOverride>>,
): RateTable {
  return new Map(
    Object.entries(overrides).map(([model, prices]) => {
      const cacheCreationCostPerToken =
        (prices.cacheWriteCostPerMillionTokens ?? prices.inputCostPerMillionTokens) / 1_000_000;
      return [
        model.trim(),
        {
          inputCostPerToken: prices.inputCostPerMillionTokens / 1_000_000,
          outputCostPerToken: prices.outputCostPerMillionTokens / 1_000_000,
          cacheReadCostPerToken:
            (prices.cacheReadCostPerMillionTokens ?? prices.inputCostPerMillionTokens) / 1_000_000,
          cacheCreationCostPerToken,
          cacheCreation1hCostPerToken: cacheCreationCostPerToken,
          fast: null,
          ultrafast: null,
          contextTiers: [],
        },
      ];
    }),
  );
}

function promptTokens(totals: UsageTokenTotals): number {
  return totals.uncachedInputTokens + totals.cachedInputTokens + totals.cacheCreationTokens;
}

// A tier without the requested speed keeps the base tier's rate for that speed.
function ratesAt(
  rate: ModelRate,
  speed: UsageSpeed,
  totals: UsageTokenTotals,
  modelCalls?: number,
): TokenRates {
  // Tiers apply per request; a multi-call turn sums its calls, so compare the average.
  const prompt = promptTokens(totals) / Math.max(1, modelCalls ?? 1);
  const tier = rate.contextTiers.find((tier) => prompt > tier.thresholdTokens)?.rate;
  if (speed === "standard") return tier ?? rate;
  return tier?.[speed] ?? rate[speed] ?? tier ?? rate;
}

function normalizeRateKey(model: string): string {
  return model.trim().toLowerCase();
}

function bareModelName(key: string): string {
  const slash = key.lastIndexOf("/");
  return slash === -1 ? key : key.slice(slash + 1);
}

// Price Claude's bracketed context variants at the base tier, the only name the rate table knows.
function stripVariantSuffix(key: string): string {
  const bracket = key.indexOf("[");
  return bracket === -1 ? key : key.slice(0, bracket);
}

// Synthetic messages are unbilled; bare family names are generation-ambiguous and remain unpriced.
const UNPRICEABLE_MODELS = new Set([
  "<synthetic>",
  "synthetic",
  "opus",
  "sonnet",
  "haiku",
  "fable",
]);

// Immutable tables permit caching rates across twice-per-record pricing lookups.
const resolvedRates = new WeakMap<RateTable, Map<string, ModelRate | null>>();

export function lookupRate(table: RateTable, model: string): ModelRate | null {
  let resolved = resolvedRates.get(table);
  if (resolved === undefined) {
    resolved = new Map();
    resolvedRates.set(table, resolved);
  }
  let rate = resolved.get(model);
  if (rate === undefined) {
    rate = resolveRate(table, model);
    resolved.set(model, rate);
  }
  return rate;
}

function resolveRate(table: RateTable, model: string): ModelRate | null {
  const key = stripVariantSuffix(normalizeRateKey(model));
  const bareName = bareModelName(key);
  if (bareName.length === 0 || UNPRICEABLE_MODELS.has(bareName)) return null;
  return table.get(key) ?? null;
}

export type PricedRecord = Pick<
  UsageRecord,
  | "model"
  | "rateModel"
  | "totals"
  | "cacheCreation1hTokens"
  | "speed"
  | "modelCalls"
  | "reportedCostUsd"
>;

function recordRate(table: RateTable, record: PricedRecord): ModelRate | null {
  const rate = record.rateModel === undefined ? null : lookupRate(table, record.rateModel);
  return rate ?? lookupRate(table, record.model);
}

export interface PricedUsage {
  readonly costUsd: number;
  readonly costSource: UsageCostSource;
  readonly categoryCostUsd: UsageCategoryCost | null;
  readonly speedPremiumUsd: number;
}

export interface PricedUsageWithSavings extends PricedUsage {
  readonly cacheSavingsUsd: number;
}

function costByCategory(record: PricedRecord, rates: TokenRates): UsageCategoryCost {
  const { totals } = record;
  const oneHour = Math.min(record.cacheCreation1hTokens ?? 0, totals.cacheCreationTokens);
  return {
    input: totals.uncachedInputTokens * rates.inputCostPerToken,
    cacheRead: totals.cachedInputTokens * rates.cacheReadCostPerToken,
    cacheWrite:
      (totals.cacheCreationTokens - oneHour) * rates.cacheCreationCostPerToken +
      oneHour * rates.cacheCreation1hCostPerToken,
    output: totals.outputTokens * rates.outputCostPerToken,
  };
}

function sumCategories(cost: UsageCategoryCost): number {
  return cost.input + cost.cacheRead + cost.cacheWrite + cost.output;
}

/** Single-pass pricing and cache-savings calculation to avoid repeating rate resolution per record. */
export function priceUsageWithCacheSavings(
  table: RateTable,
  record: PricedRecord,
  overrides?: RateTable,
): PricedUsageWithSavings {
  const { model, totals, reportedCostUsd } = record;
  const override = overrides?.get(model.trim());
  const reported =
    override === undefined && reportedCostUsd !== null && Number.isFinite(reportedCostUsd)
      ? reportedCostUsd
      : null;
  const unsplit = (
    costUsd: number,
    costSource: UsageCostSource,
    savings: number,
  ): PricedUsageWithSavings => ({
    costUsd,
    costSource,
    categoryCostUsd: null,
    speedPremiumUsd: 0,
    cacheSavingsUsd: savings,
  });
  const rate = override ?? recordRate(table, record);
  if (rate === null) {
    return reported === null ? unsplit(0, "unpriced", 0) : unsplit(reported, "providerReported", 0);
  }

  const effectiveRates = ratesAt(rate, record.speed, totals, record.modelCalls);
  const savings =
    totals.cachedInputTokens *
    (effectiveRates.inputCostPerToken - effectiveRates.cacheReadCostPerToken);
  const listCost = costByCategory(record, effectiveRates);
  const listCostUsd = sumCategories(listCost);
  if (reported !== null && listCostUsd <= 0) return unsplit(reported, "providerReported", savings);
  const premiumUsd =
    record.speed === "standard"
      ? 0
      : listCostUsd -
        sumCategories(costByCategory(record, ratesAt(rate, "standard", totals, record.modelCalls)));
  const scale = reported === null ? 1 : reported / listCostUsd;
  return {
    costUsd: reported ?? listCostUsd,
    costSource: reported === null ? "modelPriced" : "providerReported",
    categoryCostUsd: {
      input: listCost.input * scale,
      cacheRead: listCost.cacheRead * scale,
      cacheWrite: listCost.cacheWrite * scale,
      output: listCost.output * scale,
    },
    speedPremiumUsd: premiumUsd * scale,
    cacheSavingsUsd: savings,
  };
}

export function cacheSavingsUsd(
  table: RateTable,
  record: PricedRecord,
  overrides?: RateTable,
): number {
  const rate = overrides?.get(record.model.trim()) ?? recordRate(table, record);
  if (rate === null) return 0;
  const rates = ratesAt(rate, record.speed, record.totals, record.modelCalls);
  return record.totals.cachedInputTokens * (rates.inputCostPerToken - rates.cacheReadCostPerToken);
}
