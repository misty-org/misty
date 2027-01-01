import { expect, it } from "vitest";
import {
  initialHistoryOptions,
  normalizeHistoryOptions,
  summarizeRunUsage,
  type UsageSample,
} from "./runUsage";

const now = new Date(2026, 11, 15, 17, 45, 30);
const sample: UsageSample = {
  provider: "codex",
  model: "example",
  timestampMs: +now - 1_000,
  input: 100,
  cacheRead: 80,
  cacheWrite: 20,
  output: 40,
  reasoning: 32,
  costUsd: null,
};

it("uses hourly boundaries, omits out-of-window runs and does not add reasoning twice", () => {
  const result = summarizeRunUsage(
    [
      sample,
      { ...sample, timestampMs: +now - 86_400_000 },
      { ...sample, timestampMs: +now - 86_400_001 },
      { ...sample, timestampMs: +now + 1 },
    ],
    { ...initialHistoryOptions, windowDays: 1 },
    now,
  );
  expect(result.periods).toHaveLength(24);
  expect(result.totals).toMatchObject({ totalTokens: 480, records: 2 });
  expect(result.totals.models[0]!.tokens.reasoningTokens).toBe(64);
  expect(
    [...result.byPeriod.values()].map(({ byProvider }) => byProvider.get("codex")!.totalTokens),
  ).toEqual([240, 240]);
  expect(result.missing.size).toBe(2);
  expect(result.priced.size).toBe(0);
});

it("keeps zero-priced runs distinct from unknowns and filters providers before adding their tokens", () => {
  const runs = [sample, { ...sample, costUsd: 0 }, { ...sample, provider: "claude", costUsd: 25 }];
  const result = summarizeRunUsage(
    runs,
    { ...initialHistoryOptions, hiddenProviders: ["claude"] },
    now,
  );
  expect(result.providers).toEqual(["claude", "codex"]);
  expect(result.periods).toHaveLength(30);
  expect(result.totals.models).toMatchObject([
    { unpricedTokens: 240, unpricedRecords: 1, totalTokens: 480, costUsd: 0 },
  ]);
  expect(result.missing.size).toBe(1);
  expect(result.priced.size).toBe(1);
  const show = summarizeRunUsage(runs, initialHistoryOptions, now);
  expect(show.totals.costUsd).toBe(25);
  expect(show.totals.models).toHaveLength(2);
});

it("applies overrides by model, gives blank cache writes the input rate, and restores reported costs", () => {
  const runs = [{ ...sample, costUsd: 9 }];
  const overrides = {
    example: {
      inputCostPerMillionTokens: 2,
      outputCostPerMillionTokens: 4,
      cacheReadCostPerMillionTokens: 0,
    },
  };
  const result = summarizeRunUsage(runs, { ...initialHistoryOptions, overrides }, now);
  expect(result.totals.costUsd).toBeCloseTo((120 * 2 + 40 * 4) / 1_000_000, 9);
  expect(result.totals.costQuality.cacheSavingsUsd).toBeCloseTo(0.00016, 9);
  expect(summarizeRunUsage(runs, initialHistoryOptions, now).totals.costUsd).toBe(9);
});

it("normalizes corrupt preferences and skips invalid prices", () => {
  expect(
    normalizeHistoryOptions({
      metric: "invalid",
      windowDays: 42,
      hiddenProviders: [null, "codex"],
      overrides: {
        bad: { inputCostPerMillionTokens: -5, outputCostPerMillionTokens: 0 },
        valid: { inputCostPerMillionTokens: 2, outputCostPerMillionTokens: 0 },
        invalid: { inputCostPerMillionTokens: "1" },
      },
    }),
  ).toEqual({
    ...initialHistoryOptions,
    hiddenProviders: ["codex"],
    overrides: { valid: { inputCostPerMillionTokens: 2, outputCostPerMillionTokens: 0 } },
  });
});
