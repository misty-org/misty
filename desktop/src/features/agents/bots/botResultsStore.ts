/**
 * Persisted Bot Results Dashboard configuration (custom computed metrics, tabs, and optional manual defect/review logs)
 * shared by BotResultsDashboard and AgentProposalAndSecretCards.
 */

export interface BotOutcomeEntry {
  id: string;
  botId: string;
  delivered: number;
  revisions: number;
  defects: number;
  costUsd: number;
  note: string;
  recordedAt: number;
}

export type BotMetricFormula =
  | "defects_per_delivery"
  | "cost_per_delivery"
  | "revisions_per_delivery"
  | "clean_rate";

export interface BotCustomMetric {
  id: string;
  name: string;
  formula: BotMetricFormula;
  targetLabel: string;
}

export interface BotDashboardTab {
  id: string;
  name: string;
  botIds: string[]; // empty = all bots
}

export const BOT_OUTCOMES_KEY = "misty.bots.results.outcomes.v1";
export const BOT_METRICS_KEY = "misty.bots.results.metrics.v1";
export const BOT_TABS_KEY = "misty.bots.results.tabs.v1";
export const BOT_RESULTS_CHANGED_EVENT = "misty:bot-results-changed";

export const DEFAULT_BOT_METRICS: BotCustomMetric[] = [
  {
    id: "m_clean_rate",
    name: "First-pass clean rate",
    formula: "clean_rate",
    targetLabel: "≥ 85%",
  },
  {
    id: "m_cost_deliv",
    name: "Cost per delivery",
    formula: "cost_per_delivery",
    targetLabel: "USD",
  },
];

export const DEFAULT_BOT_TABS: BotDashboardTab[] = [{ id: "all", name: "All Bots", botIds: [] }];

function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = window.localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function saveJson(key: string, value: unknown) {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
    window.dispatchEvent(new CustomEvent(BOT_RESULTS_CHANGED_EVENT));
  } catch {}
}

export function readBotOutcomes(): BotOutcomeEntry[] {
  return loadJson(BOT_OUTCOMES_KEY, []);
}

export function saveBotOutcomes(items: BotOutcomeEntry[]) {
  saveJson(BOT_OUTCOMES_KEY, items);
}

export function readBotCustomMetrics(): BotCustomMetric[] {
  return loadJson(BOT_METRICS_KEY, DEFAULT_BOT_METRICS);
}

export function saveBotCustomMetrics(items: BotCustomMetric[]) {
  saveJson(BOT_METRICS_KEY, items);
}

export function addBotCustomMetric(
  name: string,
  formula: BotMetricFormula,
  targetLabel = "Custom",
): BotCustomMetric {
  const nextMetric: BotCustomMetric = {
    id: `met_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 5)}`,
    name: name.trim(),
    formula,
    targetLabel,
  };
  const current = readBotCustomMetrics();
  saveBotCustomMetrics([...current, nextMetric]);
  return nextMetric;
}

export function readBotDashboardTabs(): BotDashboardTab[] {
  return loadJson(BOT_TABS_KEY, DEFAULT_BOT_TABS);
}

export function saveBotDashboardTabs(tabs: BotDashboardTab[]) {
  saveJson(BOT_TABS_KEY, tabs);
}
