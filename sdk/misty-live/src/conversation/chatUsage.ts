import type { TokenUsage } from "@misty/agent-kit/turns/turnItemTypes";
import type { GlobalAiMessage, MessageUsage } from "./conversationTypes";

export interface ChatUsage {
  used?: number;
  window?: number;
  last?: MessageUsage;
  cacheHit?: number;
  totalIn: number;
  totalOut: number;
  costUsd?: number;
  replies: number;
}

const count = (value: number | undefined) => (typeof value === "number" && value > 0 ? value : 0);

export function chatUsage(usages: Array<MessageUsage | undefined>): ChatUsage {
  const summary: ChatUsage = { totalIn: 0, totalOut: 0, replies: 0 };
  for (const usage of usages) {
    if (!usage) continue;
    const input = count(usage.input) + count(usage.cacheRead) + count(usage.cacheWrite);
    const output = count(usage.output);
    if (usage.used === 0) summary.used = undefined;
    if (!input && !output && !usage.used) continue;
    summary.replies += 1;
    summary.totalIn += input;
    summary.totalOut += output;
    if (typeof usage.costUsd === "number" && usage.costUsd >= 0)
      summary.costUsd = (summary.costUsd ?? 0) + usage.costUsd;
    if (usage.used) summary.used = usage.used;
    if (usage.window) summary.window = usage.window;
    if (input || output) {
      summary.last = usage;
      summary.cacheHit = input ? count(usage.cacheRead) / input : undefined;
    }
  }
  return summary;
}

/** What an engine reported a turn used, as its reply keeps it. */
export const messageUsage = (usage: TokenUsage): MessageUsage => ({
  input: usage.inputUncached,
  output: usage.output,
  cacheRead: usage.inputCached,
  cacheWrite: usage.cacheWrite,
  reasoning: usage.reasoning,
  used: usage.contextUsed ?? undefined,
  window: usage.contextWindow ?? undefined,
  costUsd: usage.costUsd ?? undefined,
});

const units = [
  { scale: 1, suffix: "" },
  { scale: 1_000, suffix: "k" },
  { scale: 1_000_000, suffix: "M" },
  { scale: 1_000_000_000, suffix: "B" },
  { scale: 1_000_000_000_000, suffix: "T" },
];
/** From here one decimal would round up to 1000 of the unit. */
const carryAt = 999.95;

/** "96k" or "1.1B". */
export function formatTokens(tokens: number): string {
  let at = units.findLastIndex((unit) => tokens >= unit.scale);
  if (at <= 0) return String(tokens);
  if (tokens / units[at]!.scale >= carryAt && at + 1 < units.length) at += 1;
  const { scale, suffix } = units[at]!;
  return `${Math.round((tokens / scale) * 10) / 10}${suffix}`;
}

export function formatCost(dollars: number): string {
  if (dollars > 0 && dollars < 0.01) return "<$0.01";
  return `$${dollars.toFixed(2)}`;
}

export interface TurnStats {
  finished: number;
  stopped: number;
  lastMs?: number;
  averageMs?: number;
  longestMs?: number;
  lastIn?: number;
  lastOut?: number;
  lastReasoning?: number;
  averageCostUsd?: number;
}

export function turnStats(messages: readonly GlobalAiMessage[]): TurnStats {
  const stats: TurnStats = { finished: 0, stopped: 0 };
  let timed = 0;
  let totalMs = 0;
  let costed = 0;
  let totalCost = 0;
  for (const message of messages) {
    if (message.role !== "assistant") continue;
    if (message.state === "failed" || message.state === "canceled") stats.stopped += 1;
    else if (message.state === "completed" || message.state === undefined) stats.finished += 1;
    else continue;
    if (message.durationMs && message.durationMs > 0) {
      timed += 1;
      totalMs += message.durationMs;
      stats.lastMs = message.durationMs;
      stats.longestMs = Math.max(stats.longestMs ?? 0, message.durationMs);
    }
    const usage = message.usage;
    if (usage) {
      const input = count(usage.input) + count(usage.cacheRead) + count(usage.cacheWrite);
      const output = count(usage.output);
      if (input || output) {
        stats.lastIn = input;
        stats.lastOut = output;
        stats.lastReasoning = count(usage.reasoning) || undefined;
      }
      if (typeof usage.costUsd === "number" && usage.costUsd >= 0) {
        costed += 1;
        totalCost += usage.costUsd;
      }
    }
  }
  if (timed) stats.averageMs = totalMs / timed;
  if (costed) stats.averageCostUsd = totalCost / costed;
  return stats;
}

export type UsageFact = { id: string; label: string; value: string };

/** What a conversation used, a line for each thing that was reported. */
export function usageFacts(usage: ChatUsage): UsageFact[] {
  const facts: UsageFact[] = [];
  if (usage.replies && (usage.totalIn || usage.totalOut))
    facts.push({
      id: "tokens",
      label: "Tokens",
      value: `${formatTokens(usage.totalIn)} in, ${formatTokens(usage.totalOut)} out`,
    });
  if (usage.costUsd !== undefined)
    facts.push({ id: "cost", label: "Cost", value: formatCost(usage.costUsd) });
  if (usage.cacheHit !== undefined)
    facts.push({ id: "cache", label: "Cache", value: `${Math.round(usage.cacheHit * 100)}%` });
  return facts;
}

/** How a conversation's turns went. */
export function turnFacts(stats: TurnStats, took: (ms: number) => string): UsageFact[] {
  const turns = stats.finished + stats.stopped;
  if (!turns) return [];
  const facts: UsageFact[] = [
    {
      id: "replies",
      label: "Replies",
      value: stats.stopped
        ? `${stats.finished} finished, ${stats.stopped} stopped`
        : String(stats.finished),
    },
  ];
  if (stats.lastMs) facts.push({ id: "last", label: "Last", value: took(stats.lastMs) });
  if (stats.averageMs)
    facts.push({ id: "average", label: "Average", value: took(stats.averageMs) });
  if (stats.longestMs && turns > 1)
    facts.push({ id: "longest", label: "Longest", value: took(stats.longestMs) });
  if (stats.lastIn !== undefined)
    facts.push({
      id: "last-tokens",
      label: "Tokens",
      value: `Last turn: ${formatTokens(stats.lastIn)} in, ${formatTokens(stats.lastOut ?? 0)} out`,
    });
  if (stats.lastReasoning)
    facts.push({ id: "reasoning", label: "Reasoning", value: formatTokens(stats.lastReasoning) });
  if (stats.averageCostUsd !== undefined)
    facts.push({
      id: "turn-cost",
      label: "Cost",
      value: `${formatCost(stats.averageCostUsd)} per turn`,
    });
  return facts;
}
