import type {
  UsageDashboardModel,
  UsageDashboardOptions,
  UsageDashboardReport,
} from "@misty-ui/shared/usage";
import { invoke } from "@api/native/invoke";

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

export type HistoryOptions = UsageDashboardOptions;
type ModelPrice = HistoryOptions["overrides"][string];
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
  const prices: [string, ModelPrice][] = [];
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

const hourMs = 3_600_000;
const dayOf = (at: Date) =>
  [at.getFullYear(), at.getMonth() + 1, at.getDate()]
    .map((part) => String(part).padStart(2, "0"))
    .join("-");

/** The chart's periods up to `now`, and the one a time falls in: hours for one day, otherwise days. */
function periodsUntil(now: Date, days: number) {
  if (days === 1) {
    const start = now.getTime() - 24 * hourMs;
    const periods = Array.from({ length: 24 }, (_, hour) =>
      new Date(start + hour * hourMs).toISOString(),
    );
    return { periods, periodOf: (at: number) => periods[Math.floor((at - start) / hourMs)] };
  }
  const periods = Array.from({ length: days }, (_, index) =>
    // Noon, so a day with a clock change doesn't slip into the one beside it.
    dayOf(new Date(now.getFullYear(), now.getMonth(), now.getDate() - (days - 1 - index), 12)),
  );
  const shown = new Set(periods);
  return {
    periods,
    periodOf: (at: number) => {
      const day = dayOf(new Date(at));
      return shown.has(day) ? day : undefined;
    },
  };
}

/** A run's cost at the owner's price for its model, or what its CLI reported. Null when unknown. */
function priceRun(run: UsageSample, price: ModelPrice | undefined) {
  if (!price) return { cost: Number.isFinite(run.costUsd) ? run.costUsd : null, cacheSavings: 0 };
  const input = price.inputCostPerMillionTokens;
  const cacheRead = price.cacheReadCostPerMillionTokens ?? input;
  const cacheWrite = price.cacheWriteCostPerMillionTokens ?? input;
  const cost =
    run.input * input +
    run.cacheRead * cacheRead +
    run.cacheWrite * cacheWrite +
    run.output * price.outputCostPerMillionTokens;
  return { cost: cost / 1e6, cacheSavings: (run.cacheRead * (input - cacheRead)) / 1e6 };
}

export function summarizeRunUsage(
  samples: readonly UsageSample[],
  options: HistoryOptions,
  now: Date,
): UsageDashboardReport {
  const { periods, periodOf } = periodsUntil(now, options.windowDays);
  const prices = new Map(
    Object.entries(options.overrides).map(([model, price]) => [model.trim(), price]),
  );
  const runs = samples
    .flatMap((run) => {
      const period = periodOf(run.timestampMs);
      return period ? [{ ...run, period }] : [];
    })
    .sort(
      (a, b) =>
        a.period.localeCompare(b.period) ||
        a.provider.localeCompare(b.provider) ||
        a.model.localeCompare(b.model),
    );
  const byPeriod = new Map<
    string,
    { byProvider: Map<string, { totalTokens: number; costUsd: number }> }
  >();
  const models = new Map<string, UsageDashboardModel>();
  const missing = new Set<string>();
  const priced = new Set<string>();
  const totals = { totalTokens: 0, costUsd: 0, records: 0 };
  let cacheSavingsUsd = 0;

  for (const run of runs) {
    const { provider, period } = run;
    if (options.hiddenProviders.includes(provider)) continue;
    // Reasoning is a part of the output, so it isn't added again.
    const tokens = run.input + run.cacheRead + run.cacheWrite + run.output;
    const { cost, cacheSavings } = priceRun(run, prices.get(run.model.trim()));
    (cost === null ? missing : priced).add(period);
    cacheSavingsUsd += cacheSavings;

    const inPeriod = byPeriod.get(period) ?? { byProvider: new Map() };
    byPeriod.set(period, inPeriod);
    const ofProvider = inPeriod.byProvider.get(provider) ?? { totalTokens: 0, costUsd: 0 };
    inPeriod.byProvider.set(provider, ofProvider);
    const key = `${provider} ${run.model}`;
    const model = models.get(key) ?? {
      model: run.model,
      provider,
      totalTokens: 0,
      costUsd: 0,
      records: 0,
      unpricedRecords: 0,
      unpricedTokens: 0,
      tokens: {
        uncachedInputTokens: 0,
        cachedInputTokens: 0,
        cacheCreationTokens: 0,
        outputTokens: 0,
        reasoningTokens: 0,
      },
    };
    models.set(key, model);
    for (const sum of [totals, ofProvider, model]) {
      sum.totalTokens += tokens;
      sum.costUsd += cost ?? 0;
    }
    totals.records += 1;
    model.records += 1;
    if (cost === null) {
      model.unpricedRecords += 1;
      model.unpricedTokens += tokens;
    }
    model.tokens.uncachedInputTokens += run.input;
    model.tokens.cachedInputTokens += run.cacheRead;
    model.tokens.cacheCreationTokens += run.cacheWrite;
    model.tokens.outputTokens += run.output;
    model.tokens.reasoningTokens += run.reasoning;
  }
  return {
    providers: [...new Set(runs.map((run) => run.provider))].sort(),
    periods,
    byPeriod,
    missing,
    priced,
    totals: {
      ...totals,
      costQuality: { cacheSavingsUsd },
      models: [...models.values()].sort(
        (a, b) => b.costUsd - a.costUsd || b.totalTokens - a.totalTokens,
      ),
    },
  };
}
