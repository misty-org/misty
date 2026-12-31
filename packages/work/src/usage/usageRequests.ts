import type { UsageDashboardReport } from "@misty-ui/shared/usage";
import type { CheckableProvider, ProviderLimits } from "./providerUsage";

export type UsagePeriod = 1 | 7 | 30 | 90;
export const usagePeriods: readonly { value: `${UsagePeriod}`; label: string }[] = [
  { value: "1", label: "24h" },
  { value: "7", label: "7d" },
  { value: "30", label: "30d" },
  { value: "90", label: "90d" },
];

/** A usage report without the maps and sets that a message can't carry. */
export type PackedUsageReport = Omit<UsageDashboardReport, "byPeriod" | "missing" | "priced"> & {
  byPeriod: [period: string, providers: [id: string, tokens: number, cost: number][]][];
  missing: string[];
  priced: string[];
};

export function packReport(report: UsageDashboardReport): PackedUsageReport {
  const { providers, periods, byPeriod, missing, priced, totals } = report;
  const { totalTokens, costUsd, records, costQuality } = totals;
  return {
    providers,
    periods,
    byPeriod: [...byPeriod].map(([period, { byProvider }]) => [
      period,
      [...byProvider].map(([id, sums]) => [id, sums.totalTokens, sums.costUsd]),
    ]),
    missing: [...missing],
    priced: [...priced],
    totals: {
      totalTokens,
      costUsd,
      records,
      costQuality: { cacheSavingsUsd: costQuality.cacheSavingsUsd },
      models: totals.models.map((model) => ({
        model: model.model,
        provider: model.provider,
        totalTokens: model.totalTokens,
        costUsd: model.costUsd,
        records: model.records,
        unpricedRecords: model.unpricedRecords,
        unpricedTokens: model.unpricedTokens,
        tokens: model.tokens,
      })),
    },
  };
}

export const unpackReport = (packed: PackedUsageReport): UsageDashboardReport => ({
  ...packed,
  byPeriod: new Map(
    packed.byPeriod.map(([period, providers]) => [
      period,
      {
        byProvider: new Map(
          providers.map(([id, totalTokens, costUsd]) => [id, { totalTokens, costUsd }]),
        ),
      },
    ]),
  ),
  missing: new Set(packed.missing),
  priced: new Set(packed.priced),
});

/** What another device can ask about the agents' limits on a computer, and what its runs used. */
export interface UsageRequests {
  "usage.limits": {
    args: {
      /** Asks the providers again instead of showing what was read last. */
      refresh?: boolean;
      /** Starts this CLI to ask it, which its owner agreed to. */
      check?: CheckableProvider;
    };
    answer: { providers: ProviderLimits[] };
  };
  "usage.history": {
    args: { days: UsagePeriod };
    answer: { report: PackedUsageReport; truncated: boolean };
  };
}
