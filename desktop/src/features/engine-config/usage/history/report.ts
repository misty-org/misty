import { invoke } from "@/native/invoke";
import { UsageAggregator } from "./usage_aggregation";
import { mergeUsage } from "./usage_merge";
import { createOverrideRateTable } from "./usage_pricing";
import { enumerateDays, enumerateHourStarts, makeWindow } from "./usage_window";
import type { UsageModelPriceOverride } from "./usage_types";

export interface UsageSample {
  timestampMs: number;
  provider: string;
  model: string;
  input: number;
  output: number;
  reasoning: number;
  cacheRead: number;
  cacheWrite: number;
  costUsd: number | null;
}
export type HistoryResult = { samples: UsageSample[]; truncated: boolean };
export type HistoryScope = { account: string; profile: string; spaceId: string | null };
/** `everySpace` reads what was used in all of the profile's Spaces, not only this window's. */
export function readRunUsage(scope: HistoryScope, everySpace = false) {
  return invoke<HistoryResult>("agent_run_usage", everySpace ? { ...scope, everySpace } : scope);
}

export interface HistoryOptions {
  metric: "limits" | "tokens" | "cost";
  windowDays: 1 | 7 | 30 | 90;
  hiddenProviders: string[];
  overrides: Record<string, UsageModelPriceOverride>;
}
export const initialHistoryOptions: HistoryOptions = {
  metric: "limits",
  windowDays: 30,
  hiddenProviders: [],
  overrides: {},
};

function validRate(value: unknown) {
  return (
    typeof value === "number" && Number.isFinite(value) && value >= 0 && value <= 1_000_000_000
  );
}

export function normalizeHistoryOptions(raw: unknown): HistoryOptions | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const { metric, windowDays, hiddenProviders, overrides } = raw as Partial<HistoryOptions>;
  const prices: [string, UsageModelPriceOverride][] = [];
  if (overrides && typeof overrides === "object") {
    for (const [key, rate] of Object.entries(overrides)) {
      if (!key || key.length > 160 || !rate || typeof rate !== "object") continue;
      const {
        inputCostPerMillionTokens: input,
        outputCostPerMillionTokens: output,
        cacheReadCostPerMillionTokens: read,
        cacheWriteCostPerMillionTokens: write,
      } = rate;
      if (
        !validRate(input) ||
        !validRate(output) ||
        (read != null && !validRate(read)) ||
        (write != null && !validRate(write))
      )
        continue;
      prices.push([
        key,
        {
          inputCostPerMillionTokens: input,
          outputCostPerMillionTokens: output,
          cacheReadCostPerMillionTokens: read,
          cacheWriteCostPerMillionTokens: write,
        },
      ]);
    }
  }
  return {
    metric: metric === "tokens" || metric === "cost" ? metric : "limits",
    windowDays: windowDays === 1 || windowDays === 7 || windowDays === 90 ? windowDays : 30,
    hiddenProviders: Array.isArray(hiddenProviders)
      ? hiddenProviders.filter((p) => typeof p === "string" && p.length <= 160)
      : [],
    overrides: Object.fromEntries(prices.slice(-250)),
  };
}

export function summarizeRunUsage(
  samples: readonly UsageSample[],
  options: HistoryOptions,
  now: Date,
) {
  const hourly = options.windowDays === 1;
  const window = makeWindow(options.windowDays, now, hourly ? "hour" : "day");
  const times =
    window.sinceTime && window.untilTime
      ? {
          sinceTimeMs: Date.parse(window.sinceTime),
          untilTimeMs: Date.parse(window.untilTime),
        }
      : {};
  const periods =
    window.sinceTime && window.untilTime
      ? enumerateHourStarts(window.sinceTime, window.untilTime)
      : enumerateDays(window.sinceDay, window.untilDay);
  const aggregator = new UsageAggregator({
    ...window,
    ...times,
    // Pricing is local. Only CLI-reported totals or user-supplied prices are authoritative.
    rates: new Map(),
    priceOverrides: createOverrideRateTable(options.overrides),
  });
  for (const [index, row] of samples.entries()) {
    aggregator.add({
      provider: row.provider,
      timestampMs: row.timestampMs,
      model: row.model,
      sessionId: String(index),
      totals: {
        uncachedInputTokens: row.input,
        cachedInputTokens: row.cacheRead,
        cacheCreationTokens: row.cacheWrite,
        outputTokens: row.output,
        reasoningTokens: row.reasoning,
      },
      reportedCostUsd: row.costUsd,
      speed: "standard",
      dedupeKey: null,
    });
  }
  const { buckets } = aggregator.finish();
  const providers = [...new Set(buckets.map((b) => b.provider))].sort();
  const visible = buckets.filter((b) => !options.hiddenProviders.includes(b.provider));
  const totals = mergeUsage(visible);
  const byPeriod = hourly
    ? new Map(totals.hourly.map((t) => [t.hourStart, t]))
    : new Map(totals.daily.map((t) => [t.day, t]));
  const missing = new Set(
    visible.filter((b) => b.unpricedRecords > 0).map((b) => b.hourStart ?? b.day),
  );
  const priced = new Set(
    visible.filter((b) => b.records > b.unpricedRecords).map((b) => b.hourStart ?? b.day),
  );
  return { providers, periods, byPeriod, totals, missing, priced };
}
