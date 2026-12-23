import { expect, it } from "vitest";
import {
  chatUsage,
  formatCost,
  formatTokens,
  messageUsage,
  turnFacts,
  usageFacts,
} from "./chat_usage";

it("adds up a chat's replies and keeps the latest one's context", () => {
  const usage = chatUsage([
    { input: 100, cacheRead: 900, output: 50, used: 1050, window: 200_000, costUsd: 0.02 },
    undefined,
    { input: 20, cacheRead: 1000, cacheWrite: 80, output: 30, reasoning: 10, used: 1130 },
  ]);
  expect(usage).toMatchObject({
    replies: 2,
    totalIn: 2100,
    totalOut: 80,
    used: 1130,
    window: 200_000,
    costUsd: 0.02,
  });
  expect(usage.last?.reasoning).toBe(10);
  expect(usage.cacheHit).toBeCloseTo(1000 / 1100);
});

it("has no cost when no reply reported one", () => {
  expect(chatUsage([{ input: 5, output: 5 }]).costUsd).toBeUndefined();
  expect(formatCost(0.004)).toBe("<$0.01");
  expect(formatCost(1.236)).toBe("$1.24");
});

it("clears the context count after a compaction that reported none", () => {
  const usage = chatUsage([
    { input: 580, cacheRead: 5504, output: 165, used: 6249, window: 200_000 },
    { input: 580, cacheRead: 5504, output: 165, used: 0, window: 200_000 },
  ]);
  expect(usage.used).toBeUndefined();
  expect(usage.totalIn).toBe(12_168);
  expect(chatUsage([{ used: 6249 }, { used: 0 }, { input: 9, output: 1, used: 10 }]).used).toBe(10);
});

it("formats tokens without printing 1000 of a unit", () => {
  expect(formatTokens(314)).toBe("314");
  expect(formatTokens(96_000)).toBe("96k");
  expect(formatTokens(482_800)).toBe("482.8k");
  expect(formatTokens(999_999)).toBe("1M");
  expect(formatTokens(1_111_253_443)).toBe("1.1B");
});

it("says only what was reported", () => {
  const context = messageUsage({
    inputUncached: 0,
    inputCached: 0,
    cacheWrite: 0,
    output: 0,
    reasoning: 0,
    total: 0,
    contextUsed: 9000,
    contextWindow: 200_000,
  });
  expect(chatUsage([context])).toMatchObject({ used: 9000, window: 200_000 });
  expect(usageFacts(chatUsage([context]))).toEqual([]);
  expect(turnFacts({ finished: 0, stopped: 0 }, String)).toEqual([]);
  expect(turnFacts({ finished: 2, stopped: 1, lastMs: 5 }, (ms) => `${ms}ms`)).toEqual([
    { id: "replies", label: "Replies", value: "2 finished, 1 stopped" },
    { id: "last", label: "Last", value: "5ms" },
  ]);
});
