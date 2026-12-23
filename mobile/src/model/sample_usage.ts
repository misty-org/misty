import type { ProviderLimits } from "@misty/work/usage/provider_usage";
import type { PackedUsageReport, UsagePeriod, UsageRequests } from "@misty/work/usage/usage_requests";

// Invented limits and usage. Delete this file when the real client lands.

const minutes = (count: number) => Date.now() + count * 60_000;
const limits = (id: ProviderLimits["id"], fields: Partial<ProviderLimits>): ProviderLimits => ({ id, status: "ok", plan: null, windows: [], credits: null, usingOverage: null, fetchedAt: Date.now(), error: null, source: "sample", ...fields });
const known: ProviderLimits[] = [
  limits("claude", {
    plan: "Max",
    windows: [
      { id: "session", kind: "session", label: null, usedPercent: 62, windowSeconds: 5 * 3600, resetsAt: minutes(134) },
      { id: "weekly", kind: "weekly", label: null, usedPercent: 38, windowSeconds: 7 * 86_400, resetsAt: minutes(4_700) },
    ],
  }),
  limits("codex", { plan: "Plus", windows: [{ id: "weekly", kind: "weekly", label: null, usedPercent: 91, windowSeconds: 7 * 86_400, resetsAt: minutes(1_900) }], credits: { hasCredits: true, unlimited: false, balance: "12.40" } }),
  limits("agy", { status: "noData", fetchedAt: null }),
  limits("grok", { status: "signedOut", fetchedAt: null }),
];

function report(days: UsagePeriod): PackedUsageReport {
  const count = days === 1 ? 24 : days;
  const start = new Date();
  const periods = Array.from({ length: count }, (_, index) => {
    const time = new Date(start);
    if (days === 1) time.setHours(time.getHours() - (count - 1 - index), 0, 0, 0);
    else time.setDate(time.getDate() - (count - 1 - index));
    return days === 1 ? time.toISOString() : time.toISOString().slice(0, 10);
  });
  const wave = (index: number, shift: number) => Math.max(0, Math.sin((index + shift) * 1.1) + 1.1) * (days === 1 ? 90_000 : 1_400_000);
  const byPeriod = periods.map((period, index): PackedUsageReport["byPeriod"][number] => {
    const claude = Math.round(wave(index, 0));
    const codex = Math.round(wave(index, 2) * 0.6);
    return [period, [["claude", claude, claude * 0.0000031], ["codex", codex, codex * 0.0000018]]];
  });
  const sum = (id: string) => byPeriod.flatMap(([, rows]) => rows).filter(([each]) => each === id).reduce(([tokens, cost], [, more, price]): [number, number] => [tokens + more, cost + price], [0, 0] as [number, number]);
  const model = (name: string, provider: string, share: number, unpriced = false) => {
    const [tokens, cost] = sum(provider);
    const totalTokens = Math.round(tokens * share);
    const records = Math.max(1, Math.round(count * share * 3));
    return {
      model: name, provider, totalTokens, costUsd: unpriced ? 0 : cost * share, records,
      unpricedRecords: unpriced ? records : 0, unpricedTokens: unpriced ? totalTokens : 0,
      tokens: { uncachedInputTokens: Math.round(totalTokens * 0.14), cachedInputTokens: Math.round(totalTokens * 0.72), cacheCreationTokens: Math.round(totalTokens * 0.06), outputTokens: Math.round(totalTokens * 0.08), reasoningTokens: Math.round(totalTokens * 0.03) },
    };
  };
  const models = [model("sonnet-5-6", "claude", 0.7), model("opus-5-6", "claude", 0.3), model("gpt-main", "codex", 0.8), model("gpt-mini", "codex", 0.2, true)];
  return {
    providers: ["claude", "codex"],
    periods,
    byPeriod,
    missing: [],
    priced: periods,
    totals: {
      totalTokens: models.reduce((total, each) => total + each.totalTokens, 0),
      costUsd: models.reduce((total, each) => total + each.costUsd, 0),
      records: models.reduce((total, each) => total + each.records, 0),
      costQuality: { cacheSavingsUsd: count * 0.42 },
      models,
    },
  };
}
const nothing: PackedUsageReport = { providers: [], periods: [], byPeriod: [], missing: [], priced: [], totals: { totalTokens: 0, costUsd: 0, records: 0, costQuality: { cacheSavingsUsd: 0 }, models: [] } };

export const usageSamples: { [Op in keyof UsageRequests]: (args: UsageRequests[Op]["args"], computer: string) => UsageRequests[Op]["answer"] | Promise<UsageRequests[Op]["answer"]> } = {
  "usage.limits": async ({ refresh, check }) => {
    if (refresh || check) await new Promise((done) => setTimeout(done, 1200));
    const checked = known.find((item) => item.id === check);
    if (checked?.id === "agy") Object.assign(checked, { status: "ok", fetchedAt: Date.now(), windows: [{ id: "day", kind: "other", label: "Daily", usedPercent: 24, windowSeconds: 86_400, resetsAt: minutes(600) }] });
    return { providers: known };
  },
  "usage.history": ({ days }, computer) => ({ report: computer === "mbp" ? report(days) : nothing, truncated: false }),
};
